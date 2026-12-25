//! Native RFC-style packet header diagram renderer.
use crate::{
    RenderOptions,
    metrics::{measure_text_width, wrap_text},
    render::{escape, plain_text},
    theme,
    xychart::{mix, series_color},
};
use std::fmt::Write;

const MAX_BITS: usize = 2048;
const MAX_FIELDS: usize = 256;
const MAX_TITLE_WIDTH: f64 = 720.0;
const CELL_WIDTH: f64 = 24.0;
const ROW_HEIGHT: f64 = 42.0;
const ROW_GAP: f64 = 6.0;
const RULER_HEIGHT: f64 = 26.0;

#[derive(Clone, Debug)]
struct Field {
    start: usize,
    end: usize,
    label: String,
}

#[derive(Clone, Debug)]
struct Packet {
    title: Option<String>,
    fields: Vec<Field>,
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

fn parse_usize(text: &str, line_no: usize, what: &str) -> Result<usize, String> {
    text.trim()
        .parse()
        .map_err(|_| format!("Line {line_no}: invalid {what} bit index"))
}

fn parse_field(line: &str, line_no: usize, next_bit: usize) -> Result<Field, String> {
    let (spec, label_part) = line
        .split_once(':')
        .ok_or_else(|| format!("Line {line_no}: expected 'bits: \"Label\"'"))?;
    let spec = spec.trim();
    if spec.is_empty() {
        return Err(format!("Line {line_no}: missing bit range"));
    }
    let (start, end) = if let Some(count_text) = spec.strip_prefix('+') {
        let count = parse_usize(count_text, line_no, "relative field length")?;
        if count == 0 {
            return Err(format!(
                "Line {line_no}: relative field length must be at least 1 bit"
            ));
        }
        let end = next_bit
            .checked_add(count - 1)
            .ok_or_else(|| format!("Line {line_no}: bit range overflows"))?;
        (next_bit, end)
    } else if let Some((start_text, end_text)) = spec.split_once('-') {
        let start = parse_usize(start_text, line_no, "start")?;
        let end = parse_usize(end_text, line_no, "end")?;
        if end < start {
            return Err(format!(
                "Line {line_no}: field end bit must not be less than start bit"
            ));
        }
        (start, end)
    } else {
        let bit = parse_usize(spec, line_no, "single")?;
        (bit, bit)
    };
    if end >= MAX_BITS {
        return Err(format!(
            "Line {line_no}: packet field exceeds the {MAX_BITS}-bit limit"
        ));
    }
    let label_part = label_part.trim();
    if !label_part.starts_with('"') || !label_part.ends_with('"') || label_part.len() < 2 {
        return Err(format!(
            "Line {line_no}: field label must be enclosed in double quotes"
        ));
    }
    let label = label_part[1..label_part.len() - 1].trim();
    if label.is_empty() {
        return Err(format!("Line {line_no}: field label cannot be empty"));
    }
    Ok(Field {
        start,
        end,
        label: label.to_string(),
    })
}

fn parse(source: &str) -> Result<Packet, String> {
    if source.len() > 65_536 {
        return Err("Packet diagram exceeds the 64 KiB input limit".into());
    }
    let mut lines = source
        .lines()
        .enumerate()
        .map(|(i, line)| (i + 1, line.trim()))
        .filter(|(_, line)| !line.is_empty() && !line.starts_with("%%"));
    let (header_no, header) = lines.next().ok_or("Empty packet diagram")?;
    let lower_header = header.to_ascii_lowercase();
    if lower_header != "packet-beta" && lower_header != "packet" {
        return Err(format!(
            "Line {header_no}: expected 'packet-beta' or 'packet' header"
        ));
    }
    let mut packet = Packet {
        title: None,
        fields: Vec::new(),
    };
    let mut previous_end: Option<usize> = None;
    let mut next_bit = 0usize;
    for (line_no, line) in lines {
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("acctitle") || lower.starts_with("accdescr") {
            continue;
        }
        if let Some(rest) = keyword_rest(line, "title") {
            if rest.is_empty() {
                return Err(format!("Line {line_no}: title requires text"));
            }
            packet.title = Some(strip_quotes(rest));
            continue;
        }
        if !line.contains(':') {
            return Err(format!("Line {line_no}: expected packet field definition"));
        }
        if packet.fields.len() >= MAX_FIELDS {
            return Err(format!(
                "Packet diagram supports at most {MAX_FIELDS} fields"
            ));
        }
        let field = parse_field(line, line_no, next_bit)?;
        if let Some(previous_end) = previous_end
            && field.start <= previous_end
        {
            return Err(format!(
                "Line {line_no}: fields must be ascending and non-overlapping"
            ));
        }
        previous_end = Some(field.end);
        next_bit = field
            .end
            .checked_add(1)
            .ok_or_else(|| format!("Line {line_no}: bit range overflows"))?;
        packet.fields.push(field);
    }
    if packet.fields.is_empty() {
        return Err("Packet diagram requires at least one field".into());
    }
    Ok(packet)
}

fn fit_label(text: &str, max_width: f64, max_height: f64) -> (f64, Vec<String>) {
    const WEIGHT: u16 = 500;
    const SINGLE_SIZES: [f64; 10] = [11.0, 10.0, 9.0, 8.5, 8.0, 7.5, 7.0, 6.5, 6.0, 5.5];
    let max_width = max_width.max(6.0);
    let max_height = max_height.max(8.0);
    for size in SINGLE_SIZES {
        if measure_text_width(text, size, WEIGHT) <= max_width {
            return (size, vec![text.to_string()]);
        }
    }
    let mut size = 8.0_f64;
    while size >= 5.0 {
        let lines = wrap_text(text, max_width - 0.5, size, WEIGHT);
        let line_height = size * 1.3;
        let widest = lines
            .iter()
            .map(|line| measure_text_width(line, size, WEIGHT))
            .fold(0.0, f64::max);
        if widest <= max_width + 0.001
            && lines.len() <= 4
            && lines.len() as f64 * line_height <= max_height
        {
            return (size, lines);
        }
        size -= 0.5;
    }
    let width = measure_text_width(text, 11.0, WEIGHT).max(1.0);
    let size = (11.0 * max_width / width).clamp(3.0, 6.0);
    (size, vec![text.to_string()])
}

/// Render a packet header diagram to a self-contained static SVG.
pub fn render(source: &str, options: &RenderOptions) -> Result<String, String> {
    if source.len() > 65_536 {
        return Err("Packet diagram exceeds the 64 KiB input limit".into());
    }
    let packet = parse(source)?;
    let p = theme::resolve(&options.colors)?;
    let accent = options.colors.accent.as_deref().unwrap_or("#3b82f6");
    let color_count = packet.fields.len().clamp(1, 8);
    let colors: Vec<String> = (0..color_count)
        .map(|index| series_color(index, accent, &p.bg))
        .collect::<Result<_, _>>()?;
    let padding = options.padding;

    let title_text = packet
        .title
        .as_ref()
        .map(|title| wrap_text(title, MAX_TITLE_WIDTH, 18.0, 600).join("\n"));
    let title_line_height = 18.0 * 1.3;
    let title_height = packet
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

    let grid_width = 32.0 * CELL_WIDTH;
    let left_margin = 36.0;
    let base_content_width = left_margin + grid_width;
    let inner_width = base_content_width.max(title_width);
    let width = padding * 2.0 + inner_width;
    let grid_x = padding + (inner_width - base_content_width) / 2.0 + left_margin;
    let content_top = padding
        + if packet.title.is_some() {
            title_height + 16.0
        } else {
            0.0
        };
    let max_end = packet
        .fields
        .iter()
        .map(|field| field.end)
        .max()
        .unwrap_or(0);
    let rows = max_end / 32 + 1;
    let grid_height = rows as f64 * ROW_HEIGHT + (rows.saturating_sub(1)) as f64 * ROW_GAP;
    let rows_top = content_top + RULER_HEIGHT;
    let height = rows_top + grid_height + padding;

    let mut out = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" class="packet-diagram" width="{width}" height="{height}" viewBox="0 0 {width} {height}" font-family="{}, system-ui, sans-serif">"#,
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

    for bit in 0..32 {
        let x = grid_x + (bit as f64 + 0.5) * CELL_WIDTH;
        let color = if bit % 8 == 0 {
            &p.secondary
        } else {
            &p.text_muted
        };
        out.push_str(&plain_text(
            &bit.to_string(),
            x,
            content_top + 10.0,
            9.0,
            500,
            color,
            "middle",
        ));
    }
    write!(
        out,
        r#"<line x1="{grid_x}" y1="{}" x2="{}" y2="{}" stroke="{}" stroke-width="1"/>"#,
        content_top + RULER_HEIGHT - 4.0,
        grid_x + grid_width,
        content_top + RULER_HEIGHT - 4.0,
        p.inner_stroke
    )
    .unwrap();

    for row in 0..rows {
        let row_y = rows_top + row as f64 * (ROW_HEIGHT + ROW_GAP);
        out.push_str(&plain_text(
            &(row * 32).to_string(),
            grid_x - 8.0,
            row_y + ROW_HEIGHT / 2.0,
            9.5,
            500,
            &p.text_muted,
            "end",
        ));
    }

    for (field_index, field) in packet.fields.iter().enumerate() {
        let color = &colors[field_index % colors.len()];
        let fill = mix(&p.node_fill, color, 0.18)?;
        let start_row = field.start / 32;
        let end_row = field.end / 32;
        for row in start_row..=end_row {
            let row_start = row * 32;
            let segment_start = field.start.max(row_start);
            let segment_end = field.end.min(row_start + 31);
            let column_start = segment_start - row_start;
            let column_count = segment_end - segment_start + 1;
            let x = grid_x + column_start as f64 * CELL_WIDTH;
            let row_y = rows_top + row as f64 * (ROW_HEIGHT + ROW_GAP);
            let cell_width = column_count as f64 * CELL_WIDTH;
            write!(
                out,
                r#"<g class="packet-field" data-label="{}" data-start="{segment_start}" data-end="{segment_end}">"#,
                escape(&field.label)
            )
            .unwrap();
            write!(
                out,
                r#"<rect x="{x:.2}" y="{row_y:.2}" width="{cell_width:.2}" height="{ROW_HEIGHT}" rx="4" ry="4" fill="{fill}" stroke="{}" stroke-width="1.1"/>"#,
                p.node_stroke
            )
            .unwrap();
            let bit_label_y = row_y + 7.5;
            out.push_str(&plain_text(
                &segment_start.to_string(),
                x + 4.0,
                bit_label_y,
                7.5,
                500,
                &p.text_muted,
                "start",
            ));
            if segment_end != segment_start {
                out.push_str(&plain_text(
                    &segment_end.to_string(),
                    x + cell_width - 4.0,
                    bit_label_y,
                    7.5,
                    500,
                    &p.text_muted,
                    "end",
                ));
            }
            let main_width = (cell_width - 6.0).max(6.0);
            let main_height = ROW_HEIGHT - 15.0;
            let (font_size, lines) = fit_label(&field.label, main_width, main_height);
            out.push_str(&plain_text(
                &lines.join("\n"),
                x + cell_width / 2.0,
                row_y + 12.0 + main_height / 2.0,
                font_size,
                500,
                &p.text,
                "middle",
            ));
            out.push_str("</g>");
        }
    }
    out.push_str("</svg>");
    Ok(out)
}
