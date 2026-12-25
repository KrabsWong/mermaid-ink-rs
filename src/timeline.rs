//! Native horizontal timeline renderer.
use crate::{
    RenderOptions,
    metrics::{measure_text_width, wrap_text},
    render::{escape, plain_text},
    theme,
    xychart::{mix, series_color},
};
use std::fmt::Write;

const MAX_SECTIONS: usize = 64;
const MAX_PERIODS: usize = 200;
const MAX_EVENTS: usize = 800;
const MAX_EVENTS_PER_PERIOD: usize = 64;
const CARD_WIDTH: f64 = 176.0;
const COLUMN_GAP: f64 = 20.0;
const SECTION_GAP: f64 = 34.0;
const EVENT_GAP: f64 = 9.0;
const EVENTS_TOP_OFFSET: f64 = 22.0;

#[derive(Clone, Debug)]
struct Period {
    label: String,
    events: Vec<String>,
}

#[derive(Clone, Debug)]
struct Section {
    name: String,
    periods: Vec<Period>,
}

#[derive(Clone, Debug)]
struct Timeline {
    title: Option<String>,
    sections: Vec<Section>,
}

#[derive(Clone, Debug)]
struct CardLayout {
    lines: Vec<String>,
    height: f64,
}

#[derive(Clone, Debug)]
struct PeriodLayout {
    center: f64,
    pill_lines: Vec<String>,
    pill_width: f64,
    pill_height: f64,
    cards: Vec<CardLayout>,
}

#[derive(Clone, Debug)]
struct SectionLayout {
    name_lines: Vec<String>,
    x: f64,
    width: f64,
    periods: Vec<PeriodLayout>,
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

fn split_events(text: &str) -> Vec<String> {
    text.split(':')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect()
}

fn parse(source: &str) -> Result<Timeline, String> {
    if source.len() > 65_536 {
        return Err("Timeline exceeds the 64 KiB input limit".into());
    }
    let mut lines = source
        .lines()
        .enumerate()
        .map(|(i, line)| (i + 1, line.trim()))
        .filter(|(_, line)| !line.is_empty() && !line.starts_with("%%"));
    let (header_no, header) = lines.next().ok_or("Empty timeline")?;
    if !header.eq_ignore_ascii_case("timeline") {
        return Err(format!("Line {header_no}: expected 'timeline' header"));
    }
    let mut timeline = Timeline {
        title: None,
        sections: Vec::new(),
    };
    let mut current_section: Option<usize> = None;
    let mut current_period: Option<(usize, usize)> = None;
    let mut total_periods = 0usize;
    let mut total_events = 0usize;
    for (line_no, line) in lines {
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("acctitle") || lower.starts_with("accdescr") {
            continue;
        }
        if let Some(rest) = keyword_rest(line, "title") {
            if rest.is_empty() {
                return Err(format!("Line {line_no}: title requires text"));
            }
            timeline.title = Some(strip_quotes(rest));
            continue;
        }
        if let Some(rest) = keyword_rest(line, "section") {
            if rest.is_empty() {
                return Err(format!("Line {line_no}: section requires a name"));
            }
            if timeline.sections.len() >= MAX_SECTIONS {
                return Err(format!("Timeline supports at most {MAX_SECTIONS} sections"));
            }
            timeline.sections.push(Section {
                name: strip_quotes(rest),
                periods: Vec::new(),
            });
            current_section = Some(timeline.sections.len() - 1);
            current_period = None;
            continue;
        }
        if let Some(continuation) = line.strip_prefix(':') {
            let events = split_events(continuation);
            if events.is_empty() {
                return Err(format!(
                    "Line {line_no}: continuation requires at least one event"
                ));
            }
            let (section_index, period_index) = current_period
                .ok_or_else(|| format!("Line {line_no}: continuation has no preceding period"))?;
            let period = &mut timeline.sections[section_index].periods[period_index];
            if period.events.len() + events.len() > MAX_EVENTS_PER_PERIOD {
                return Err(format!(
                    "Line {line_no}: period supports at most {MAX_EVENTS_PER_PERIOD} events"
                ));
            }
            if total_events + events.len() > MAX_EVENTS {
                return Err(format!(
                    "Line {line_no}: timeline supports at most {MAX_EVENTS} events"
                ));
            }
            total_events += events.len();
            period.events.extend(events);
            continue;
        }
        let Some((label_part, events_part)) = line.split_once(':') else {
            return Err(format!(
                "Line {line_no}: expected 'Period : Event' or ': Event'"
            ));
        };
        let label = label_part.trim();
        let events = split_events(events_part);
        if label.is_empty() || events.is_empty() {
            return Err(format!(
                "Line {line_no}: expected 'Period : Event' with non-empty fields"
            ));
        }
        if total_periods >= MAX_PERIODS {
            return Err(format!("Timeline supports at most {MAX_PERIODS} periods"));
        }
        if events.len() > MAX_EVENTS_PER_PERIOD {
            return Err(format!(
                "Line {line_no}: period supports at most {MAX_EVENTS_PER_PERIOD} events"
            ));
        }
        if total_events + events.len() > MAX_EVENTS {
            return Err(format!(
                "Line {line_no}: timeline supports at most {MAX_EVENTS} events"
            ));
        }
        let section_index = match current_section {
            Some(index) => index,
            None => {
                timeline.sections.push(Section {
                    name: String::new(),
                    periods: Vec::new(),
                });
                current_section = Some(0);
                0
            }
        };
        let period_index = timeline.sections[section_index].periods.len();
        timeline.sections[section_index].periods.push(Period {
            label: label.to_string(),
            events,
        });
        current_period = Some((section_index, period_index));
        total_periods += 1;
        total_events += timeline.sections[section_index].periods[period_index]
            .events
            .len();
    }
    if total_periods == 0 {
        return Err("Timeline requires at least one period".into());
    }
    timeline
        .sections
        .retain(|section| !section.periods.is_empty());
    Ok(timeline)
}

/// Render a timeline to a self-contained static SVG.
pub fn render(source: &str, options: &RenderOptions) -> Result<String, String> {
    if source.len() > 65_536 {
        return Err("Timeline exceeds the 64 KiB input limit".into());
    }
    let timeline = parse(source)?;
    let p = theme::resolve(&options.colors)?;
    let accent = options.colors.accent.as_deref().unwrap_or("#3b82f6");
    let colors: Vec<String> = (0..timeline.sections.len())
        .map(|index| series_color(index, accent, &p.bg))
        .collect::<Result<_, _>>()?;
    let padding = options.padding;

    let section_width =
        |count: usize| count as f64 * CARD_WIDTH + count.saturating_sub(1) as f64 * COLUMN_GAP;
    let content_width = timeline
        .sections
        .iter()
        .map(|section| section_width(section.periods.len()))
        .sum::<f64>()
        + timeline.sections.len().saturating_sub(1) as f64 * SECTION_GAP;

    let title_max_width = content_width.max(360.0);
    let title_text = timeline
        .title
        .as_ref()
        .map(|title| wrap_text(title, title_max_width, 18.0, 600).join("\n"));
    let title_line_height = 18.0 * 1.3;
    let title_height = timeline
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
    let inner_width = content_width.max(title_width);
    let width = padding * 2.0 + inner_width;
    let content_left = padding + (inner_width - content_width) / 2.0;
    let content_top = padding
        + if timeline.title.is_some() {
            title_height + 16.0
        } else {
            0.0
        };

    let mut section_layouts = Vec::with_capacity(timeline.sections.len());
    let mut cursor_x = content_left;
    let mut max_band_lines = 0usize;
    let mut max_pill_height = 0.0_f64;
    for section in &timeline.sections {
        let width_for_section = section_width(section.periods.len());
        let name_lines = if section.name.is_empty() {
            Vec::new()
        } else {
            wrap_text(&section.name, width_for_section - 20.0, 12.5, 600)
        };
        max_band_lines = max_band_lines.max(name_lines.len());
        let mut periods = Vec::with_capacity(section.periods.len());
        for (index, period) in section.periods.iter().enumerate() {
            let center = cursor_x + index as f64 * (CARD_WIDTH + COLUMN_GAP) + CARD_WIDTH / 2.0;
            let pill_lines = wrap_text(&period.label, CARD_WIDTH - 24.0, 13.0, 600);
            let pill_text_width = pill_lines
                .iter()
                .map(|line| measure_text_width(line, 13.0, 600))
                .fold(0.0, f64::max);
            let pill_width = (pill_text_width + 24.0).clamp(52.0, CARD_WIDTH);
            let pill_height = (pill_lines.len() as f64 * 13.0 * 1.3 + 12.0).max(30.0);
            max_pill_height = max_pill_height.max(pill_height);
            let cards = period
                .events
                .iter()
                .map(|event| {
                    let lines = wrap_text(event, CARD_WIDTH - 24.0, 12.0, 400);
                    let height = (lines.len() as f64 * 12.0 * 1.3 + 16.0).max(32.0);
                    CardLayout { lines, height }
                })
                .collect();
            periods.push(PeriodLayout {
                center,
                pill_lines,
                pill_width,
                pill_height,
                cards,
            });
        }
        section_layouts.push(SectionLayout {
            name_lines,
            x: cursor_x,
            width: width_for_section,
            periods,
        });
        cursor_x += width_for_section + SECTION_GAP;
    }

    let band_height = if max_band_lines > 0 {
        (max_band_lines as f64 * 12.5 * 1.3 + 14.0).max(30.0)
    } else {
        0.0
    };
    let band_top = content_top;
    let pill_area_top = content_top
        + if band_height > 0.0 {
            band_height + 18.0
        } else {
            0.0
        };
    let spine_y = pill_area_top + max_pill_height + 16.0;
    let events_top = spine_y + EVENTS_TOP_OFFSET;

    let mut max_bottom = spine_y;
    for section in &section_layouts {
        for period in &section.periods {
            let mut y = events_top;
            for card in &period.cards {
                y += card.height + EVENT_GAP;
            }
            let bottom = if period.cards.is_empty() {
                spine_y + 14.0
            } else {
                y - EVENT_GAP
            };
            max_bottom = max_bottom.max(bottom);
        }
    }
    let height = max_bottom + padding;

    let mut out = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" class="timeline" width="{width}" height="{height}" viewBox="0 0 {width} {height}" font-family="{}, system-ui, sans-serif">"#,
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

    for (section_index, section) in section_layouts.iter().enumerate() {
        if section.name_lines.is_empty() {
            continue;
        }
        let color = &colors[section_index];
        let fill = mix(&p.bg, color, 0.16)?;
        let stroke = mix(&p.bg, color, 0.45)?;
        write!(
            out,
            r#"<g class="timeline-section" data-section="{}"><rect x="{}" y="{band_top}" width="{}" height="{band_height}" rx="8" ry="8" fill="{fill}" stroke="{stroke}" stroke-width="1"/>"#,
            escape(&timeline.sections[section_index].name),
            section.x,
            section.width
        )
        .unwrap();
        out.push_str(&plain_text(
            &section.name_lines.join("\n"),
            section.x + section.width / 2.0,
            band_top + band_height / 2.0,
            12.5,
            600,
            &p.text,
            "middle",
        ));
        out.push_str("</g>");
    }

    let first_center = section_layouts
        .first()
        .and_then(|section| section.periods.first())
        .map(|period| period.center)
        .unwrap_or(content_left);
    let last_center = section_layouts
        .last()
        .and_then(|section| section.periods.last())
        .map(|period| period.center)
        .unwrap_or(content_left + content_width);
    let (spine_x1, spine_x2) = if (last_center - first_center).abs() < 1.0 {
        (content_left, content_left + content_width)
    } else {
        (first_center, last_center)
    };
    write!(
        out,
        r#"<line class="timeline-spine" x1="{spine_x1}" y1="{spine_y}" x2="{spine_x2}" y2="{spine_y}" stroke="{}" stroke-width="2.5" stroke-linecap="round"/>"#,
        p.line
    )
    .unwrap();

    for (section_index, section) in section_layouts.iter().enumerate() {
        let color = &colors[section_index];
        for (period_index, period) in section.periods.iter().enumerate() {
            let pill_y = pill_area_top + (max_pill_height - period.pill_height) / 2.0;
            let mut card_y = events_top;
            let mut last_bottom = spine_y + 14.0;
            for card in &period.cards {
                last_bottom = card_y + card.height;
                card_y += card.height + EVENT_GAP;
            }
            write!(
                out,
                r#"<line x1="{}" y1="{spine_y}" x2="{}" y2="{last_bottom}" stroke="{color}" stroke-width="1.5" stroke-linecap="round"/>"#,
                period.center, period.center
            )
            .unwrap();
            let source_period = &timeline.sections[section_index].periods[period_index];
            write!(
                out,
                r#"<g class="timeline-period" data-period="{}">"#,
                escape(&source_period.label)
            )
            .unwrap();
            let pill_fill = mix(&p.bg, color, 0.20)?;
            let pill_stroke = mix(&p.bg, color, 0.65)?;
            let pill_text_color = theme::readable_on(&pill_fill, &p)?;
            write!(
                out,
                r#"<rect x="{}" y="{pill_y}" width="{}" height="{}" rx="{}" ry="{}" fill="{pill_fill}" stroke="{pill_stroke}" stroke-width="1.2"/>"#,
                period.center - period.pill_width / 2.0,
                period.pill_width,
                period.pill_height,
                (period.pill_height / 2.0).min(15.0),
                (period.pill_height / 2.0).min(15.0)
            )
            .unwrap();
            out.push_str(&plain_text(
                &period.pill_lines.join("\n"),
                period.center,
                pill_y + period.pill_height / 2.0,
                13.0,
                600,
                &pill_text_color,
                "middle",
            ));
            write!(
                out,
                r#"<circle cx="{}" cy="{spine_y}" r="6" fill="{color}" stroke="{}" stroke-width="2"/>"#,
                period.center, p.bg
            )
            .unwrap();
            out.push_str("</g>");

            let mut current_y = events_top;
            for card in &period.cards {
                let card_x = period.center - CARD_WIDTH / 2.0;
                let card_fill = mix(&p.node_fill, color, 0.10)?;
                write!(out, r#"<g class="timeline-event">"#).unwrap();
                write!(
                    out,
                    r#"<rect x="{card_x}" y="{current_y}" width="{CARD_WIDTH}" height="{}" rx="8" ry="8" fill="{card_fill}" stroke="{}" stroke-width="1"/>"#,
                    card.height, p.node_stroke
                )
                .unwrap();
                write!(
                    out,
                    r#"<rect x="{}" y="{}" width="3" height="{}" rx="1.5" ry="1.5" fill="{color}"/>"#,
                    card_x + 2.0,
                    current_y + 6.0,
                    (card.height - 12.0).max(4.0)
                )
                .unwrap();
                out.push_str(&plain_text(
                    &card.lines.join("\n"),
                    period.center,
                    current_y + card.height / 2.0,
                    12.0,
                    400,
                    &p.text,
                    "middle",
                ));
                out.push_str("</g>");
                current_y += card.height + EVENT_GAP;
            }
        }
    }
    out.push_str("</svg>");
    Ok(out)
}
