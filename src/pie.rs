//! Native pie chart renderer.
use crate::{
    RenderOptions,
    metrics::{measure_text_width, wrap_text},
    render::{escape, plain_text},
    theme::{self, readable_on},
    xychart::series_color,
};
use std::{
    f64::consts::{PI, TAU},
    fmt::Write,
};

const MAX_SLICES: usize = 200;
const MAX_LEGEND_TEXT_WIDTH: f64 = 220.0;
const TITLE_MAX_WIDTH: f64 = 520.0;

#[derive(Clone, Debug)]
struct Slice {
    label: String,
    value: f64,
}

#[derive(Clone, Debug)]
struct PieChart {
    title: Option<String>,
    show_data: bool,
    slices: Vec<Slice>,
}

fn strip_quotes(value: &str) -> String {
    let value = value.trim();
    if value.len() >= 2 && value.starts_with('"') && value.ends_with('"') {
        value[1..value.len() - 1].to_string()
    } else {
        value.to_string()
    }
}

fn parse_header(header: &str, line_no: usize) -> Result<(bool, Option<String>), String> {
    let lower = header.to_ascii_lowercase();
    if lower != "pie" && !lower.starts_with("pie ") {
        return Err(format!("Line {line_no}: expected 'pie' header"));
    }
    let mut rest = header[3..].trim();
    let mut show_data = false;
    let mut title = None;
    while !rest.is_empty() {
        let lower_rest = rest.to_ascii_lowercase();
        if lower_rest == "showdata" {
            show_data = true;
            rest = "";
        } else if lower_rest.starts_with("showdata ") {
            show_data = true;
            rest = rest[8..].trim();
        } else if lower_rest == "title" {
            return Err(format!("Line {line_no}: title requires text"));
        } else if lower_rest.starts_with("title ") {
            let value = rest[5..].trim();
            if value.is_empty() {
                return Err(format!("Line {line_no}: title requires text"));
            }
            title = Some(strip_quotes(value));
            rest = "";
        } else {
            return Err(format!("Line {line_no}: unexpected header option '{rest}'"));
        }
    }
    Ok((show_data, title))
}

fn parse_slice(line: &str, line_no: usize) -> Result<Slice, String> {
    let rest = line
        .strip_prefix('"')
        .ok_or_else(|| format!("Line {line_no}: slice label must be enclosed in double quotes"))?;
    let end = rest
        .find('"')
        .ok_or_else(|| format!("Line {line_no}: unterminated quoted slice label"))?;
    let label = rest[..end].trim();
    if label.is_empty() {
        return Err(format!("Line {line_no}: slice label cannot be empty"));
    }
    let after_quote = rest[end + 1..].trim();
    let value_text = after_quote
        .strip_prefix(':')
        .ok_or_else(|| format!("Line {line_no}: expected ':' after slice label"))?
        .trim();
    if value_text.is_empty() {
        return Err(format!("Line {line_no}: missing slice value"));
    }
    let value: f64 = value_text
        .parse()
        .map_err(|_| format!("Line {line_no}: invalid numeric slice value"))?;
    if !value.is_finite() || value <= 0.0 {
        return Err(format!(
            "Line {line_no}: slice value must be positive and finite"
        ));
    }
    Ok(Slice {
        label: label.to_string(),
        value,
    })
}

fn parse(source: &str) -> Result<PieChart, String> {
    if source.len() > 65_536 {
        return Err("Pie chart exceeds the 64 KiB input limit".into());
    }
    let mut lines = source
        .lines()
        .enumerate()
        .map(|(i, line)| (i + 1, line.trim()))
        .filter(|(_, line)| !line.is_empty() && !line.starts_with("%%"));
    let (header_no, header) = lines.next().ok_or("Empty pie chart")?;
    let (show_data, mut title) = parse_header(header, header_no)?;
    let mut slices = Vec::new();
    for (line_no, line) in lines {
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("acctitle") || lower.starts_with("accdescr") {
            continue;
        }
        if lower == "title" {
            return Err(format!("Line {line_no}: title requires text"));
        }
        if lower.starts_with("title ") {
            let value = line[5..].trim();
            if value.is_empty() {
                return Err(format!("Line {line_no}: title requires text"));
            }
            title = Some(strip_quotes(value));
            continue;
        }
        if slices.len() >= MAX_SLICES {
            return Err(format!("Pie chart supports at most {MAX_SLICES} slices"));
        }
        slices.push(parse_slice(line, line_no)?);
    }
    if slices.is_empty() {
        return Err("Pie chart requires at least one slice".into());
    }
    let total: f64 = slices.iter().map(|slice| slice.value).sum();
    if !total.is_finite() || total <= 0.0 {
        return Err("Pie chart slice values must sum to a positive finite number".into());
    }
    Ok(PieChart {
        title,
        show_data,
        slices,
    })
}

fn format_number(value: f64) -> String {
    if (value - value.round()).abs() < 1e-9 && value.abs() < 1e15 {
        format!("{value:.0}")
    } else {
        let text = format!("{value:.4}");
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

fn format_percentage(percent: f64) -> String {
    let tenths = (percent * 10.0).round();
    if (tenths - percent * 10.0).abs() < 0.05 {
        format!("{percent:.0}%")
    } else {
        format!("{percent:.1}%")
    }
}

/// Render a pie chart to a self-contained static SVG.
pub fn render(source: &str, options: &RenderOptions) -> Result<String, String> {
    if source.len() > 65_536 {
        return Err("Pie chart exceeds the 64 KiB input limit".into());
    }
    let chart = parse(source)?;
    let p = theme::resolve(&options.colors)?;
    let accent = options.colors.accent.as_deref().unwrap_or("#3b82f6");
    let colors: Vec<String> = (0..chart.slices.len())
        .map(|index| series_color(index, accent, &p.bg))
        .collect::<Result<_, _>>()?;
    let total: f64 = chart.slices.iter().map(|slice| slice.value).sum();
    let padding = options.padding;

    let title_lines = chart
        .title
        .as_ref()
        .map(|title| wrap_text(title, TITLE_MAX_WIDTH, 18.0, 600).join("\n"));
    let title_line_height = 18.0 * 1.3;
    let title_height = chart
        .title
        .as_ref()
        .map(|_| {
            title_lines.as_deref().unwrap_or("").split('\n').count() as f64 * title_line_height
        })
        .unwrap_or(0.0);
    let title_width = title_lines
        .as_deref()
        .map(|text| {
            text.split('\n')
                .map(|line| measure_text_width(line, 18.0, 600))
                .fold(0.0, f64::max)
        })
        .unwrap_or(0.0);

    let legend_entries: Vec<(String, Vec<String>, f64)> = chart
        .slices
        .iter()
        .map(|slice| {
            let text = if chart.show_data {
                format!("{} ({})", slice.label, format_number(slice.value))
            } else {
                slice.label.clone()
            };
            let lines = wrap_text(&text, MAX_LEGEND_TEXT_WIDTH, 13.0, 400);
            let width = lines
                .iter()
                .map(|line| measure_text_width(line, 13.0, 400))
                .fold(0.0, f64::max);
            (text, lines, width)
        })
        .collect();
    let legend_line_height = 13.0 * 1.3;
    let legend_item_gap = 10.0;
    let legend_heights: Vec<f64> = legend_entries
        .iter()
        .map(|(_, lines, _)| lines.len() as f64 * legend_line_height)
        .collect();
    let legend_height = legend_heights.iter().sum::<f64>()
        + legend_item_gap * legend_entries.len().saturating_sub(1) as f64;
    let legend_width = 20.0
        + legend_entries
            .iter()
            .map(|(_, _, width)| *width)
            .fold(0.0, f64::max);

    let radius = 124.0;
    let diameter = radius * 2.0;
    let pie_gap = 28.0;
    let content_width = diameter + pie_gap + legend_width;
    let inner_width = content_width.max(title_width);
    let width = padding * 2.0 + inner_width;
    let content_left = padding + (inner_width - content_width) / 2.0;
    let content_top = padding
        + if chart.title.is_some() {
            title_height + 16.0
        } else {
            0.0
        };
    let content_height = diameter.max(legend_height);
    let height = content_top + content_height + padding;

    let mut out = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" class="pie" width="{width}" height="{height}" viewBox="0 0 {width} {height}" font-family="{}, system-ui, sans-serif">"#,
        escape(&options.font)
    );
    if !options.transparent {
        write!(out, r#"<rect width="100%" height="100%" fill="{}"/>"#, p.bg).unwrap();
    }
    if let Some(title) = &title_lines {
        let title_center_y = padding + title_height / 2.0;
        out.push_str(&plain_text(
            title,
            width / 2.0,
            title_center_y,
            18.0,
            600,
            &p.text,
            "middle",
        ));
    }

    let cx = content_left + radius;
    let cy = content_top + radius;
    let separator = &p.bg;
    let mut start_angle = -PI / 2.0;
    for (index, slice) in chart.slices.iter().enumerate() {
        let fraction = slice.value / total;
        let sweep = fraction * TAU;
        let end_angle = start_angle + sweep;
        let color = &colors[index];
        let value_text = format_number(slice.value);
        write!(
            out,
            r#"<g class="pie-slice" data-label="{}" data-value="{value_text}">"#,
            escape(&slice.label)
        )
        .unwrap();
        if chart.slices.len() == 1 {
            write!(
                out,
                r#"<circle cx="{cx}" cy="{cy}" r="{radius}" fill="{color}" stroke="{separator}" stroke-width="2"/>"#
            )
            .unwrap();
        } else {
            let x1 = cx + radius * start_angle.cos();
            let y1 = cy + radius * start_angle.sin();
            let x2 = cx + radius * end_angle.cos();
            let y2 = cy + radius * end_angle.sin();
            let large_arc = usize::from(sweep > PI);
            write!(
                out,
                r#"<path d="M {cx} {cy} L {x1:.3} {y1:.3} A {radius} {radius} 0 {large_arc} 1 {x2:.3} {y2:.3} Z" fill="{color}" stroke="{separator}" stroke-width="2" stroke-linejoin="round"/>"#
            )
            .unwrap();
        }
        let percent = fraction * 100.0;
        if percent >= 5.0 {
            let (lx, ly) = if chart.slices.len() == 1 {
                (cx, cy)
            } else {
                let mid = start_angle + sweep / 2.0;
                (
                    cx + radius * 0.62 * mid.cos(),
                    cy + radius * 0.62 * mid.sin(),
                )
            };
            let text_color = readable_on(color, &p)?;
            out.push_str(&plain_text(
                &format_percentage(percent),
                lx,
                ly,
                12.5,
                600,
                &text_color,
                "middle",
            ));
        }
        out.push_str("</g>");
        start_angle = end_angle;
    }

    let legend_x = content_left + diameter + pie_gap;
    let mut legend_y = content_top + ((diameter - legend_height) / 2.0).max(0.0);
    for (index, (_, lines, _)) in legend_entries.iter().enumerate() {
        let color = &colors[index];
        let item_height = legend_heights[index];
        let first_line_center = legend_y + legend_line_height / 2.0;
        write!(
            out,
            r#"<rect x="{legend_x}" y="{}" width="12" height="12" rx="3" fill="{color}" stroke="{}" stroke-width="1"/>"#,
            first_line_center - 6.0,
            p.node_stroke
        )
        .unwrap();
        let text = lines.join("\n");
        out.push_str(&plain_text(
            &text,
            legend_x + 20.0,
            legend_y + item_height / 2.0,
            13.0,
            400,
            &p.text,
            "start",
        ));
        legend_y += item_height + legend_item_gap;
    }
    out.push_str("</svg>");
    Ok(out)
}
