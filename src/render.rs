//! SVG geometry and typography ported from Beautiful Mermaid 1.1.3.
//!
//! Copyright (c) 2026 Craft Docs, MIT. See THIRD_PARTY_NOTICES.md.
//! Colors are concrete RGB values, and fonts use local fallback instead of imports.
use crate::{
    metrics::measure_multiline_text,
    theme::{self, Palette},
    types::*,
};
use regex::Regex;
use std::{collections::BTreeMap, fmt::Write, sync::LazyLock};

pub(crate) fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
fn style_color(style: &Style, key: &str, default: &str) -> Result<String, String> {
    match style.get(key) {
        Some(value) => theme::color(value),
        None => Ok(default.into()),
    }
}
fn stroke_width(style: &Style, default: f64) -> Result<f64, String> {
    let Some(value) = style.get("stroke-width") else {
        return Ok(default);
    };
    let width: f64 = value
        .trim_end_matches("px")
        .parse()
        .map_err(|_| "Invalid stroke width.")?;
    if !width.is_finite() || width < 0.0 {
        return Err("Stroke width must be finite and nonnegative.".into());
    }
    Ok(width)
}

static FORMATTING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i-u:<(/)?(b|strong|i|em|u|s|del))\s*>").unwrap());
fn line_content(line: &str) -> String {
    let mut out = String::new();
    let mut active = [false; 4];
    let mut previous = 0;
    let emit = |out: &mut String, text: &str, active: [bool; 4]| {
        if text.is_empty() {
            return;
        }
        if !active.iter().any(|v| *v) {
            out.push_str(&escape(text));
            return;
        }
        out.push_str("<tspan");
        if active[0] {
            out.push_str(" font-weight=\"bold\"")
        }
        if active[1] {
            out.push_str(" font-style=\"italic\"")
        }
        if active[2] || active[3] {
            let mut decorations = Vec::new();
            if active[2] {
                decorations.push("underline")
            }
            if active[3] {
                decorations.push("line-through")
            }
            write!(out, " text-decoration=\"{}\"", decorations.join(" ")).unwrap();
        }
        write!(out, ">{}</tspan>", escape(text)).unwrap();
    };
    for captures in FORMATTING.captures_iter(line) {
        let matched = captures.get(0).unwrap();
        emit(&mut out, &line[previous..matched.start()], active);
        let index = match captures[2].to_ascii_lowercase().as_str() {
            "b" | "strong" => 0,
            "i" | "em" => 1,
            "u" => 2,
            _ => 3,
        };
        active[index] = captures.get(1).is_none();
        previous = matched.end();
    }
    emit(&mut out, &line[previous..], active);
    out
}
/// Render plain multiline text with XML escaping only (no inline formatting tags).
pub(crate) fn plain_text(
    text: &str,
    x: f64,
    y: f64,
    size: f64,
    weight: u16,
    color: &str,
    anchor: &str,
) -> String {
    let anchor_attr = if anchor == "start" {
        ""
    } else {
        match anchor {
            "middle" => " text-anchor=\"middle\"",
            "end" => " text-anchor=\"end\"",
            _ => "",
        }
    };
    let attrs =
        format!("font-size=\"{size}\" font-weight=\"{weight}\" fill=\"{color}\"{anchor_attr}");
    let lines: Vec<_> = text.split('\n').collect();
    if lines.len() == 1 {
        return format!(
            "<text x=\"{x}\" y=\"{y}\" {attrs} dy=\"{}\">{}</text>",
            size * 0.35,
            escape(text)
        );
    }
    let mut out = format!("<text x=\"{x}\" y=\"{y}\" {attrs}>");
    let line_height = size * 1.3;
    for (i, line) in lines.iter().enumerate() {
        let dy = if i == 0 {
            -((lines.len() - 1) as f64 / 2.0) * line_height + size * 0.35
        } else {
            line_height
        };
        write!(out, "<tspan x=\"{x}\" dy=\"{dy}\">{}</tspan>", escape(line)).unwrap();
    }
    out.push_str("</text>");
    out
}
pub(crate) fn text(
    text: &str,
    x: f64,
    y: f64,
    size: f64,
    weight: u16,
    color: &str,
    center: bool,
) -> String {
    let anchor = if center {
        " text-anchor=\"middle\""
    } else {
        ""
    };
    let attrs = format!("font-size=\"{size}\" font-weight=\"{weight}\" fill=\"{color}\"{anchor}");
    let lines: Vec<_> = text.split('\n').collect();
    if lines.len() == 1 {
        return format!(
            "<text x=\"{x}\" y=\"{y}\" {attrs} dy=\"{}\">{}</text>",
            size * 0.35,
            line_content(text)
        );
    }
    let mut out = format!("<text x=\"{x}\" y=\"{y}\" {attrs}>");
    let line_height = size * 1.3;
    for (i, line) in lines.iter().enumerate() {
        let dy = if i == 0 {
            -((lines.len() - 1) as f64 / 2.0) * line_height + size * 0.35
        } else {
            line_height
        };
        write!(
            out,
            "<tspan x=\"{x}\" dy=\"{dy}\">{}</tspan>",
            line_content(line)
        )
        .unwrap();
    }
    out.push_str("</text>");
    out
}
fn marker(out: &mut String, id: &str, color: &str) {
    write!(out,r#"<marker id="{id}" markerWidth="7" markerHeight="5" refX="6.5" refY="2.5" orient="auto"><polygon points="0 0, 7 2.5, 0 5" fill="{color}" stroke="{color}" stroke-width="0.6" stroke-linejoin="round"/></marker><marker id="{id}-start" markerWidth="7" markerHeight="5" refX="0.5" refY="2.5" orient="auto-start-reverse"><polygon points="7 0, 0 2.5, 7 5" fill="{color}" stroke="{color}" stroke-width="0.6" stroke-linejoin="round"/></marker>"#).unwrap();
}
fn group(out: &mut String, g: &PositionedGroup, p: &Palette) {
    let r = 10.0;
    let (x, y, w, h) = (g.x, g.y, g.width, g.height);
    write!(
        out,
        r#"<g class="subgraph" data-id="{}" data-label="{}"><rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}" ry="{r}" fill="{}" fill-opacity="0.55" stroke="{}" stroke-width="1"/>"#,
        escape(&g.id),
        escape(&g.label),
        p.group_header,
        p.inner_stroke,
    )
    .unwrap();
    out.push_str(&text(
        &g.label,
        g.x + 14.0,
        g.y + 18.0,
        12.0,
        600,
        &p.secondary,
        false,
    ));
    for child in &g.children {
        group(out, child, p)
    }
    out.push_str("</g>");
}

pub(crate) fn rounded_polyline_path(points: &[Point], radius: f64) -> String {
    rounded_polyline_path_with_jumps(points, radius, &[], 0.0)
}

fn rounded_polyline_path_with_jumps(
    points: &[Point],
    radius: f64,
    jumps: &[Vec<f64>],
    jump_radius: f64,
) -> String {
    if points.is_empty() {
        return String::new();
    }
    if points.len() == 1 {
        return format!("M {},{}", points[0].x, points[0].y);
    }
    let mut corner_radii = vec![0.0; points.len()];
    let mut out_points = points.to_vec();
    let mut in_points = points.to_vec();
    for i in 1..points.len() - 1 {
        let prev = points[i - 1];
        let curr = points[i];
        let next = points[i + 1];
        let dx1 = curr.x - prev.x;
        let dy1 = curr.y - prev.y;
        let dx2 = next.x - curr.x;
        let dy2 = next.y - curr.y;
        let len1 = dx1.hypot(dy1);
        let len2 = dx2.hypot(dy2);
        if len1 < 1e-3 || len2 < 1e-3 {
            continue;
        }
        let cross = (dx1 * dy2 - dy1 * dx2).abs();
        if cross / (len1 * len2) < 1e-3 {
            continue;
        }
        let r = radius.min(len1 * 0.45).min(len2 * 0.45);
        corner_radii[i] = r;
        in_points[i] = Point {
            x: curr.x - (dx1 / len1) * r,
            y: curr.y - (dy1 / len1) * r,
        };
        out_points[i] = Point {
            x: curr.x + (dx2 / len2) * r,
            y: curr.y + (dy2 / len2) * r,
        };
    }

    let mut d = format!("M {},{}", points[0].x, points[0].y);
    for seg_idx in 0..points.len() - 1 {
        let start = if seg_idx > 0 && corner_radii[seg_idx] > 0.0 {
            out_points[seg_idx]
        } else {
            points[seg_idx]
        };
        let end = if seg_idx + 1 < points.len() - 1 && corner_radii[seg_idx + 1] > 0.0 {
            in_points[seg_idx + 1]
        } else {
            points[seg_idx + 1]
        };
        let dx = end.x - start.x;
        let dy = end.y - start.y;
        if dy.abs() < 1e-3
            && dx.abs() > 1e-3
            && jump_radius > 0.0
            && let Some(raw_xs) = jumps.get(seg_idx)
        {
            let min_x = start.x.min(end.x);
            let max_x = start.x.max(end.x);
            let dir_x = if end.x > start.x { 1.0 } else { -1.0 };
            let sweep = usize::from(end.x > start.x);
            let mut xs: Vec<f64> = raw_xs
                .iter()
                .copied()
                .filter(|&x| x > min_x + 2.0 && x < max_x - 2.0)
                .collect();
            xs.sort_by(|a, b| (a * dir_x).total_cmp(&(b * dir_x)));
            xs.dedup_by(|a, b| (*a - *b).abs() < 1.0);
            let mut cursor = start.x;
            for (k, &jx) in xs.iter().enumerate() {
                let next_bound = xs.get(k + 1).copied().unwrap_or(end.x);
                let dist_prev = (jx - cursor) * dir_x;
                let dist_next = (next_bound - jx) * dir_x;
                let r = jump_radius
                    .min(dist_prev * 0.48)
                    .min(dist_next * if k + 1 < xs.len() { 0.45 } else { 0.48 });
                if r >= 1.5 {
                    write!(
                        d,
                        " L {},{} A {r},{r} 0 0,{sweep} {},{}",
                        jx - dir_x * r,
                        start.y,
                        jx + dir_x * r,
                        start.y
                    )
                    .unwrap();
                    cursor = jx + dir_x * r;
                }
            }
        }
        write!(d, " L {},{}", end.x, end.y).unwrap();
        if seg_idx + 1 < points.len() - 1 && corner_radii[seg_idx + 1] > 0.0 {
            let corner = points[seg_idx + 1];
            let out_pt = out_points[seg_idx + 1];
            write!(d, " Q {},{} {},{}", corner.x, corner.y, out_pt.x, out_pt.y).unwrap();
        }
    }
    d
}
fn midpoint(points: &[Point]) -> Point {
    let Some(first) = points.first() else {
        return Point { x: 0.0, y: 0.0 };
    };
    let distance = |a: Point, b: Point| (b.x - a.x).hypot(b.y - a.y);
    let mut remaining = points.windows(2).map(|s| distance(s[0], s[1])).sum::<f64>() / 2.0;
    for pair in points.windows(2) {
        let length = distance(pair[0], pair[1]);
        if length > 0.0 && remaining <= length {
            let t = remaining / length;
            return Point {
                x: pair[0].x + t * (pair[1].x - pair[0].x),
                y: pair[0].y + t * (pair[1].y - pair[0].y),
            };
        }
        remaining -= length;
    }
    points.last().copied().unwrap_or(*first)
}
fn node_shape(n: &PositionedNode, p: &Palette) -> Result<String, String> {
    let (x, y, w, h) = (n.x, n.y, n.width, n.height);
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    let (default_fill, default_stroke) = match n.shape.as_str() {
        "stadium" | "circle" | "doublecircle" => (&p.anchor_fill, &p.anchor_stroke),
        "diamond" | "hexagon" => (&p.decision_fill, &p.decision_stroke),
        "cylinder" | "subroutine" => (&p.data_fill, &p.data_stroke),
        _ => (&p.node_fill, &p.node_stroke),
    };
    let fill = style_color(&n.inline_style, "fill", default_fill)?;
    let stroke = style_color(&n.inline_style, "stroke", default_stroke)?;
    let sw = stroke_width(&n.inline_style, 1.1)?;
    let attrs = format!("fill=\"{fill}\" stroke=\"{stroke}\" stroke-width=\"{sw}\"");
    let rect = |r: f64| {
        format!(
            r##"<rect x="{x}" y="{}" width="{w}" height="{h}" rx="{r}" ry="{r}" fill="#000000" fill-opacity="0.06" stroke="none"/><rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}" ry="{r}" {attrs}/>"##,
            y + 1.5
        )
    };
    let polygon = |points: &[(f64, f64)]| {
        format!(
            "<polygon points=\"{}\" {attrs}/>",
            points
                .iter()
                .map(|(x, y)| format!("{x},{y}"))
                .collect::<Vec<_>>()
                .join(" ")
        )
    };
    Ok(match n.shape.as_str() {
        "rectangle" => rect(6.0),
        "rounded" => rect(6.0),
        "stadium" => rect(h / 2.0),
        "diamond" => polygon(&[(cx, y), (x + w, cy), (cx, y + h), (x, cy)]),
        "circle" => format!(
            r#"<circle cx="{cx}" cy="{cy}" r="{}" {attrs}/>"#,
            w.min(h) / 2.0
        ),
        "doublecircle" => format!(
            r#"<circle cx="{cx}" cy="{cy}" r="{}" {attrs}/><circle cx="{cx}" cy="{cy}" r="{}" {attrs}/>"#,
            w.min(h) / 2.0,
            w.min(h) / 2.0 - 5.0
        ),
        "subroutine" => format!(
            r#"{}<line x1="{}" y1="{y}" x2="{}" y2="{}" stroke="{stroke}" stroke-width="{sw}"/><line x1="{}" y1="{y}" x2="{}" y2="{}" stroke="{stroke}" stroke-width="{sw}"/>"#,
            rect(6.0),
            x + 8.0,
            x + 8.0,
            y + h,
            x + w - 8.0,
            x + w - 8.0,
            y + h
        ),
        "hexagon" => polygon(&[
            (x + h / 4.0, y),
            (x + w - h / 4.0, y),
            (x + w, cy),
            (x + w - h / 4.0, y + h),
            (x + h / 4.0, y + h),
            (x, cy),
        ]),
        "asymmetric" => polygon(&[
            (x + 12.0, y),
            (x + w, y),
            (x + w, y + h),
            (x + 12.0, y + h),
            (x, cy),
        ]),
        "trapezoid" => polygon(&[
            (x + w * 0.15, y),
            (x + w * 0.85, y),
            (x + w, y + h),
            (x, y + h),
        ]),
        "trapezoid-alt" => polygon(&[
            (x, y),
            (x + w, y),
            (x + w * 0.85, y + h),
            (x + w * 0.15, y + h),
        ]),
        "cylinder" => format!(
            r#"<rect x="{x}" y="{}" width="{w}" height="{}" fill="{fill}" stroke="none"/><line x1="{x}" y1="{}" x2="{x}" y2="{}" stroke="{stroke}" stroke-width="{sw}"/><line x1="{}" y1="{}" x2="{}" y2="{}" stroke="{stroke}" stroke-width="{sw}"/><ellipse cx="{cx}" cy="{}" rx="{}" ry="7" {attrs}/><ellipse cx="{cx}" cy="{}" rx="{}" ry="7" {attrs}/>"#,
            y + 7.0,
            h - 14.0,
            y + 7.0,
            y + h - 7.0,
            x + w,
            y + 7.0,
            x + w,
            y + h - 7.0,
            y + h - 7.0,
            w / 2.0,
            y + 7.0,
            w / 2.0
        ),
        "state-start" => format!(
            r#"<circle cx="{cx}" cy="{cy}" r="{}" fill="{}" stroke="none"/>"#,
            w.min(h) / 2.0 - 2.0,
            p.text
        ),
        "state-end" => format!(
            r#"<circle cx="{cx}" cy="{cy}" r="{}" fill="none" stroke="{}" stroke-width="1.5"/><circle cx="{cx}" cy="{cy}" r="{}" fill="{}" stroke="none"/>"#,
            w.min(h) / 2.0 - 2.0,
            p.text,
            w.min(h) / 2.0 - 6.0,
            p.text
        ),
        _ => return Err(format!("Unsupported node shape: {}", n.shape)),
    })
}

fn normalized_edge_points(
    edge: &PositionedEdge,
    nodes: &[PositionedNode],
    out_counts: &BTreeMap<&str, usize>,
) -> Vec<Point> {
    let mut points = edge.points.clone();
    if points.len() < 2 || out_counts.get(edge.source.as_str()).copied().unwrap_or(0) != 1 {
        return points;
    }
    let Some(src) = nodes.iter().find(|n| n.id == edge.source) else {
        return points;
    };
    let Some(dst) = nodes.iter().find(|n| n.id == edge.target) else {
        return points;
    };
    if src.shape == "diamond" || dst.y <= src.y + src.height + 4.0 {
        return points;
    }
    let sx = src.x + src.width * 0.5;
    let sy = src.y + src.height;
    let on_bottom = (points[0].y - sy).abs() <= 2.0
        && points[0].x >= src.x - 1.0
        && points[0].x <= src.x + src.width + 1.0;
    let has_diagonal = points
        .windows(2)
        .any(|w| (w[0].x - w[1].x).abs() > 1.5 && (w[0].y - w[1].y).abs() > 1.5);
    if !on_bottom || has_diagonal {
        let last = *points.last().unwrap();
        if (last.y - sy) > 8.0 {
            if (sx - last.x).abs() < 2.0 {
                return vec![Point { x: sx, y: sy }, Point { x: sx, y: last.y }];
            }
            let mid_y = sy + ((last.y - sy) * 0.45).max(16.0).min(last.y - sy - 12.0);
            return vec![
                Point { x: sx, y: sy },
                Point { x: sx, y: mid_y },
                Point {
                    x: last.x,
                    y: mid_y,
                },
                last,
            ];
        }
    } else if points.len() >= 3 && (points[0].x - points[1].x).abs() < 1.5 {
        points[0].x = sx;
        points[1].x = sx;
    }
    points
}

/// Render positioned geometry to standalone SVG with resolved native colors.
///
/// No remote resources are imported. Use a locally installed font for stable
/// raster comparisons; `Inter` falls back to the platform sans-serif font.
pub fn render_svg(graph: &PositionedGraph, options: &RenderOptions) -> Result<String, String> {
    if !graph.width.is_finite()
        || !graph.height.is_finite()
        || graph.width <= 0.0
        || graph.height <= 0.0
    {
        return Err("SVG dimensions must be finite and positive.".into());
    }
    let p = theme::resolve(&options.colors)?;
    let mut out = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {} {}" width="{}" height="{}" font-family="{}, -apple-system, BlinkMacSystemFont, 'PingFang SC', 'Helvetica Neue', sans-serif">"#,
        graph.width,
        graph.height,
        graph.width,
        graph.height,
        escape(&options.font)
    );
    if !options.transparent {
        write!(out, r#"<rect width="100%" height="100%" fill="{}"/>"#, p.bg).unwrap()
    }
    out.push_str("<defs>");
    marker(&mut out, "arrowhead", &p.arrow);
    let mut markers = BTreeMap::new();
    for edge in &graph.edges {
        if let Some(color) = edge.inline_style.get("stroke") {
            let color = theme::color(color)?;
            if !markers.contains_key(&color) {
                let id = format!("arrowhead-custom-{}", markers.len());
                marker(&mut out, &id, &color);
                markers.insert(color, id);
            }
        }
    }
    out.push_str("</defs>");
    for g in &graph.groups {
        group(&mut out, g, &p)
    }
    let mut out_counts: BTreeMap<&str, usize> = BTreeMap::new();
    for edge in &graph.edges {
        *out_counts.entry(edge.source.as_str()).or_insert(0) += 1;
    }
    let polylines: Vec<Vec<Point>> = graph
        .edges
        .iter()
        .map(|edge| {
            if edge.points.len() < 2 {
                Vec::new()
            } else {
                normalized_edge_points(edge, &graph.nodes, &out_counts)
            }
        })
        .collect();
    // Collect vertical segments across all edges to place bridge arcs on crossing horizontal segments.
    let mut vertical_segments: Vec<(usize, f64, f64, f64)> = Vec::new();
    for (edge_idx, pts) in polylines.iter().enumerate() {
        for seg in pts.windows(2) {
            if (seg[0].x - seg[1].x).abs() < 1e-3 && (seg[0].y - seg[1].y).abs() > 1e-3 {
                vertical_segments.push((
                    edge_idx,
                    seg[0].x,
                    seg[0].y.min(seg[1].y),
                    seg[0].y.max(seg[1].y),
                ));
            }
        }
    }
    for (edge_idx, edge) in graph.edges.iter().enumerate() {
        let normalized = &polylines[edge_idx];
        if normalized.len() < 2 {
            continue;
        }
        let color = style_color(&edge.inline_style, "stroke", &p.line)?;
        let width = stroke_width(
            &edge.inline_style,
            if edge.style == "thick" { 2.2 } else { 1.25 },
        )?;
        let id = if edge.inline_style.contains_key("stroke") {
            markers.get(&color).unwrap().as_str()
        } else {
            "arrowhead"
        };
        let jumps: Vec<Vec<f64>> = normalized
            .windows(2)
            .map(|seg| {
                if (seg[0].y - seg[1].y).abs() >= 1e-3 || (seg[0].x - seg[1].x).abs() <= 1e-3 {
                    return Vec::new();
                }
                let hx_min = seg[0].x.min(seg[1].x);
                let hx_max = seg[0].x.max(seg[1].x);
                let hy = seg[0].y;
                vertical_segments
                    .iter()
                    .filter(|&&(other_idx, vx, vy_min, vy_max)| {
                        other_idx != edge_idx
                            && vx > hx_min + 1.0
                            && vx < hx_max - 1.0
                            && hy > vy_min + 1.0
                            && hy < vy_max - 1.0
                    })
                    .map(|&(_, vx, _, _)| vx)
                    .collect()
            })
            .collect();
        let path = rounded_polyline_path_with_jumps(normalized, 9.0, &jumps, 4.5);
        write!(out,r#"<path class="edge" data-from="{}" data-to="{}" data-style="{}" data-arrow-start="{}" data-arrow-end="{}" d="{path}" fill="none" stroke="{color}" stroke-width="{width}" stroke-linecap="round" stroke-linejoin="round""#,escape(&edge.source),escape(&edge.target),escape(&edge.style),edge.has_arrow_start,edge.has_arrow_end).unwrap();
        if let Some(label) = &edge.label {
            write!(out, " data-label=\"{}\"", escape(label)).unwrap()
        }
        if edge.style == "dotted" {
            out.push_str(" stroke-dasharray=\"4 4\"")
        }
        if edge.has_arrow_start {
            write!(out, " marker-start=\"url(#{id}-start)\"").unwrap()
        }
        if edge.has_arrow_end {
            write!(out, " marker-end=\"url(#{id})\"").unwrap()
        }
        out.push_str("/>");
    }
    for edge in &graph.edges {
        let Some(label) = edge.label.as_ref().filter(|label| !label.is_empty()) else {
            continue;
        };
        let middle = edge
            .label_position
            .unwrap_or_else(|| midpoint(&edge.points));
        let metrics = measure_multiline_text(label, 11.0, 400);
        let (w, h) = (metrics.width + 14.0, metrics.height + 10.0);
        write!(out,r#"<g class="edge-label" data-from="{}" data-to="{}" data-label="{}"><rect x="{}" y="{}" width="{w}" height="{h}" rx="4" ry="4" fill="{}" fill-opacity="0.92" stroke="none"/>"#,escape(&edge.source),escape(&edge.target),escape(label),middle.x-w/2.0,middle.y-h/2.0,p.group_header).unwrap();
        out.push_str(&text(
            label,
            middle.x,
            middle.y,
            11.0,
            400,
            &p.secondary,
            true,
        ));
        out.push_str("</g>");
    }
    for n in &graph.nodes {
        write!(
            out,
            r#"<g class="node" data-id="{}" data-label="{}" data-shape="{}">"#,
            escape(&n.id),
            escape(&n.label),
            escape(&n.shape)
        )
        .unwrap();
        out.push_str(&node_shape(n, &p)?);
        if !n.label.is_empty() || !matches!(n.shape.as_str(), "state-start" | "state-end") {
            let color = style_color(&n.inline_style, "color", &p.text)?;
            out.push_str(&text(
                &n.label,
                n.x + n.width / 2.0,
                n.y + n.height / 2.0,
                13.0,
                500,
                &color,
                true,
            ));
        }
        out.push_str("</g>");
    }
    out.push_str("</svg>");
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inline_formatting_is_svg_not_html() {
        assert_eq!(
            line_content("<b>Bold <i>both</i></b>"),
            "<tspan font-weight=\"bold\">Bold </tspan><tspan font-weight=\"bold\" font-style=\"italic\">both</tspan>"
        );
        assert_eq!(
            line_content("<script>alert(1)</script>"),
            "&lt;script&gt;alert(1)&lt;/script&gt;"
        );
    }
    #[test]
    fn multiline_baseline_matches_upstream() {
        let result = text("First\nSecond", 50.0, 30.0, 13.0, 500, "#000000", true);
        let dy: Vec<f64> = Regex::new(r#"dy="([^"]+)""#)
            .unwrap()
            .captures_iter(&result)
            .map(|c| c[1].parse().unwrap())
            .collect();
        assert_eq!(dy.len(), 2);
        assert!((dy[0] + 3.9).abs() < 1e-12);
        assert!((dy[1] - 16.9).abs() < 1e-12);
    }
    #[test]
    fn repeated_edge_points_have_finite_midpoint() {
        let midpoint = midpoint(&[Point { x: 1.0, y: 2.0 }, Point { x: 1.0, y: 2.0 }]);
        assert_eq!(midpoint.x, 1.0);
        assert_eq!(midpoint.y, 2.0);
    }
    #[test]
    fn crossing_orthogonal_edges_render_jump_arc() {
        let graph = PositionedGraph {
            width: 200.0,
            height: 200.0,
            groups: vec![],
            nodes: vec![
                PositionedNode {
                    id: "A".into(),
                    label: "A".into(),
                    shape: "rectangle".into(),
                    x: 10.0,
                    y: 40.0,
                    width: 40.0,
                    height: 30.0,
                    inline_style: BTreeMap::new(),
                },
                PositionedNode {
                    id: "B".into(),
                    label: "B".into(),
                    shape: "rectangle".into(),
                    x: 140.0,
                    y: 40.0,
                    width: 40.0,
                    height: 30.0,
                    inline_style: BTreeMap::new(),
                },
            ],
            edges: vec![
                PositionedEdge {
                    source: "A".into(),
                    target: "B".into(),
                    label: None,
                    style: "solid".into(),
                    has_arrow_start: false,
                    has_arrow_end: true,
                    points: vec![Point { x: 50.0, y: 55.0 }, Point { x: 140.0, y: 55.0 }],
                    label_position: None,
                    inline_style: BTreeMap::new(),
                },
                PositionedEdge {
                    source: "B".into(),
                    target: "A".into(),
                    label: None,
                    style: "solid".into(),
                    has_arrow_start: false,
                    has_arrow_end: true,
                    points: vec![Point { x: 95.0, y: 10.0 }, Point { x: 95.0, y: 120.0 }],
                    label_position: None,
                    inline_style: BTreeMap::new(),
                },
            ],
        };
        let svg = render_svg(&graph, &RenderOptions::default()).unwrap();
        assert!(
            svg.contains(" A 4.5,4.5 0 0,1 "),
            "expected jump arc in SVG: {svg}"
        );
    }
    #[test]
    fn right_to_left_and_dense_crossings_shrink_jump_radius_cleanly() {
        let points = vec![Point { x: 120.0, y: 50.0 }, Point { x: 20.0, y: 50.0 }];
        // Two closely-spaced crossings (6px apart) on a right-to-left segment.
        let path = rounded_polyline_path_with_jumps(&points, 9.0, &[vec![70.0, 76.0]], 4.5);
        assert!(
            path.contains("0 0,0 "),
            "expected upward RTL sweep=0 arc: {path}"
        );
        // Radius must shrink below 4.5 so consecutive arcs do not overlap.
        assert!(
            !path.contains("A 4.5,4.5 0 0,0 71.5"),
            "arcs would overlap: {path}"
        );
    }
}
