//! Native Sankey diagram renderer for the `sankey-beta` / `sankey` grammar.
use crate::{
    RenderOptions,
    metrics::{measure_text_width, wrap_text},
    render::{escape, plain_text},
    theme::{self, Palette},
    xychart::{mix, series_color},
};
use std::{
    collections::{HashMap, VecDeque},
    fmt::Write,
};

const MAX_INPUT_BYTES: usize = 65_536;
const MAX_NODES: usize = 200;
const MAX_LINKS: usize = 400;
const MAX_VALUE: f64 = 1e12;

const MAX_LABEL_WIDTH: f64 = 132.0;
const NAME_SIZE: f64 = 11.5;
const NAME_WEIGHT: u16 = 600;
const NAME_LINE_HEIGHT: f64 = NAME_SIZE * 1.3;
const VALUE_SIZE: f64 = 10.0;
const VALUE_WEIGHT: u16 = 500;
const VALUE_LINE_HEIGHT: f64 = VALUE_SIZE * 1.3;
const LABEL_GAP: f64 = 3.0;
const BAR_WIDTH: f64 = 14.0;
const MIN_BAR_HEIGHT: f64 = 18.0;
const TARGET_COLUMN_HEIGHT: f64 = 300.0;
const NODE_GAP: f64 = 28.0;
const COLUMN_GAP: f64 = 64.0;
const RELAX_ITERATIONS: usize = 16;

#[derive(Clone, Debug)]
struct Link {
    source: usize,
    target: usize,
    value: f64,
}

#[derive(Clone, Debug)]
struct Node {
    name: String,
    layer: usize,
    in_flow: f64,
    out_flow: f64,
    name_lines: Vec<String>,
    value_text: String,
    label_height: f64,
    bar_height: f64,
    block_height: f64,
    y: f64,
}

impl Node {
    fn bar_top(&self) -> f64 {
        self.y + self.label_height
    }

    fn bar_center(&self) -> f64 {
        self.bar_top() + self.bar_height / 2.0
    }
}

struct Sankey {
    nodes: Vec<Node>,
    links: Vec<Link>,
}

fn strip_comment(line: &str) -> &str {
    line.trim()
}

fn parse_csv_line(line: &str, line_no: usize) -> Result<Vec<String>, String> {
    let chars: Vec<char> = line.chars().collect();
    let mut pos = 0usize;
    let mut fields = Vec::new();
    loop {
        while pos < chars.len() && chars[pos].is_whitespace() {
            pos += 1;
        }
        let mut field = String::new();
        if pos < chars.len() && chars[pos] == '"' {
            pos += 1;
            let mut closed = false;
            while pos < chars.len() {
                let ch = chars[pos];
                pos += 1;
                if ch == '"' {
                    if pos < chars.len() && chars[pos] == '"' {
                        field.push('"');
                        pos += 1;
                    } else {
                        closed = true;
                        break;
                    }
                } else {
                    field.push(ch);
                }
            }
            if !closed {
                return Err(format!("Line {line_no}: unterminated quoted CSV field"));
            }
            while pos < chars.len() && chars[pos].is_whitespace() {
                pos += 1;
            }
            fields.push(field.trim().to_string());
            if pos >= chars.len() {
                break;
            }
            if chars[pos] == ',' {
                pos += 1;
            } else {
                return Err(format!(
                    "Line {line_no}: unexpected character '{}' after quoted field",
                    chars[pos]
                ));
            }
        } else {
            let mut saw_comma = false;
            while pos < chars.len() {
                let ch = chars[pos];
                pos += 1;
                if ch == ',' {
                    saw_comma = true;
                    break;
                }
                if ch == '"' {
                    return Err(format!(
                        "Line {line_no}: unexpected quote in unquoted field"
                    ));
                }
                field.push(ch);
            }
            fields.push(field.trim().to_string());
            if !saw_comma {
                break;
            }
        }
        if fields.len() > 4 {
            return Err(format!("Line {line_no}: too many CSV fields"));
        }
    }
    Ok(fields)
}

fn format_value(value: f64) -> String {
    if value.fract().abs() < 1e-9 && value.abs() < 1e15 {
        format!("{value:.0}")
    } else {
        let mut text = format!("{value:.2}");
        while text.ends_with('0') {
            text.pop();
        }
        if text.ends_with('.') {
            text.pop();
        }
        text
    }
}

fn parse(source: &str) -> Result<Sankey, String> {
    if source.len() > MAX_INPUT_BYTES {
        return Err("Sankey diagram exceeds the 64 KiB input limit".into());
    }
    let mut lines = source
        .lines()
        .enumerate()
        .map(|(index, line)| (index + 1, strip_comment(line)))
        .filter(|(_, line)| !line.is_empty() && !line.starts_with("%%"));
    let (header_no, header) = lines.next().ok_or("Empty Sankey diagram")?;
    if !header.eq_ignore_ascii_case("sankey-beta") && !header.eq_ignore_ascii_case("sankey") {
        return Err(format!(
            "Line {header_no}: expected 'sankey-beta' or 'sankey' header"
        ));
    }
    let mut names: Vec<String> = Vec::new();
    let mut index_by_name: HashMap<String, usize> = HashMap::new();
    let mut in_flow: Vec<f64> = Vec::new();
    let mut out_flow: Vec<f64> = Vec::new();
    let mut links: Vec<Link> = Vec::new();
    for (line_no, line) in lines {
        let fields = parse_csv_line(line, line_no)?;
        if fields.len() != 3 {
            return Err(format!(
                "Line {line_no}: expected 'source,target,value' (three CSV fields)"
            ));
        }
        let source_name = fields[0].trim();
        let target_name = fields[1].trim();
        if source_name.is_empty() || target_name.is_empty() {
            return Err(format!(
                "Line {line_no}: link source and target cannot be empty"
            ));
        }
        let value_text = fields[2].trim();
        let value: f64 = value_text
            .parse()
            .map_err(|_| format!("Line {line_no}: invalid link value '{value_text}'"))?;
        if !value.is_finite() || value <= 0.0 || value > MAX_VALUE {
            return Err(format!(
                "Line {line_no}: link value must be a positive finite number up to {MAX_VALUE:.0}"
            ));
        }
        if links.len() >= MAX_LINKS {
            return Err(format!("Sankey diagram supports at most {MAX_LINKS} links"));
        }
        let mut lookup = |name: &str| -> Result<usize, String> {
            if let Some(index) = index_by_name.get(name) {
                return Ok(*index);
            }
            if names.len() >= MAX_NODES {
                return Err(format!("Sankey diagram supports at most {MAX_NODES} nodes"));
            }
            let index = names.len();
            names.push(name.to_string());
            index_by_name.insert(name.to_string(), index);
            in_flow.push(0.0);
            out_flow.push(0.0);
            Ok(index)
        };
        let source_index = lookup(source_name)?;
        let target_index = lookup(target_name)?;
        if source_index == target_index {
            return Err(format!(
                "Line {line_no}: Sankey link cannot connect a node to itself"
            ));
        }
        in_flow[target_index] += value;
        out_flow[source_index] += value;
        if !in_flow[target_index].is_finite() || !out_flow[source_index].is_finite() {
            return Err(format!("Line {line_no}: accumulated flow is not finite"));
        }
        links.push(Link {
            source: source_index,
            target: target_index,
            value,
        });
    }
    if links.is_empty() {
        return Err("Sankey diagram requires at least one link".into());
    }
    let node_count = names.len();
    let mut outgoing: Vec<Vec<usize>> = vec![Vec::new(); node_count];
    let mut incoming: Vec<Vec<usize>> = vec![Vec::new(); node_count];
    let mut indegree = vec![0usize; node_count];
    for (edge_index, link) in links.iter().enumerate() {
        outgoing[link.source].push(edge_index);
        incoming[link.target].push(edge_index);
        indegree[link.target] += 1;
    }
    // Kahn topological sort rejects directed cycles cleanly.
    let mut queue: VecDeque<usize> = indegree
        .iter()
        .enumerate()
        .filter(|(_, degree)| **degree == 0)
        .map(|(index, _)| index)
        .collect();
    let mut order = Vec::with_capacity(node_count);
    let mut remaining = indegree;
    while let Some(node) = queue.pop_front() {
        order.push(node);
        for &edge_index in &outgoing[node] {
            let target = links[edge_index].target;
            remaining[target] -= 1;
            if remaining[target] == 0 {
                queue.push_back(target);
            }
        }
    }
    if order.len() != node_count {
        return Err("Sankey diagram cannot contain cycles".into());
    }
    // Longest-path topological layering.
    let mut layer = vec![0usize; node_count];
    for &node in &order {
        for &edge_index in &outgoing[node] {
            let target = links[edge_index].target;
            layer[target] = layer[target].max(layer[node] + 1);
        }
    }
    let rightmost = layer.iter().copied().max().unwrap_or(0);
    for node in 0..node_count {
        if outgoing[node].is_empty() && rightmost > layer[node] {
            layer[node] = rightmost;
        }
    }
    let column_count = layer.iter().copied().max().unwrap_or(0) + 1;
    let mut column_flow = vec![0.0_f64; column_count];
    let mut nodes = Vec::with_capacity(node_count);
    for (index, name) in names.into_iter().enumerate() {
        let raw = in_flow[index].max(out_flow[index]);
        column_flow[layer[index]] += raw;
        let name_lines = wrap_text(&name, MAX_LABEL_WIDTH, NAME_SIZE, NAME_WEIGHT);
        let value_text = format_value(raw);
        let label_height =
            name_lines.len() as f64 * NAME_LINE_HEIGHT + LABEL_GAP + VALUE_LINE_HEIGHT;
        nodes.push(Node {
            name,
            layer: layer[index],
            in_flow: in_flow[index],
            out_flow: out_flow[index],
            name_lines,
            value_text,
            label_height,
            bar_height: 0.0,
            block_height: 0.0,
            y: 0.0,
        });
    }
    let max_column_flow = column_flow.iter().copied().fold(0.0_f64, f64::max);
    let scale = if max_column_flow > 0.0 {
        TARGET_COLUMN_HEIGHT / max_column_flow
    } else {
        1.0
    };
    for node in &mut nodes {
        let raw = node.in_flow.max(node.out_flow);
        node.bar_height = (raw * scale).max(MIN_BAR_HEIGHT);
        node.block_height = node.label_height + node.bar_height;
    }

    let mut columns: Vec<Vec<usize>> = vec![Vec::new(); column_count];
    for (index, node) in nodes.iter().enumerate() {
        columns[node.layer].push(index);
    }
    for column in &columns {
        let mut cursor = 0.0;
        for &node_index in column {
            nodes[node_index].y = cursor;
            cursor += nodes[node_index].block_height + NODE_GAP;
        }
    }

    let mut desired_top = vec![0.0_f64; node_count];
    for iteration in 0..RELAX_ITERATIONS {
        let forward = iteration % 2 == 0;
        let column_order: Vec<usize> = if forward {
            (0..column_count).collect()
        } else {
            (0..column_count).rev().collect()
        };
        for column_index in column_order {
            let column = columns[column_index].clone();
            let mut ordered: Vec<(usize, f64)> = Vec::with_capacity(column.len());
            for &node_index in &column {
                let node = &nodes[node_index];
                let mut sum = 0.0;
                let mut weight = 0.0;
                for &edge_index in &outgoing[node_index] {
                    let link = &links[edge_index];
                    let neighbour = &nodes[link.target];
                    sum += link.value * neighbour.bar_center();
                    weight += link.value;
                }
                for &edge_index in &incoming[node_index] {
                    let link = &links[edge_index];
                    let neighbour = &nodes[link.source];
                    sum += link.value * neighbour.bar_center();
                    weight += link.value;
                }
                let barycenter = if weight > 0.0 {
                    sum / weight
                } else {
                    node.bar_center()
                };
                ordered.push((node_index, barycenter));
            }
            ordered.sort_by(|a, b| {
                a.1.partial_cmp(&b.1)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| a.0.cmp(&b.0))
            });
            let mut cursor = f64::NEG_INFINITY;
            let mut placed: Vec<(usize, f64)> = Vec::with_capacity(ordered.len());
            for (node_index, barycenter) in ordered {
                let node = &nodes[node_index];
                let wanted_top = barycenter - node.bar_height / 2.0 - node.label_height;
                let top = if cursor == f64::NEG_INFINITY {
                    wanted_top
                } else {
                    wanted_top.max(cursor)
                };
                placed.push((node_index, top));
                desired_top[node_index] = wanted_top;
                cursor = top + node.block_height + NODE_GAP;
            }
            if !placed.is_empty() {
                let average_shift = placed
                    .iter()
                    .map(|(node_index, top)| desired_top[*node_index] - top)
                    .sum::<f64>()
                    / placed.len() as f64;
                let first = placed[0].1 + average_shift;
                let shift = if first < 0.0 {
                    average_shift - first
                } else {
                    average_shift
                };
                for (node_index, top) in placed {
                    nodes[node_index].y = top + shift;
                }
            }
        }
    }
    Ok(Sankey { nodes, links })
}

fn root_svg(width: f64, height: f64, options: &RenderOptions, p: &Palette) -> String {
    let mut out = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" class="sankey" width="{width}" height="{height}" viewBox="0 0 {width} {height}" font-family="{}, system-ui, sans-serif">"#,
        escape(&options.font)
    );
    if !options.transparent {
        write!(out, r#"<rect width="100%" height="100%" fill="{}"/>"#, p.bg).unwrap();
    }
    out
}

/// Parse and render a Sankey diagram to static SVG.
pub fn render(source: &str, options: &RenderOptions) -> Result<String, String> {
    if !options.padding.is_finite() || !(0.0..=10_000.0).contains(&options.padding) {
        return Err("Spacing must be finite and between 0 and 10000 pixels".into());
    }
    let mut sankey = parse(source)?;
    let p = theme::resolve(&options.colors)?;
    let padding = options.padding;
    let column_count = sankey
        .nodes
        .iter()
        .map(|node| node.layer)
        .max()
        .unwrap_or(0)
        + 1;
    let max_label_width = sankey
        .nodes
        .iter()
        .map(|node| {
            node.name_lines
                .iter()
                .map(|line| measure_text_width(line, NAME_SIZE, NAME_WEIGHT))
                .chain(std::iter::once(measure_text_width(
                    &node.value_text,
                    VALUE_SIZE,
                    VALUE_WEIGHT,
                )))
                .fold(0.0_f64, f64::max)
        })
        .fold(0.0_f64, f64::max)
        .max(64.0);
    let column_spacing = max_label_width + COLUMN_GAP;
    let content_left = padding + max_label_width / 2.0;
    let width = padding * 2.0 + max_label_width + (column_count - 1) as f64 * column_spacing;
    let max_bottom = sankey
        .nodes
        .iter()
        .map(|node| node.y + node.block_height)
        .fold(0.0_f64, f64::max);
    let top_offset = padding;
    let height = max_bottom + top_offset + padding;
    for node in &mut sankey.nodes {
        node.y += top_offset;
    }
    let node_colors: Vec<String> = sankey
        .nodes
        .iter()
        .enumerate()
        .map(|(index, _)| series_color(index % 6, &p.arrow, &p.bg))
        .collect::<Result<_, _>>()?;

    let column_x = |layer: usize| content_left + layer as f64 * column_spacing;
    let mut outgoing_totals: Vec<f64> = sankey.nodes.iter().map(|node| node.out_flow).collect();
    let mut incoming_totals: Vec<f64> = sankey.nodes.iter().map(|node| node.in_flow).collect();
    for total in outgoing_totals.iter_mut().chain(incoming_totals.iter_mut()) {
        if *total <= 0.0 {
            *total = 1.0;
        }
    }
    let mut out_used = vec![0.0_f64; sankey.nodes.len()];
    let mut in_used = vec![0.0_f64; sankey.nodes.len()];
    struct Ribbon {
        path: String,
        source_x: f64,
        target_x: f64,
    }
    let mut ribbons = Vec::with_capacity(sankey.links.len());
    for link in &sankey.links {
        let source = &sankey.nodes[link.source];
        let target = &sankey.nodes[link.target];
        let sx = column_x(source.layer) + BAR_WIDTH / 2.0;
        let tx = column_x(target.layer) - BAR_WIDTH / 2.0;
        let source_start = out_used[link.source] / outgoing_totals[link.source];
        out_used[link.source] += link.value;
        let source_end = out_used[link.source] / outgoing_totals[link.source];
        let target_start = in_used[link.target] / incoming_totals[link.target];
        in_used[link.target] += link.value;
        let target_end = in_used[link.target] / incoming_totals[link.target];
        let sy0 = source.bar_top() + source.bar_height * source_start;
        let sy1 = source.bar_top() + source.bar_height * source_end;
        let ty0 = target.bar_top() + target.bar_height * target_start;
        let ty1 = target.bar_top() + target.bar_height * target_end;
        let curve = ((tx - sx) * 0.5).max(18.0);
        let cx1 = sx + curve;
        let cx2 = tx - curve;
        let path = format!(
            "M {sx:.2} {sy0:.2} C {cx1:.2} {sy0:.2} {cx2:.2} {ty0:.2} {tx:.2} {ty0:.2} L {tx:.2} {ty1:.2} C {cx2:.2} {ty1:.2} {cx1:.2} {sy1:.2} {sx:.2} {sy1:.2} Z"
        );
        ribbons.push(Ribbon {
            path,
            source_x: sx,
            target_x: tx,
        });
    }

    let mut out = root_svg(width, height, options, &p);
    out.push_str("<defs>");
    for (index, link) in sankey.links.iter().enumerate() {
        let ribbon = &ribbons[index];
        write!(
            out,
            r#"<linearGradient id="sankey-grad-{index}" gradientUnits="userSpaceOnUse" x1="{}" y1="0" x2="{}" y2="0"><stop offset="0%" stop-color="{}"/><stop offset="100%" stop-color="{}"/></linearGradient>"#,
            ribbon.source_x, ribbon.target_x, node_colors[link.source], node_colors[link.target]
        )
        .unwrap();
    }
    out.push_str("</defs>");

    for (index, link) in sankey.links.iter().enumerate() {
        let source = &sankey.nodes[link.source];
        let target = &sankey.nodes[link.target];
        write!(
            out,
            r#"<path class="sankey-link" data-source="{}" data-target="{}" data-value="{}" d="{}" fill="url(#sankey-grad-{index})" fill-opacity="0.36"/>"#,
            escape(&source.name),
            escape(&target.name),
            link.value,
            ribbons[index].path
        )
        .unwrap();
    }

    for (index, node) in sankey.nodes.iter().enumerate() {
        let cx = column_x(node.layer);
        let bar_top = node.bar_top();
        let color = &node_colors[index];
        let stroke = mix(&p.bg, color, 0.85)?;
        write!(
            out,
            r#"<g class="sankey-node" data-id="{}" data-layer="{}"><title>{}: {}</title>"#,
            escape(&node.name),
            node.layer,
            escape(&node.name),
            escape(&node.value_text)
        )
        .unwrap();
        write!(
            out,
            r#"<rect class="sankey-bar" x="{:.2}" y="{:.2}" width="{BAR_WIDTH}" height="{:.2}" rx="3" ry="3" fill="{color}" stroke="{stroke}" stroke-width="0.8"/>"#,
            cx - BAR_WIDTH / 2.0,
            bar_top,
            node.bar_height
        )
        .unwrap();
        let name_height = node.name_lines.len() as f64 * NAME_LINE_HEIGHT;
        out.push_str(&plain_text(
            &node.name_lines.join("\n"),
            cx,
            node.y + name_height / 2.0,
            NAME_SIZE,
            NAME_WEIGHT,
            &p.text,
            "middle",
        ));
        out.push_str(&plain_text(
            &node.value_text,
            cx,
            node.y + name_height + LABEL_GAP + VALUE_LINE_HEIGHT / 2.0,
            VALUE_SIZE,
            VALUE_WEIGHT,
            &p.secondary,
            "middle",
        ));
        out.push_str("</g>");
    }
    out.push_str("</svg>");
    Ok(out)
}
