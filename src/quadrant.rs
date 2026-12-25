//! Native quadrant chart renderer.
use crate::{
    RenderOptions,
    metrics::{measure_text_width, wrap_text},
    render::{escape, plain_text},
    theme,
    xychart::{mix, series_color},
};
use std::fmt::Write;

const MAX_POINTS: usize = 200;
const MAX_TITLE_WIDTH: f64 = 520.0;

#[derive(Clone, Debug)]
enum AxisLabels {
    Pair { low: String, high: String },
    Single(String),
}

#[derive(Clone, Debug)]
struct Point {
    label: String,
    x: f64,
    y: f64,
}

#[derive(Clone, Debug)]
struct QuadrantChart {
    title: Option<String>,
    x_axis: Option<AxisLabels>,
    y_axis: Option<AxisLabels>,
    quadrant_titles: [Option<String>; 4],
    points: Vec<Point>,
}

#[derive(Clone, Copy, Debug)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

impl Rect {
    fn right(self) -> f64 {
        self.x + self.w
    }
    fn bottom(self) -> f64 {
        self.y + self.h
    }
    fn expanded(self, margin: f64) -> Rect {
        Rect {
            x: self.x - margin,
            y: self.y - margin,
            w: self.w + margin * 2.0,
            h: self.h + margin * 2.0,
        }
    }
    fn intersects(self, other: Rect) -> bool {
        self.x < other.right()
            && self.right() > other.x
            && self.y < other.bottom()
            && self.bottom() > other.y
    }
}

fn overlap_area(a: Rect, b: Rect) -> f64 {
    let w = (a.right().min(b.right()) - a.x.max(b.x)).max(0.0);
    let h = (a.bottom().min(b.bottom()) - a.y.max(b.y)).max(0.0);
    w * h
}

fn strip_quotes(value: &str) -> String {
    let value = value.trim();
    if value.len() >= 2 && value.starts_with('"') && value.ends_with('"') {
        value[1..value.len() - 1].to_string()
    } else {
        value.to_string()
    }
}

fn keyword_rest<'a>(line: &'a str, keyword: &str) -> Option<&'a str> {
    let prefix = line.get(..keyword.len())?;
    if !prefix.eq_ignore_ascii_case(keyword) {
        return None;
    }
    let rest = &line[keyword.len()..];
    if rest.is_empty() || rest.starts_with(char::is_whitespace) {
        Some(rest.trim())
    } else {
        None
    }
}

fn parse_axis(line: &str, keyword: &str, line_no: usize) -> Result<AxisLabels, String> {
    let rest = keyword_rest(line, keyword)
        .ok_or_else(|| format!("Line {line_no}: invalid {keyword} definition"))?;
    if rest.is_empty() {
        return Err(format!("Line {line_no}: {keyword} requires a label"));
    }
    if let Some((low, high)) = rest.split_once("-->") {
        let low = strip_quotes(low);
        let high = strip_quotes(high);
        if low.is_empty() || high.is_empty() {
            return Err(format!(
                "Line {line_no}: {keyword} requires both low and high labels"
            ));
        }
        Ok(AxisLabels::Pair { low, high })
    } else {
        Ok(AxisLabels::Single(strip_quotes(rest)))
    }
}

fn parse_coordinate(text: &str, line_no: usize) -> Result<f64, String> {
    let value: f64 = text
        .parse()
        .map_err(|_| format!("Line {line_no}: invalid point coordinate"))?;
    if !value.is_finite() || !(0.0..=1.0).contains(&value) {
        return Err(format!(
            "Line {line_no}: point coordinates must be finite and within [0, 1]"
        ));
    }
    Ok(value)
}

fn parse_point(line: &str, line_no: usize) -> Result<Point, String> {
    let (label_part, rest) = line
        .split_once(':')
        .ok_or_else(|| format!("Line {line_no}: expected 'Label: [x, y]'"))?;
    let label = strip_quotes(label_part);
    if label.is_empty() {
        return Err(format!("Line {line_no}: point label cannot be empty"));
    }
    let rest = rest.trim();
    let inner = rest
        .strip_prefix('[')
        .ok_or_else(|| format!("Line {line_no}: point coordinates must start with '['"))?;
    let close = inner
        .find(']')
        .ok_or_else(|| format!("Line {line_no}: missing closing ']' for point coordinates"))?;
    let coordinates = &inner[..close];
    let mut parts = coordinates.split(',');
    let x_text = parts
        .next()
        .ok_or_else(|| format!("Line {line_no}: point requires x and y coordinates"))?;
    let y_text = parts
        .next()
        .ok_or_else(|| format!("Line {line_no}: point requires x and y coordinates"))?;
    if parts.next().is_some() {
        return Err(format!(
            "Line {line_no}: point requires exactly two coordinates"
        ));
    }
    let x = parse_coordinate(x_text.trim(), line_no)?;
    let y = parse_coordinate(y_text.trim(), line_no)?;
    Ok(Point { label, x, y })
}

fn parse(source: &str) -> Result<QuadrantChart, String> {
    if source.len() > 65_536 {
        return Err("Quadrant chart exceeds the 64 KiB input limit".into());
    }
    let mut lines = source
        .lines()
        .enumerate()
        .map(|(i, line)| (i + 1, line.trim()))
        .filter(|(_, line)| !line.is_empty() && !line.starts_with("%%"));
    let (header_no, header) = lines.next().ok_or("Empty quadrant chart")?;
    if !header.eq_ignore_ascii_case("quadrantChart") {
        return Err(format!("Line {header_no}: expected 'quadrantChart' header"));
    }
    let mut chart = QuadrantChart {
        title: None,
        x_axis: None,
        y_axis: None,
        quadrant_titles: [None, None, None, None],
        points: Vec::new(),
    };
    for (line_no, line) in lines {
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("acctitle") || lower.starts_with("accdescr") {
            continue;
        }
        if let Some(rest) = keyword_rest(line, "title") {
            if rest.is_empty() {
                return Err(format!("Line {line_no}: title requires text"));
            }
            chart.title = Some(strip_quotes(rest));
            continue;
        }
        if keyword_rest(line, "x-axis").is_some() {
            if chart.x_axis.is_some() {
                return Err(format!("Line {line_no}: duplicate x-axis definition"));
            }
            chart.x_axis = Some(parse_axis(line, "x-axis", line_no)?);
            continue;
        }
        if keyword_rest(line, "y-axis").is_some() {
            if chart.y_axis.is_some() {
                return Err(format!("Line {line_no}: duplicate y-axis definition"));
            }
            chart.y_axis = Some(parse_axis(line, "y-axis", line_no)?);
            continue;
        }
        let mut matched_quadrant = false;
        for (index, keyword) in ["quadrant-1", "quadrant-2", "quadrant-3", "quadrant-4"]
            .iter()
            .enumerate()
        {
            if let Some(rest) = keyword_rest(line, keyword) {
                if rest.is_empty() {
                    return Err(format!("Line {line_no}: {keyword} requires a title"));
                }
                chart.quadrant_titles[index] = Some(strip_quotes(rest));
                matched_quadrant = true;
                break;
            }
        }
        if matched_quadrant {
            continue;
        }
        if line.contains(':') {
            if chart.points.len() >= MAX_POINTS {
                return Err(format!(
                    "Quadrant chart supports at most {MAX_POINTS} points"
                ));
            }
            chart.points.push(parse_point(line, line_no)?);
            continue;
        }
        return Err(format!("Line {line_no}: unsupported quadrant chart syntax"));
    }
    if chart.points.is_empty() {
        return Err("Quadrant chart requires at least one point".into());
    }
    Ok(chart)
}

fn candidate_boxes(px: f64, py: f64, w: f64, h: f64, inner: Rect) -> Vec<Rect> {
    let mut boxes = Vec::new();
    for radius in [10.0, 16.0, 24.0, 34.0, 46.0, 60.0, 78.0] {
        let mut push = |x: f64, y: f64| {
            boxes.push(Rect {
                x: x.clamp(inner.x, inner.right() - w),
                y: y.clamp(inner.y, inner.bottom() - h),
                w,
                h,
            });
        };
        push(px + radius, py - h / 2.0);
        push(px - radius - w, py - h / 2.0);
        push(px - w / 2.0, py - radius - h);
        push(px - w / 2.0, py + radius);
        push(px + radius * 0.7, py - radius * 0.7 - h);
        push(px - radius * 0.7 - w, py - radius * 0.7 - h);
        push(px + radius * 0.7, py + radius * 0.7);
        push(px - radius * 0.7 - w, py + radius * 0.7);
    }
    boxes
}

fn place_label(
    px: f64,
    py: f64,
    w: f64,
    h: f64,
    inner: Rect,
    occupied: &[Rect],
    dots: &[(f64, f64)],
) -> Rect {
    let candidates = candidate_boxes(px, py, w, h, inner);
    for candidate in &candidates {
        let inflated = candidate.expanded(2.0);
        let hits_label = occupied
            .iter()
            .any(|occupied| inflated.intersects(*occupied));
        let hits_dot = dots.iter().any(|(dx, dy)| {
            *dx >= candidate.x - 3.0
                && *dx <= candidate.right() + 3.0
                && *dy >= candidate.y - 3.0
                && *dy <= candidate.bottom() + 3.0
        });
        if !hits_label && !hits_dot {
            return *candidate;
        }
    }
    let mut best = candidates[0];
    let mut best_score = f64::INFINITY;
    for candidate in candidates {
        let mut score = 0.0;
        for occupied in occupied {
            score += overlap_area(candidate.expanded(2.0), *occupied);
        }
        for (dx, dy) in dots {
            if *dx >= candidate.x - 3.0
                && *dx <= candidate.right() + 3.0
                && *dy >= candidate.y - 3.0
                && *dy <= candidate.bottom() + 3.0
            {
                score += 100.0;
            }
        }
        if score < best_score {
            best_score = score;
            best = candidate;
        }
    }
    best
}

/// Render a quadrant chart to a self-contained static SVG.
pub fn render(source: &str, options: &RenderOptions) -> Result<String, String> {
    if source.len() > 65_536 {
        return Err("Quadrant chart exceeds the 64 KiB input limit".into());
    }
    let chart = parse(source)?;
    let p = theme::resolve(&options.colors)?;
    let accent = options.colors.accent.as_deref().unwrap_or("#3b82f6");
    let colors: Vec<String> = (0..4)
        .map(|index| series_color(index, accent, &p.bg))
        .collect::<Result<_, _>>()?;
    let padding = options.padding;

    let title_text = chart
        .title
        .as_ref()
        .map(|title| wrap_text(title, MAX_TITLE_WIDTH, 18.0, 600).join("\n"));
    let title_line_height = 18.0 * 1.3;
    let title_height = chart
        .title
        .as_ref()
        .map(|_| title_text.as_deref().unwrap_or("").split('\n').count() as f64 * title_line_height)
        .unwrap_or(0.0);
    let title_width = title_text
        .as_deref()
        .map(|text| {
            text.split('\n')
                .map(|line| measure_text_width(line, 18.0, 600))
                .fold(0.0, f64::max)
        })
        .unwrap_or(0.0);

    let plot_w: f64 = 420.0;
    let plot_h: f64 = 420.0;
    let left_margin: f64 = 58.0;
    let right_margin: f64 = 22.0;
    let base_content_width: f64 = left_margin + plot_w + right_margin;
    let inner_width = base_content_width.max(title_width);
    let width = padding * 2.0 + inner_width;
    let offset_x = padding + (inner_width - base_content_width) / 2.0;
    let content_top = padding
        + if chart.title.is_some() {
            title_height + 18.0
        } else {
            0.0
        };
    let plot_x = offset_x + left_margin;
    let plot_y = content_top + 8.0;
    let plot_right = plot_x + plot_w;
    let plot_bottom = plot_y + plot_h;
    let x_label_y = plot_bottom + 28.0;
    let height = x_label_y + 18.0 + padding;

    let mut out = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" class="quadrant-chart" width="{width}" height="{height}" viewBox="0 0 {width} {height}" font-family="{}, system-ui, sans-serif">"#,
        escape(&options.font)
    );
    if !options.transparent {
        write!(out, r#"<rect width="100%" height="100%" fill="{}"/>"#, p.bg).unwrap();
    }
    if let Some(title) = &title_text {
        out.push_str(&plain_text(
            title,
            width / 2.0,
            padding + title_height / 2.0,
            18.0,
            600,
            &p.text,
            "middle",
        ));
    }

    let half_w = plot_w / 2.0;
    let half_h = plot_h / 2.0;
    let fills: Vec<String> = colors
        .iter()
        .map(|color| mix(&p.bg, color, 0.09))
        .collect::<Result<_, _>>()?;
    let quadrants = [
        (plot_x + half_w, plot_y),
        (plot_x, plot_y),
        (plot_x, plot_y + half_h),
        (plot_x + half_w, plot_y + half_h),
    ];
    for (index, (x, y)) in quadrants.iter().enumerate() {
        write!(
            out,
            r#"<rect class="quadrant-fill" data-quadrant="{}" x="{x}" y="{y}" width="{half_w}" height="{half_h}" fill="{}"/>"#,
            index + 1,
            fills[index]
        )
        .unwrap();
    }
    write!(
        out,
        r#"<line x1="{}" y1="{plot_y}" x2="{}" y2="{plot_bottom}" stroke="{}" stroke-width="1" stroke-dasharray="4 4"/>"#,
        plot_x + half_w,
        plot_x + half_w,
        p.line
    )
    .unwrap();
    write!(
        out,
        r#"<line x1="{plot_x}" y1="{}" x2="{plot_right}" y2="{}" stroke="{}" stroke-width="1" stroke-dasharray="4 4"/>"#,
        plot_y + half_h,
        plot_y + half_h,
        p.line
    )
    .unwrap();
    write!(
        out,
        r#"<rect class="quadrant-border" x="{plot_x}" y="{plot_y}" width="{plot_w}" height="{plot_h}" fill="none" stroke="{}" stroke-width="1.3"/>"#,
        p.line
    )
    .unwrap();

    let mut occupied: Vec<Rect> = Vec::new();
    let title_font = 12.5;
    let title_line_height = title_font * 1.3;
    let title_max_width = half_w - 24.0;
    for (index, title) in chart.quadrant_titles.iter().enumerate() {
        let Some(title) = title else {
            continue;
        };
        let lines = wrap_text(title, title_max_width, title_font, 600);
        let block_h = lines.len() as f64 * title_line_height;
        let block_w = lines
            .iter()
            .map(|line| measure_text_width(line, title_font, 600))
            .fold(0.0, f64::max);
        let top_side = index < 2;
        let right_side = index == 0 || index == 3;
        let anchor = if right_side { "end" } else { "start" };
        let x = if right_side {
            plot_right - 12.0
        } else {
            plot_x + 12.0
        };
        let center_y = if top_side {
            plot_y + 10.0 + block_h / 2.0
        } else {
            plot_bottom - 10.0 - block_h / 2.0
        };
        let rect_x = if right_side { x - block_w } else { x };
        occupied.push(Rect {
            x: rect_x,
            y: center_y - block_h / 2.0,
            w: block_w,
            h: block_h,
        });
        out.push_str(&plain_text(
            &lines.join("\n"),
            x,
            center_y,
            title_font,
            600,
            &p.secondary,
            anchor,
        ));
    }

    let dot_positions: Vec<(f64, f64)> = chart
        .points
        .iter()
        .map(|point| (plot_x + point.x * plot_w, plot_bottom - point.y * plot_h))
        .collect();
    let inner = Rect {
        x: plot_x + 4.0,
        y: plot_y + 4.0,
        w: plot_w - 8.0,
        h: plot_h - 8.0,
    };
    let label_font = 12.0;
    let label_height = 17.0;
    let label_boxes: Vec<Rect> = chart
        .points
        .iter()
        .zip(&dot_positions)
        .map(|(point, (px, py))| {
            let text_width = measure_text_width(&point.label, label_font, 500);
            let box_width = text_width + 6.0;
            let placed = place_label(
                *px,
                *py,
                box_width,
                label_height,
                inner,
                &occupied,
                &dot_positions,
            );
            occupied.push(placed);
            placed
        })
        .collect();

    for (index, (point, (px, py))) in chart.points.iter().zip(&dot_positions).enumerate() {
        let color = &colors[index % colors.len()];
        let box_rect = label_boxes[index];
        write!(
            out,
            r#"<g class="quadrant-point" data-label="{}" data-x="{}" data-y="{}">"#,
            escape(&point.label),
            point.x,
            point.y
        )
        .unwrap();
        write!(
            out,
            r#"<circle cx="{px:.3}" cy="{py:.3}" r="5.5" fill="{color}" stroke="{}" stroke-width="1.5"/>"#,
            p.bg
        )
        .unwrap();
        out.push_str(&plain_text(
            &point.label,
            box_rect.x + 3.0,
            box_rect.y + box_rect.h / 2.0,
            label_font,
            500,
            &p.text,
            "start",
        ));
        out.push_str("</g>");
    }

    if let Some(labels) = &chart.x_axis {
        match labels {
            AxisLabels::Pair { low, high } => {
                out.push_str(&plain_text(
                    low,
                    plot_x,
                    x_label_y,
                    12.0,
                    500,
                    &p.secondary,
                    "start",
                ));
                out.push_str(&plain_text(
                    high,
                    plot_right,
                    x_label_y,
                    12.0,
                    500,
                    &p.secondary,
                    "end",
                ));
            }
            AxisLabels::Single(text) => {
                out.push_str(&plain_text(
                    text,
                    plot_x + half_w,
                    x_label_y,
                    12.0,
                    500,
                    &p.secondary,
                    "middle",
                ));
            }
        }
    }
    if let Some(labels) = &chart.y_axis {
        let y_x = plot_x - 26.0;
        let mut rotated_label = |text: &str, y: f64| {
            write!(
                out,
                r#"<g transform="translate({y_x} {y}) rotate(-90)">{}</g>"#,
                plain_text(text, 0.0, 0.0, 12.0, 500, &p.secondary, "middle")
            )
            .unwrap();
        };
        match labels {
            AxisLabels::Pair { low, high } => {
                rotated_label(high, plot_y + 44.0);
                rotated_label(low, plot_bottom - 44.0);
            }
            AxisLabels::Single(text) => rotated_label(text, plot_y + half_h),
        }
    }
    out.push_str("</svg>");
    Ok(out)
}
