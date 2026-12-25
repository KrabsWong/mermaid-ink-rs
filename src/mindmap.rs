//! Native mindmap renderer.
use crate::{
    RenderOptions,
    metrics::{
        measure_multiline_text, measure_text_width, normalize_br_tags, strip_formatting_tags,
        wrap_text,
    },
    render::{escape, plain_text},
    theme::{self, readable_on},
    xychart::{mix, series_color},
};
use std::fmt::Write;

const MAX_SOURCE_BYTES: usize = 65_536;
const MAX_NODES: usize = 400;
const MAX_DEPTH: usize = 24;
const MAX_BRANCHES: usize = 32;
const MAX_LABEL_WIDTH: f64 = 280.0;
const H_GAP: f64 = 50.0;
const V_GAP: f64 = 16.0;

#[derive(Clone, Copy, Debug)]
enum Shape {
    Circle,
    Rounded,
    Rect,
    Bang,
    Cloud,
    Hexagon,
    Pill,
}

impl Shape {
    fn as_str(self) -> &'static str {
        match self {
            Self::Circle => "circle",
            Self::Rounded => "rounded",
            Self::Rect => "rect",
            Self::Bang => "bang",
            Self::Cloud => "cloud",
            Self::Hexagon => "hexagon",
            Self::Pill => "pill",
        }
    }

    /// Horizontal padding, vertical padding, minimum width, minimum height.
    fn dims(self) -> (f64, f64, f64, f64) {
        match self {
            Self::Circle => (26.0, 16.0, 64.0, 40.0),
            Self::Rounded => (20.0, 14.0, 48.0, 36.0),
            Self::Rect => (16.0, 14.0, 44.0, 34.0),
            Self::Bang => (24.0, 16.0, 64.0, 42.0),
            Self::Cloud => (26.0, 16.0, 68.0, 42.0),
            Self::Hexagon => (28.0, 14.0, 56.0, 36.0),
            Self::Pill => (18.0, 14.0, 48.0, 36.0),
        }
    }
}

const OPENERS: [(&str, Shape, &str); 6] = [
    ("((", Shape::Circle, "))"),
    ("))", Shape::Bang, "(("),
    ("{{", Shape::Hexagon, "}}"),
    ("(", Shape::Rounded, ")"),
    ("[", Shape::Rect, "]"),
    (")", Shape::Cloud, "("),
];

#[derive(Clone, Debug)]
struct MapNode {
    id: Option<String>,
    label: String,
    shape: Shape,
    parent: Option<usize>,
    children: Vec<usize>,
    depth: usize,
}

#[derive(Clone, Debug)]
struct NodeSize {
    w: f64,
    h: f64,
    lines: Vec<String>,
    font_size: f64,
    weight: u16,
}

#[derive(Clone, Debug)]
struct Placed {
    idx: usize,
    x: f64,
    y: f64,
}

#[derive(Clone, Debug)]
struct SubtreeLayout {
    positions: Vec<Placed>,
    left: f64,
    right: f64,
    top: f64,
    bottom: f64,
    height_total: f64,
}

fn split_indent(line: &str) -> (usize, &str) {
    let mut indent = 0usize;
    let mut end = 0usize;
    for (index, ch) in line.char_indices() {
        match ch {
            ' ' => indent += 1,
            '\t' => indent += 4,
            c if c.is_whitespace() => indent += 1,
            _ => {
                end = index;
                return (indent, &line[end..]);
            }
        }
        end = index + ch.len_utf8();
    }
    (indent, &line[end..])
}

fn strip_inline_metadata(mut text: &str) -> &str {
    loop {
        let trimmed = text.trim_end();
        if let Some(index) = trimmed.rfind(":::") {
            let suffix = &trimmed[index + 3..];
            if !suffix.is_empty()
                && suffix
                    .chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))
            {
                text = trimmed[..index].trim_end();
                continue;
            }
        }
        if trimmed.ends_with(')')
            && let Some(index) = trimmed.rfind("::icon(")
        {
            let inner = &trimmed[index + 7..trimmed.len() - 1];
            if !inner.is_empty() && !inner.contains('(') && !inner.contains(')') {
                text = trimmed[..index].trim_end();
                continue;
            }
        }
        return trimmed;
    }
}

fn normalize_label(raw: &str, line_no: usize) -> Result<String, String> {
    let normalized = normalize_br_tags(raw);
    let stripped = strip_formatting_tags(&normalized);
    let label = stripped.trim();
    if label.is_empty() {
        return Err(format!("Line {line_no}: node label cannot be empty"));
    }
    Ok(label.to_string())
}

fn is_node_id(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

fn parse_node_line(
    content: &str,
    line_no: usize,
) -> Result<(Option<String>, String, Shape), String> {
    let trimmed = strip_inline_metadata(content).trim();
    if trimmed.is_empty() {
        return Err(format!("Line {line_no}: node label cannot be empty"));
    }

    let mut found: Option<(usize, &'static str, Shape, &'static str)> = None;
    for &(opener, shape, closer) in &OPENERS {
        if trimmed.starts_with(opener) {
            found = Some((0, opener, shape, closer));
            break;
        }
    }
    if found.is_none() {
        for &(opener, shape, closer) in &OPENERS {
            if let Some(position) = trimmed.find(opener)
                && position > 0
                && is_node_id(&trimmed[..position])
                && found.is_none_or(|(best, ..)| position < best)
            {
                found = Some((position, opener, shape, closer));
            }
        }
    }

    let Some((position, opener, shape, closer)) = found else {
        let label = normalize_label(trimmed, line_no)?;
        return Ok((None, label, Shape::Pill));
    };

    let id = if position > 0 {
        Some(trimmed[..position].to_string())
    } else {
        None
    };
    let rest = trimmed[position + opener.len()..].trim_end();
    let Some(label_part) = rest.strip_suffix(closer) else {
        return Err(format!(
            "Line {line_no}: unclosed '{opener}' shape delimiter (expected '{closer}')"
        ));
    };
    let label_raw = label_part.trim();
    if label_raw.is_empty() {
        return Err(format!("Line {line_no}: node label cannot be empty"));
    }
    let label = normalize_label(label_raw, line_no)?;
    Ok((id, label, shape))
}

fn parse(source: &str) -> Result<Vec<MapNode>, String> {
    if source.len() > MAX_SOURCE_BYTES {
        return Err("Mindmap exceeds the 64 KiB input limit".into());
    }
    let mut header_seen = false;
    let mut nodes: Vec<MapNode> = Vec::new();
    let mut stack: Vec<(usize, usize)> = Vec::new();
    let mut root_indent = 0usize;

    for (index, raw) in source.lines().enumerate() {
        let line_no = index + 1;
        let (indent, rest) = split_indent(raw);
        let content = rest.trim();
        if content.is_empty() || content.starts_with("%%") {
            continue;
        }
        if !header_seen {
            header_seen = true;
            if content.eq_ignore_ascii_case("mindmap") {
                continue;
            }
            if content
                .get(..7)
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case("mindmap"))
            {
                return Err(format!(
                    "Line {line_no}: unexpected text after 'mindmap' header"
                ));
            }
            return Err(format!("Line {line_no}: expected 'mindmap' header"));
        }
        if content.starts_with("::icon(") || content.starts_with(":::") {
            continue;
        }
        if nodes.len() >= MAX_NODES {
            return Err(format!(
                "Line {line_no}: mindmap supports at most {MAX_NODES} nodes"
            ));
        }
        let (id, label, shape) = parse_node_line(content, line_no)?;

        if nodes.is_empty() {
            root_indent = indent;
            nodes.push(MapNode {
                id,
                label,
                shape,
                parent: None,
                children: Vec::new(),
                depth: 0,
            });
            stack.push((indent, 0));
            continue;
        }
        if indent < root_indent {
            return Err(format!(
                "Line {line_no}: indentation is less than the root indentation"
            ));
        }
        if indent == root_indent {
            return Err(format!(
                "Line {line_no}: mindmap supports only one root node"
            ));
        }
        while let Some(&(top_indent, _)) = stack.last() {
            if top_indent >= indent {
                stack.pop();
            } else {
                break;
            }
        }
        let Some(&(_, parent_idx)) = stack.last() else {
            return Err(format!("Line {line_no}: invalid indentation"));
        };
        let depth = nodes[parent_idx].depth + 1;
        if depth > MAX_DEPTH {
            return Err(format!(
                "Line {line_no}: mindmap exceeds the maximum depth of {MAX_DEPTH}"
            ));
        }
        if parent_idx == 0 && nodes[0].children.len() >= MAX_BRANCHES {
            return Err(format!(
                "Line {line_no}: mindmap supports at most {MAX_BRANCHES} root branches"
            ));
        }
        let node_idx = nodes.len();
        nodes.push(MapNode {
            id,
            label,
            shape,
            parent: Some(parent_idx),
            children: Vec::new(),
            depth,
        });
        nodes[parent_idx].children.push(node_idx);
        stack.push((indent, node_idx));
    }

    if !header_seen {
        return Err("Empty mindmap".into());
    }
    if nodes.is_empty() {
        return Err("Mindmap requires a root node".into());
    }
    Ok(nodes)
}

fn node_font(depth: usize) -> (f64, u16) {
    if depth == 0 {
        (15.0, 600)
    } else if depth == 1 {
        (13.0, 500)
    } else {
        (12.5, 400)
    }
}

fn size_node(node: &MapNode) -> NodeSize {
    let (font_size, weight) = node_font(node.depth);
    let mut lines = Vec::new();
    for line in node.label.split('\n') {
        if measure_text_width(line, font_size, weight) > MAX_LABEL_WIDTH {
            lines.extend(wrap_text(line, MAX_LABEL_WIDTH, font_size, weight));
        } else {
            lines.push(line.to_string());
        }
    }
    let text = lines.join("\n");
    let metrics = measure_multiline_text(&text, font_size, weight);
    let (hpad, vpad, min_w, min_h) = node.shape.dims();
    NodeSize {
        w: (metrics.width + hpad * 2.0).max(min_w),
        h: (metrics.height + vpad * 2.0).max(min_h),
        lines,
        font_size,
        weight,
    }
}

fn layout_subtree(nodes: &[MapNode], sizes: &[NodeSize], idx: usize) -> SubtreeLayout {
    let width = sizes[idx].w;
    let height = sizes[idx].h;
    let mut positions = vec![Placed {
        idx,
        x: 0.0,
        y: 0.0,
    }];
    let mut left = -width / 2.0;
    let mut right = width / 2.0;
    let mut top = -height / 2.0;
    let mut bottom = height / 2.0;

    let children = &nodes[idx].children;
    if !children.is_empty() {
        let child_layouts: Vec<SubtreeLayout> = children
            .iter()
            .map(|&child| layout_subtree(nodes, sizes, child))
            .collect();
        let total_children_height = child_layouts
            .iter()
            .map(|layout| layout.height_total)
            .sum::<f64>()
            + V_GAP * child_layouts.len().saturating_sub(1) as f64;
        let mut cursor_y = -total_children_height / 2.0;
        for (&child, child_layout) in children.iter().zip(&child_layouts) {
            let dx = width / 2.0 + H_GAP + sizes[child].w / 2.0;
            let cy = cursor_y + child_layout.height_total / 2.0;
            for placed in &child_layout.positions {
                positions.push(Placed {
                    idx: placed.idx,
                    x: dx + placed.x,
                    y: cy + placed.y,
                });
            }
            left = left.min(dx + child_layout.left);
            right = right.max(dx + child_layout.right);
            top = top.min(cy + child_layout.top);
            bottom = bottom.max(cy + child_layout.bottom);
            cursor_y += child_layout.height_total + V_GAP;
        }
    }

    let height_total = bottom - top;
    SubtreeLayout {
        positions,
        left,
        right,
        top,
        bottom,
        height_total,
    }
}

#[allow(clippy::too_many_arguments)]
fn layout_side(
    nodes: &[MapNode],
    sizes: &[NodeSize],
    branches: &[(usize, usize)],
    sign: f64,
    rel: &mut [(f64, f64)],
    branch_of: &mut [usize],
) {
    if branches.is_empty() {
        return;
    }
    let layouts: Vec<SubtreeLayout> = branches
        .iter()
        .map(|&(_, node_idx)| layout_subtree(nodes, sizes, node_idx))
        .collect();
    let total_height = layouts
        .iter()
        .map(|layout| layout.height_total)
        .sum::<f64>()
        + V_GAP * layouts.len().saturating_sub(1) as f64;
    let mut cursor_y = -total_height / 2.0;
    let root_half_w = sizes[0].w / 2.0;
    for (&(branch_order, node_idx), subtree) in branches.iter().zip(&layouts) {
        let base_x = root_half_w + H_GAP + sizes[node_idx].w / 2.0;
        let cy = cursor_y + subtree.height_total / 2.0;
        for placed in &subtree.positions {
            rel[placed.idx] = (sign * (base_x + placed.x), cy + placed.y);
            branch_of[placed.idx] = branch_order;
        }
        cursor_y += subtree.height_total + V_GAP;
    }
}

fn fmt_num(value: f64) -> String {
    let rounded = (value * 100.0).round() / 100.0;
    if !rounded.is_finite() || rounded == 0.0 {
        return "0".to_string();
    }
    let text = format!("{rounded:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn polygon_svg(points: &[(f64, f64)], fill: &str, stroke: &str, stroke_width: f64) -> String {
    let coords = points
        .iter()
        .map(|(x, y)| format!("{},{}", fmt_num(*x), fmt_num(*y)))
        .collect::<Vec<_>>()
        .join(" ");
    format!(
        r#"<polygon points="{coords}" fill="{fill}" stroke="{stroke}" stroke-width="{stroke_width}" stroke-linejoin="round"/>"#
    )
}

fn cloud_path(x: f64, y: f64, width: f64, height: f64) -> String {
    let left = x;
    let right = x + width;
    let top = y;
    let bottom = y + height;
    let cx = x + width / 2.0;
    let cy = y + height / 2.0;
    let lx = x + width * 0.28;
    let rx = x + width * 0.72;
    let dip_top = y + height * 0.22;
    let dip_bottom = y + height * 0.78;
    let pt = |px: f64, py: f64| format!("{} {}", fmt_num(px), fmt_num(py));

    let mut d = format!("M {}", pt(left, cy));
    write!(
        d,
        " C {} {} {}",
        pt(left, y + height * 0.16),
        pt(x + width * 0.14, top),
        pt(lx, top)
    )
    .unwrap();
    write!(
        d,
        " C {} {} {}",
        pt(x + width * 0.38, top),
        pt(x + width * 0.42, dip_top),
        pt(cx, dip_top)
    )
    .unwrap();
    write!(
        d,
        " C {} {} {}",
        pt(x + width * 0.58, dip_top),
        pt(x + width * 0.62, top),
        pt(rx, top)
    )
    .unwrap();
    write!(
        d,
        " C {} {} {}",
        pt(right - width * 0.14, top),
        pt(right, y + height * 0.16),
        pt(right, cy)
    )
    .unwrap();
    write!(
        d,
        " C {} {} {}",
        pt(right, y + height * 0.84),
        pt(right - width * 0.14, bottom),
        pt(rx, bottom)
    )
    .unwrap();
    write!(
        d,
        " C {} {} {}",
        pt(x + width * 0.62, bottom),
        pt(x + width * 0.58, dip_bottom),
        pt(cx, dip_bottom)
    )
    .unwrap();
    write!(
        d,
        " C {} {} {}",
        pt(x + width * 0.42, dip_bottom),
        pt(x + width * 0.38, bottom),
        pt(lx, bottom)
    )
    .unwrap();
    write!(
        d,
        " C {} {} {} Z",
        pt(x + width * 0.14, bottom),
        pt(left, y + height * 0.84),
        pt(left, cy)
    )
    .unwrap();
    d
}

/// Render a mindmap to a self-contained static SVG.
pub fn render(source: &str, options: &RenderOptions) -> Result<String, String> {
    if source.len() > MAX_SOURCE_BYTES {
        return Err("Mindmap exceeds the 64 KiB input limit".into());
    }
    if !options.padding.is_finite() || options.padding < 0.0 {
        return Err("Padding must be finite and nonnegative".into());
    }
    let nodes = parse(source)?;
    let p = theme::resolve(&options.colors)?;
    let accent = options.colors.accent.as_deref().unwrap_or("#3b82f6");
    let sizes: Vec<NodeSize> = nodes.iter().map(size_node).collect();
    let branches = &nodes[0].children;
    let right_count = branches.len().div_ceil(2);
    let colors: Vec<String> = (0..branches.len())
        .map(|index| series_color(index, accent, &p.bg))
        .collect::<Result<_, _>>()?;

    let mut rel = vec![(0.0, 0.0); nodes.len()];
    let mut branch_of = vec![usize::MAX; nodes.len()];
    let right: Vec<(usize, usize)> = branches
        .iter()
        .take(right_count)
        .enumerate()
        .map(|(order, &node_idx)| (order, node_idx))
        .collect();
    let left: Vec<(usize, usize)> = branches
        .iter()
        .skip(right_count)
        .enumerate()
        .map(|(offset, &node_idx)| (right_count + offset, node_idx))
        .collect();
    layout_side(&nodes, &sizes, &right, 1.0, &mut rel, &mut branch_of);
    layout_side(&nodes, &sizes, &left, -1.0, &mut rel, &mut branch_of);

    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for (&(rx, ry), size) in rel.iter().zip(&sizes) {
        min_x = min_x.min(rx - size.w / 2.0);
        max_x = max_x.max(rx + size.w / 2.0);
        min_y = min_y.min(ry - size.h / 2.0);
        max_y = max_y.max(ry + size.h / 2.0);
    }
    let padding = options.padding;
    let width = max_x - min_x + padding * 2.0;
    let height = max_y - min_y + padding * 2.0;
    let origin_x = padding - min_x;
    let origin_y = padding - min_y;
    if !width.is_finite()
        || !height.is_finite()
        || width <= 0.0
        || height <= 0.0
        || !origin_x.is_finite()
        || !origin_y.is_finite()
    {
        return Err("Mindmap layout produced invalid dimensions".into());
    }
    let width_attr = fmt_num(width);
    let height_attr = fmt_num(height);
    let mut out = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" class="mindmap" width="{width_attr}" height="{height_attr}" viewBox="0 0 {width_attr} {height_attr}" font-family="{}, system-ui, sans-serif">"#,
        escape(&options.font)
    );
    if !options.transparent {
        write!(out, r#"<rect width="100%" height="100%" fill="{}"/>"#, p.bg).unwrap();
    }

    for (idx, node) in nodes.iter().enumerate().skip(1) {
        let parent = node.parent.unwrap_or(0);
        let branch = branch_of[idx];
        let color = &colors[branch];
        let depth = node.depth;
        let edge_ratio = match depth {
            1 => 0.55,
            2 => 0.44,
            3 => 0.34,
            _ => 0.26,
        };
        let stroke = mix(&p.bg, color, edge_ratio)?;
        let stroke_width = if depth == 1 { 1.8 } else { 1.5 };
        let (px, py) = (origin_x + rel[parent].0, origin_y + rel[parent].1);
        let (cx, cy) = (origin_x + rel[idx].0, origin_y + rel[idx].1);
        let parent_half = sizes[parent].w / 2.0;
        let child_half = sizes[idx].w / 2.0;
        let (x1, x2) = if branch < right_count {
            (px + parent_half, cx - child_half)
        } else {
            (px - parent_half, cx + child_half)
        };
        let dx = x2 - x1;
        let c1x = x1 + dx * 0.5;
        let c2x = x2 - dx * 0.5;
        write!(
            out,
            r#"<path class="mindmap-edge" data-depth="{depth}" d="M {} {} C {} {} {} {} {} {}" fill="none" stroke="{stroke}" stroke-width="{stroke_width}" stroke-linecap="round"/>"#,
            fmt_num(x1),
            fmt_num(py),
            fmt_num(c1x),
            fmt_num(py),
            fmt_num(c2x),
            fmt_num(cy),
            fmt_num(x2),
            fmt_num(cy)
        )
        .unwrap();
    }

    for (idx, (node, size)) in nodes.iter().zip(&sizes).enumerate() {
        let cx = origin_x + rel[idx].0;
        let cy = origin_y + rel[idx].1;
        let x = cx - size.w / 2.0;
        let y = cy - size.h / 2.0;
        let (fill, stroke, stroke_width) = if idx == 0 {
            (mix(&p.bg, accent, 0.16)?, mix(&p.bg, accent, 0.60)?, 1.8)
        } else {
            let color = &colors[branch_of[idx]];
            let fill_alpha = match node.depth {
                1 => 0.20,
                2 => 0.13,
                3 => 0.09,
                _ => 0.055,
            };
            let stroke_alpha = match node.depth {
                1 => 0.70,
                2 => 0.55,
                3 => 0.45,
                _ => 0.35,
            };
            let stroke_width = match node.depth {
                1 => 1.6,
                2 => 1.4,
                _ => 1.2,
            };
            (
                mix(&p.bg, color, fill_alpha)?,
                mix(&p.bg, color, stroke_alpha)?,
                stroke_width,
            )
        };
        let text_color = readable_on(&fill, &p)?;
        write!(
            out,
            r#"<g class="mindmap-node" data-shape="{}" data-depth="{}" data-label="{}""#,
            node.shape.as_str(),
            node.depth,
            escape(&node.label)
        )
        .unwrap();
        if let Some(id) = &node.id {
            write!(out, r#" data-id="{}""#, escape(id)).unwrap();
        }
        out.push('>');
        match node.shape {
            Shape::Circle => {
                write!(
                    out,
                    r#"<ellipse cx="{}" cy="{}" rx="{}" ry="{}" fill="{fill}" stroke="{stroke}" stroke-width="{stroke_width}"/>"#,
                    fmt_num(cx),
                    fmt_num(cy),
                    fmt_num(size.w / 2.0),
                    fmt_num(size.h / 2.0)
                )
                .unwrap();
            }
            Shape::Rounded => {
                let rx = (size.h * 0.28)
                    .max(10.0)
                    .min(size.w / 2.0)
                    .min(size.h / 2.0);
                write!(
                    out,
                    r#"<rect x="{}" y="{}" width="{}" height="{}" rx="{}" ry="{}" fill="{fill}" stroke="{stroke}" stroke-width="{stroke_width}"/>"#,
                    fmt_num(x),
                    fmt_num(y),
                    fmt_num(size.w),
                    fmt_num(size.h),
                    fmt_num(rx),
                    fmt_num(rx)
                )
                .unwrap();
            }
            Shape::Rect => {
                write!(
                    out,
                    r#"<rect x="{}" y="{}" width="{}" height="{}" rx="2" ry="2" fill="{fill}" stroke="{stroke}" stroke-width="{stroke_width}"/>"#,
                    fmt_num(x),
                    fmt_num(y),
                    fmt_num(size.w),
                    fmt_num(size.h)
                )
                .unwrap();
            }
            Shape::Pill => {
                let rx = size.h / 2.0;
                write!(
                    out,
                    r#"<rect x="{}" y="{}" width="{}" height="{}" rx="{}" ry="{}" fill="{fill}" stroke="{stroke}" stroke-width="{stroke_width}"/>"#,
                    fmt_num(x),
                    fmt_num(y),
                    fmt_num(size.w),
                    fmt_num(size.h),
                    fmt_num(rx),
                    fmt_num(rx)
                )
                .unwrap();
            }
            Shape::Hexagon => {
                let inset = 14.0_f64.min(size.w * 0.15);
                let points = [
                    (x + inset, y),
                    (x + size.w - inset, y),
                    (x + size.w, cy),
                    (x + size.w - inset, y + size.h),
                    (x + inset, y + size.h),
                    (x, cy),
                ];
                out.push_str(&polygon_svg(&points, &fill, &stroke, stroke_width));
            }
            Shape::Bang => {
                let ix = (size.w * 0.12).min(12.0);
                let iy = (size.h * 0.10).min(8.0);
                let points = [
                    (x + ix, y),
                    (x + size.w * 0.30, y),
                    (cx, y + iy * 0.45),
                    (x + size.w * 0.70, y),
                    (x + size.w - ix, y),
                    (x + size.w, cy - size.h * 0.16),
                    (x + size.w - ix * 0.55, cy),
                    (x + size.w, cy + size.h * 0.16),
                    (x + size.w - ix, y + size.h),
                    (x + size.w * 0.70, y + size.h),
                    (cx, y + size.h - iy * 0.45),
                    (x + size.w * 0.30, y + size.h),
                    (x + ix, y + size.h),
                    (x, cy + size.h * 0.16),
                    (x + ix * 0.55, cy),
                    (x, cy - size.h * 0.16),
                ];
                out.push_str(&polygon_svg(&points, &fill, &stroke, stroke_width));
            }
            Shape::Cloud => {
                let d = cloud_path(x, y, size.w, size.h);
                write!(
                    out,
                    r#"<path d="{d}" fill="{fill}" stroke="{stroke}" stroke-width="{stroke_width}" stroke-linejoin="round"/>"#
                )
                .unwrap();
            }
        }
        out.push_str(&plain_text(
            &size.lines.join("\n"),
            cx,
            cy,
            size.font_size,
            size.weight,
            &text_color,
            "middle",
        ));
        out.push_str("</g>");
    }

    out.push_str("</svg>");
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_shapes_and_multiline_labels() {
        let source = "mindmap\n  root((Central Idea))\n    id[Alpha]\n    step1)Cloudy(\n    bang))Boom((\n    hex{{Hex}}\n    plain cost (USD)\n    multi[One<br/>Two]";
        let svg = render(source, &RenderOptions::default()).unwrap();
        assert!(svg.contains(r#"class="mindmap""#));
        assert!(svg.contains(r#"data-shape="circle""#));
        assert!(svg.contains(r#"data-shape="rect""#));
        assert!(svg.contains(r#"data-shape="cloud""#));
        assert!(svg.contains(r#"data-shape="bang""#));
        assert!(svg.contains(r#"data-shape="hexagon""#));
        assert!(svg.contains(r#"data-shape="pill""#));
        assert!(svg.contains(r#"data-label="plain cost (USD)""#));
        assert!(svg.contains("<tspan"));
        assert!(svg.contains("</svg>"));
    }

    #[test]
    fn rejects_invalid_structure() {
        let options = RenderOptions::default();
        assert!(render("mindmap", &options).is_err());
        assert!(render("flowchart\nA", &options).is_err());
        assert!(render("mindmap extra\nA", &options).is_err());
        assert!(render("mindmap\na\nb", &options).is_err());
        assert!(render("mindmap\n  root\n    bad[label", &options).is_err());
        assert!(render("mindmap\n  root\n::icon(ignored)\n  orphan", &options).is_err());
    }

    #[test]
    fn escapes_labels_and_ignores_metadata() {
        let svg = render(
            "mindmap\nroot[label<script>&\"x\"]:::danger ::icon(fa fa-book)\n  child(ok)",
            &RenderOptions::default(),
        )
        .unwrap();
        assert!(svg.contains("&lt;script&gt;&amp;&quot;x&quot;"));
        assert!(!svg.contains("danger"));
        assert!(!svg.contains("fa-book"));
    }
}
