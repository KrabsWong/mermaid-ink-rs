//! Native Gantt chart renderer.
use crate::{
    RenderOptions,
    metrics::{measure_text_width, wrap_text},
    render::{escape, plain_text},
    theme::{self, readable_on},
    xychart::{mix, series_color},
};
use std::{
    collections::HashMap,
    fmt::Write,
    time::{SystemTime, UNIX_EPOCH},
};

const MAX_TASKS: usize = 200;
const MAX_SECTIONS: usize = 64;
const TITLE_MAX_WIDTH: f64 = 520.0;
const COLUMN_MIN_WIDTH: f64 = 140.0;
const COLUMN_MAX_WIDTH: f64 = 300.0;
const PLOT_WIDTH: f64 = 640.0;
const BAR_LABEL_MAX_WIDTH: f64 = 420.0;
const HEADER_HEIGHT: f64 = 30.0;
const BAR_HEIGHT: f64 = 16.0;
const MILESTONE_RADIUS: f64 = 8.0;
const LEFT_LABEL_SIZE: f64 = 12.0;
const LEFT_LABEL_WEIGHT: u16 = 500;
const SECTION_LABEL_SIZE: f64 = 12.0;
const SECTION_LABEL_WEIGHT: u16 = 600;
const BAR_LABEL_SIZE: f64 = 11.5;
const BAR_LABEL_WEIGHT: u16 = 500;
const TICK_LABEL_SIZE: f64 = 10.5;
const TICK_LABEL_WEIGHT: u16 = 500;
const ROW_LINE_HEIGHT: f64 = LEFT_LABEL_SIZE * 1.3;
const BAR_LINE_HEIGHT: f64 = BAR_LABEL_SIZE * 1.3;

const MONTH_NAMES: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DateFormat {
    YearMonthDay,
    YearSlashMonthDay,
    DayMonthYear,
    MonthDayYear,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AxisFormat {
    YearMonthDay,
    MonthDayDash,
    MonthDaySlash,
    MonthAbbrDay,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DurationUnit {
    Day,
    Week,
    Hour,
    Month,
}

#[derive(Clone, Copy, Debug)]
struct Duration {
    value: f64,
    unit: DurationUnit,
}

#[derive(Clone, Copy, Debug, Default)]
struct TaskFlags {
    done: bool,
    active: bool,
    crit: bool,
    milestone: bool,
}

#[derive(Clone, Debug)]
struct Task {
    label: String,
    id: Option<String>,
    flags: TaskFlags,
    start: f64,
    end: f64,
}

#[derive(Clone, Debug)]
struct Section {
    name: String,
    tasks: Vec<Task>,
}

#[derive(Clone, Debug)]
struct GanttChart {
    title: Option<String>,
    sections: Vec<Section>,
    axis_format: AxisFormat,
    excludes_weekends: bool,
    today_marker: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Placement {
    Inside,
    Outside,
    Milestone,
}

#[derive(Clone, Debug)]
struct TaskLayout {
    left_lines: Vec<String>,
    bar_lines: Vec<String>,
    row_top: f64,
    row_height: f64,
    placement: Placement,
    bar_x: f64,
    bar_width: f64,
    label_x: f64,
}

#[derive(Clone, Debug)]
struct SectionLayout {
    name_lines: Vec<String>,
    header_height: f64,
    top: f64,
    height: f64,
    tasks: Vec<TaskLayout>,
}

#[derive(Clone, Debug)]
struct Tick {
    day: i64,
    label: String,
}

#[derive(Clone, Copy, Debug)]
enum StartSpec {
    Date(f64),
    After(f64),
}

#[derive(Clone, Copy, Debug)]
enum EndSpec {
    Date(i64),
    Duration(Duration),
}

fn strip_quotes(value: &str) -> String {
    let value = value.trim();
    if value.len() >= 2
        && ((value.starts_with('"') && value.ends_with('"'))
            || (value.starts_with('\'') && value.ends_with('\'')))
    {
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

fn round3(value: f64) -> f64 {
    if !value.is_finite() {
        return 0.0;
    }
    let rounded = (value * 1000.0).round() / 1000.0;
    if rounded == 0.0 { 0.0 } else { rounded }
}

fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = i64::from(month);
    let d = i64::from(day);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    (year, m as u32, d as u32)
}

fn is_weekend(day: i64) -> bool {
    (day + 3).rem_euclid(7) >= 5
}

fn shift_to_weekday(mut day: i64) -> i64 {
    while is_weekend(day) {
        day += 1;
    }
    day
}

fn add_working_days(start_day: i64, working_days: i64) -> i64 {
    if working_days <= 0 {
        return shift_to_weekday(start_day);
    }
    let start = shift_to_weekday(start_day);
    let weeks = working_days / 5;
    let mut day = start + weeks * 7;
    let mut remaining = working_days % 5;
    while remaining > 0 {
        day += 1;
        if !is_weekend(day) {
            remaining -= 1;
        }
    }
    day
}

fn add_months(start_day: i64, months: i64) -> i64 {
    let (year, month, day) = civil_from_days(start_day);
    let total = year * 12 + i64::from(month - 1) + months;
    let new_year = total.div_euclid(12);
    let new_month = (total.rem_euclid(12) + 1) as u32;
    let new_day = day.min(days_in_month(new_year, new_month));
    days_from_civil(new_year, new_month, new_day)
}

fn parse_digits(text: &str) -> Option<u32> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

fn parse_date_format(value: &str) -> Option<DateFormat> {
    match value.to_ascii_lowercase().as_str() {
        "yyyy-mm-dd" => Some(DateFormat::YearMonthDay),
        "yyyy/mm/dd" => Some(DateFormat::YearSlashMonthDay),
        "dd-mm-yyyy" => Some(DateFormat::DayMonthYear),
        "mm-dd-yyyy" => Some(DateFormat::MonthDayYear),
        _ => None,
    }
}

fn parse_axis_format(value: &str) -> Option<AxisFormat> {
    match value {
        "%Y-%m-%d" => Some(AxisFormat::YearMonthDay),
        "%m-%d" => Some(AxisFormat::MonthDayDash),
        "%m/%d" => Some(AxisFormat::MonthDaySlash),
        "%b %d" => Some(AxisFormat::MonthAbbrDay),
        _ => None,
    }
}

fn parse_date_token(token: &str, format: DateFormat) -> Option<i64> {
    if token.len() != 10 || !token.is_ascii() {
        return None;
    }
    let bytes = token.as_bytes();
    let (year, month, day) = match format {
        DateFormat::YearMonthDay | DateFormat::YearSlashMonthDay => {
            let sep = if format == DateFormat::YearMonthDay {
                b'-'
            } else {
                b'/'
            };
            if bytes[4] != sep || bytes[7] != sep {
                return None;
            }
            (
                parse_digits(&token[0..4])?,
                parse_digits(&token[5..7])?,
                parse_digits(&token[8..10])?,
            )
        }
        DateFormat::DayMonthYear => {
            if bytes[2] != b'-' || bytes[5] != b'-' {
                return None;
            }
            (
                parse_digits(&token[6..10])?,
                parse_digits(&token[3..5])?,
                parse_digits(&token[0..2])?,
            )
        }
        DateFormat::MonthDayYear => {
            if bytes[2] != b'-' || bytes[5] != b'-' {
                return None;
            }
            (
                parse_digits(&token[6..10])?,
                parse_digits(&token[0..2])?,
                parse_digits(&token[3..5])?,
            )
        }
    };
    let year = i64::from(year);
    if !(1..=9999).contains(&year)
        || !(1..=12).contains(&month)
        || day == 0
        || day > days_in_month(year, month)
    {
        return None;
    }
    Some(days_from_civil(year, month, day))
}

fn looks_like_date(token: &str) -> bool {
    (token.contains('-') || token.contains('/'))
        && token
            .bytes()
            .all(|b| b.is_ascii_digit() || b == b'-' || b == b'/')
}

fn parse_duration_token(token: &str) -> Result<Option<Duration>, String> {
    let Some(unit_char) = token.chars().last() else {
        return Ok(None);
    };
    let unit = match unit_char {
        'd' => DurationUnit::Day,
        'w' => DurationUnit::Week,
        'h' => DurationUnit::Hour,
        'M' => DurationUnit::Month,
        _ => return Ok(None),
    };
    if token.len() < 2 {
        return Ok(None);
    }
    let prefix = &token[..token.len() - 1];
    let first = prefix.chars().next().unwrap_or('\0');
    let lower = prefix.to_ascii_lowercase();
    let looks_numeric = first.is_ascii_digit()
        || first == '-'
        || first == '+'
        || first == '.'
        || lower.starts_with("nan")
        || lower.starts_with("inf");
    if !looks_numeric {
        return Ok(None);
    }
    let numeric = prefix
        .chars()
        .all(|c| c.is_ascii_digit() || c == '.' || c == '-' || c == '+')
        || lower == "nan"
        || lower == "inf"
        || lower == "+inf"
        || lower == "-inf";
    if !numeric {
        return Err(format!("Invalid duration '{token}'"));
    }
    let value: f64 = prefix
        .parse()
        .map_err(|_| format!("Invalid duration '{token}'"))?;
    if !value.is_finite() {
        return Err(format!("Duration must be finite: '{token}'"));
    }
    if value < 0.0 {
        return Err(format!("Duration cannot be negative: '{token}'"));
    }
    if unit == DurationUnit::Month && (value - value.round()).abs() > 1e-9 {
        return Err(format!("Month duration must be a whole number: '{token}'"));
    }
    let normalized = match unit {
        DurationUnit::Week => Duration {
            value: value * 7.0,
            unit: DurationUnit::Day,
        },
        DurationUnit::Hour => Duration {
            value: value / 24.0,
            unit: DurationUnit::Day,
        },
        DurationUnit::Day | DurationUnit::Month => Duration { value, unit },
    };
    if !normalized.value.is_finite() || normalized.value > 3_700_000.0 {
        return Err(format!("Duration is too large: '{token}'"));
    }
    Ok(Some(normalized))
}

impl Duration {
    fn days(&self) -> f64 {
        self.value
    }
}

#[allow(clippy::too_many_arguments)]
fn parse_task(
    label: &str,
    metadata: &str,
    line_no: usize,
    format: DateFormat,
    excludes_weekends: bool,
    previous_end: Option<f64>,
    known_ends: &HashMap<String, f64>,
) -> Result<Task, String> {
    let tokens: Vec<&str> = metadata
        .split(',')
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .collect();
    if tokens.is_empty() {
        return Err(format!("Line {line_no}: task metadata cannot be empty"));
    }
    let mut flags = TaskFlags::default();
    let mut rest = Vec::new();
    for token in tokens {
        match token.to_ascii_lowercase().as_str() {
            "done" => flags.done = true,
            "active" => flags.active = true,
            "crit" => flags.crit = true,
            "milestone" => flags.milestone = true,
            _ => rest.push(token),
        }
    }
    if rest.is_empty() {
        return Err(format!(
            "Line {line_no}: task requires a start and end or duration"
        ));
    }

    let mut id: Option<String> = None;
    let mut start_spec: Option<StartSpec> = None;
    let mut end_spec: Option<EndSpec> = None;
    for token in rest {
        if let Some(after_rest) = keyword_rest(token, "after") {
            if start_spec.is_some() || end_spec.is_some() {
                return Err(format!(
                    "Line {line_no}: unexpected 'after' in task metadata"
                ));
            }
            let ids: Vec<&str> = after_rest.split_whitespace().collect();
            if ids.is_empty() {
                return Err(format!(
                    "Line {line_no}: 'after' requires at least one task id"
                ));
            }
            let mut latest = f64::NEG_INFINITY;
            for ref_id in &ids {
                let Some(&end) = known_ends.get(*ref_id) else {
                    return Err(format!(
                        "Line {line_no}: unknown task id '{ref_id}' in 'after'"
                    ));
                };
                latest = latest.max(end);
            }
            start_spec = Some(StartSpec::After(latest));
            continue;
        }
        if let Some(day) = parse_date_token(token, format) {
            if start_spec.is_none() && end_spec.is_none() {
                start_spec = Some(StartSpec::Date(day as f64));
            } else if end_spec.is_none() {
                end_spec = Some(EndSpec::Date(day));
            } else {
                return Err(format!(
                    "Line {line_no}: unexpected date '{token}' in task metadata"
                ));
            }
            continue;
        }
        if looks_like_date(token) {
            return Err(format!("Line {line_no}: invalid date '{token}'"));
        }
        if let Some(duration) =
            parse_duration_token(token).map_err(|err| format!("Line {line_no}: {err}"))?
        {
            if end_spec.is_some() {
                return Err(format!("Line {line_no}: task has multiple end values"));
            }
            end_spec = Some(EndSpec::Duration(duration));
            continue;
        }
        if start_spec.is_none() && end_spec.is_none() && id.is_none() {
            let id_value = strip_quotes(token);
            if id_value.is_empty() {
                return Err(format!("Line {line_no}: task id cannot be empty"));
            }
            id = Some(id_value);
            continue;
        }
        return Err(format!(
            "Line {line_no}: unexpected task metadata token '{token}'"
        ));
    }

    resolve_task(
        label,
        line_no,
        excludes_weekends,
        previous_end,
        flags,
        id,
        start_spec,
        end_spec,
    )
}

#[allow(clippy::too_many_arguments)]
fn resolve_task(
    label: &str,
    line_no: usize,
    excludes_weekends: bool,
    previous_end: Option<f64>,
    flags: TaskFlags,
    id: Option<String>,
    start_spec: Option<StartSpec>,
    end_spec: Option<EndSpec>,
) -> Result<Task, String> {
    let end_spec = match end_spec {
        Some(end_spec) => end_spec,
        None => {
            return Err(format!(
                "Line {line_no}: task '{label}' requires an end date or duration"
            ));
        }
    };
    let min_day = days_from_civil(1, 1, 1) as f64;
    let max_day = days_from_civil(9999, 12, 31) as f64;
    let raw_start = match start_spec {
        Some(StartSpec::Date(day)) => day,
        Some(StartSpec::After(day)) => day,
        None => previous_end
            .ok_or_else(|| format!("Line {line_no}: task '{label}' requires a start date"))?,
    };
    if !raw_start.is_finite() {
        return Err(format!(
            "Line {line_no}: task '{label}' has an invalid start"
        ));
    }
    let start = if excludes_weekends {
        shift_to_weekday(raw_start.floor() as i64) as f64
    } else {
        raw_start
    };
    let end = match end_spec {
        EndSpec::Date(day) => day as f64,
        EndSpec::Duration(duration) => {
            let start_day = start.floor() as i64;
            match duration.unit {
                DurationUnit::Month => {
                    let months = duration.value.round() as i64;
                    add_months(start_day, months) as f64
                }
                _ => {
                    let calendar_days = duration.days();
                    if !calendar_days.is_finite() || calendar_days > 3_700_000.0 {
                        return Err(format!(
                            "Line {line_no}: duration for task '{label}' is too large"
                        ));
                    }
                    if excludes_weekends {
                        let whole = calendar_days.floor() as i64;
                        let fraction = calendar_days - whole as f64;
                        add_working_days(start_day, whole) as f64 + fraction
                    } else {
                        start + calendar_days
                    }
                }
            }
        }
    };
    let zero_duration = matches!(end_spec, EndSpec::Duration(d) if d.value == 0.0);
    if !end.is_finite() || end < min_day || end > max_day || start < min_day || start > max_day {
        return Err(format!(
            "Line {line_no}: task '{label}' date is out of range"
        ));
    }
    if end < start {
        return Err(format!(
            "Line {line_no}: task '{label}' end must not be before its start"
        ));
    }
    if end == start && !flags.milestone && !zero_duration {
        return Err(format!(
            "Line {line_no}: task '{label}' end must be after its start"
        ));
    }
    let end = if flags.milestone { start } else { end };
    Ok(Task {
        label: label.to_string(),
        id,
        flags,
        start,
        end,
    })
}

fn parse(source: &str) -> Result<GanttChart, String> {
    if source.len() > 65_536 {
        return Err("Gantt chart exceeds the 64 KiB input limit".into());
    }
    let mut lines = source
        .lines()
        .enumerate()
        .map(|(i, line)| (i + 1, line.trim()))
        .filter(|(_, line)| !line.is_empty() && !line.starts_with("%%"));
    let (header_no, header) = lines.next().ok_or("Empty Gantt chart")?;
    match keyword_rest(header, "gantt") {
        Some("") => {}
        Some(_) => {
            return Err(format!(
                "Line {header_no}: unexpected text after 'gantt' header"
            ));
        }
        None => return Err(format!("Line {header_no}: expected 'gantt' header")),
    }
    let mut chart = GanttChart {
        title: None,
        sections: Vec::new(),
        axis_format: AxisFormat::YearMonthDay,
        excludes_weekends: false,
        today_marker: true,
    };
    let mut date_format = DateFormat::YearMonthDay;
    let mut current_section: Option<usize> = None;
    let mut previous_end: Option<f64> = None;
    let mut known_ends: HashMap<String, f64> = HashMap::new();
    let mut total_tasks = 0usize;
    for (line_no, line) in lines {
        if let Some(rest) = keyword_rest(line, "dateformat") {
            if rest.is_empty() {
                return Err(format!("Line {line_no}: dateFormat requires a format"));
            }
            let value = strip_quotes(rest);
            let Some(format) = parse_date_format(&value) else {
                return Err(format!("Line {line_no}: unsupported dateFormat '{value}'"));
            };
            date_format = format;
            continue;
        }
        if let Some(rest) = keyword_rest(line, "axisformat") {
            if rest.is_empty() {
                return Err(format!("Line {line_no}: axisFormat requires a format"));
            }
            let value = strip_quotes(rest);
            let Some(format) = parse_axis_format(&value) else {
                return Err(format!("Line {line_no}: unsupported axisFormat '{value}'"));
            };
            chart.axis_format = format;
            continue;
        }
        if let Some(rest) = keyword_rest(line, "excludes") {
            if rest.eq_ignore_ascii_case("weekends") {
                chart.excludes_weekends = true;
                continue;
            }
            return Err(format!("Line {line_no}: unsupported excludes '{rest}'"));
        }
        if let Some(rest) = keyword_rest(line, "todaymarker") {
            if rest.eq_ignore_ascii_case("off") {
                chart.today_marker = false;
                continue;
            }
            if rest.eq_ignore_ascii_case("on") {
                chart.today_marker = true;
                continue;
            }
            return Err(format!("Line {line_no}: todayMarker expects 'on' or 'off'"));
        }
        if let Some(rest) = keyword_rest(line, "title") {
            if rest.is_empty() {
                return Err(format!("Line {line_no}: title requires text"));
            }
            let title = strip_quotes(rest);
            if title.is_empty() {
                return Err(format!("Line {line_no}: title requires text"));
            }
            chart.title = Some(title);
            continue;
        }
        if let Some(rest) = keyword_rest(line, "section") {
            if rest.is_empty() {
                return Err(format!("Line {line_no}: section requires a name"));
            }
            let name = strip_quotes(rest);
            if name.is_empty() {
                return Err(format!("Line {line_no}: section requires a name"));
            }
            if chart.sections.len() >= MAX_SECTIONS {
                return Err(format!(
                    "Gantt chart supports at most {MAX_SECTIONS} sections"
                ));
            }
            chart.sections.push(Section {
                name,
                tasks: Vec::new(),
            });
            current_section = Some(chart.sections.len() - 1);
            continue;
        }

        if total_tasks >= MAX_TASKS {
            return Err(format!("Gantt chart supports at most {MAX_TASKS} tasks"));
        }
        let Some((label_part, metadata_part)) = line.split_once(':') else {
            return Err(format!(
                "Line {line_no}: expected 'Task : metadata' or a Gantt directive"
            ));
        };
        let label = strip_quotes(label_part.trim());
        if label.is_empty() {
            return Err(format!("Line {line_no}: task label cannot be empty"));
        }
        let metadata = metadata_part.trim();
        if metadata.is_empty() {
            return Err(format!("Line {line_no}: task metadata cannot be empty"));
        }
        if metadata.split(',').all(|token| token.trim().is_empty()) {
            return Err(format!("Line {line_no}: task metadata cannot be empty"));
        }
        let task = parse_task(
            &label,
            metadata,
            line_no,
            date_format,
            chart.excludes_weekends,
            previous_end,
            &known_ends,
        )?;
        if let Some(id) = &task.id
            && known_ends.contains_key(id)
        {
            return Err(format!("Line {line_no}: duplicate task id '{id}'"));
        }
        if let Some(id) = &task.id {
            known_ends.insert(id.clone(), task.end);
        }
        previous_end = Some(task.end);
        let section_index = match current_section {
            Some(index) => index,
            None => {
                if chart.sections.len() >= MAX_SECTIONS {
                    return Err(format!(
                        "Gantt chart supports at most {MAX_SECTIONS} sections"
                    ));
                }
                chart.sections.push(Section {
                    name: String::new(),
                    tasks: Vec::new(),
                });
                current_section = Some(chart.sections.len() - 1);
                chart.sections.len() - 1
            }
        };
        chart.sections[section_index].tasks.push(task);
        total_tasks += 1;
    }
    chart.sections.retain(|section| !section.tasks.is_empty());
    if chart.sections.is_empty() {
        return Err("Gantt chart requires at least one task".into());
    }
    Ok(chart)
}

fn format_axis_day(day: i64, format: AxisFormat) -> String {
    let (year, month, day_of_month) = civil_from_days(day);
    match format {
        AxisFormat::YearMonthDay => {
            format!("{year:04}-{month:02}-{day_of_month:02}")
        }
        AxisFormat::MonthDayDash => format!("{month:02}-{day_of_month:02}"),
        AxisFormat::MonthDaySlash => format!("{month:02}/{day_of_month:02}"),
        AxisFormat::MonthAbbrDay => {
            let month_name = MONTH_NAMES
                .get((month.saturating_sub(1)) as usize)
                .copied()
                .unwrap_or("");
            format!("{month_name} {day_of_month:02}")
        }
    }
}

fn tick_step(span: i64, format: AxisFormat) -> i64 {
    const STEPS: [i64; 16] = [
        1, 2, 3, 5, 7, 14, 21, 30, 60, 90, 180, 365, 730, 1825, 3650, 7300,
    ];
    if span <= 0 {
        return 1;
    }
    let sample = match format {
        AxisFormat::YearMonthDay => "2026-12-31",
        AxisFormat::MonthDayDash => "12-31",
        AxisFormat::MonthDaySlash => "12/31",
        AxisFormat::MonthAbbrDay => "Dec 31",
    };
    let label_width = measure_text_width(sample, TICK_LABEL_SIZE, TICK_LABEL_WEIGHT);
    let max_intervals = ((PLOT_WIDTH / (label_width + 16.0)).floor() as i64).clamp(1, 13);
    for step in STEPS {
        if (span as f64) / (step as f64) <= max_intervals as f64 {
            return step;
        }
    }
    ((span as f64) / max_intervals as f64).ceil().max(1.0) as i64
}

fn compute_ticks(lo: i64, hi: i64, format: AxisFormat) -> Vec<Tick> {
    let step = tick_step(hi - lo, format);
    let mut ticks = Vec::new();
    let mut day = lo;
    while day <= hi {
        ticks.push(Tick {
            day,
            label: format_axis_day(day, format),
        });
        let Some(next) = day.checked_add(step) else {
            break;
        };
        day = next;
    }
    ticks
}

fn today_epoch_day() -> Option<i64> {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(duration) => Some((duration.as_secs() / 86_400) as i64),
        Err(error) => {
            let duration = error.duration();
            let seconds = duration.as_secs() as i64;
            let total = if duration.subsec_nanos() > 0 {
                -(seconds + 1)
            } else {
                -seconds
            };
            Some(total.div_euclid(86_400))
        }
    }
}

fn status_name(flags: TaskFlags) -> &'static str {
    if flags.milestone {
        "milestone"
    } else if flags.crit {
        "crit"
    } else if flags.active {
        "active"
    } else if flags.done {
        "done"
    } else {
        "normal"
    }
}

/// Render a Gantt chart to a self-contained static SVG.
pub fn render(source: &str, options: &RenderOptions) -> Result<String, String> {
    if !options.padding.is_finite() || options.padding < 0.0 {
        return Err("Gantt padding must be finite and nonnegative.".into());
    }
    let chart = parse(source)?;
    let p = theme::resolve(&options.colors)?;
    let accent_input = options.colors.accent.as_deref().unwrap_or("#3b82f6");
    let accent_color = series_color(0, accent_input, &p.bg)?;
    let normal_fill = mix(&p.bg, &accent_color, 0.80)?;
    let normal_stroke = mix(&p.bg, &accent_color, 0.95)?;
    let active_fill = mix(&p.bg, "#f59e0b", 0.85)?;
    let active_stroke = mix(&p.bg, "#b45309", 0.90)?;
    let done_fill = mix(&p.bg, "#22c55e", 0.62)?;
    let done_stroke = mix(&p.bg, "#15803d", 0.85)?;
    let crit_fill = mix(&p.bg, "#ef4444", 0.82)?;
    let crit_stroke = mix(&p.bg, "#b91c1c", 0.90)?;
    let milestone_accent = mix(&p.bg, &accent_color, 0.90)?;
    let milestone_done = mix(&p.bg, "#22c55e", 0.85)?;
    let milestone_crit = mix(&p.bg, "#ef4444", 0.90)?;
    let band_fill = mix(&p.bg, &p.text, 0.03)?;
    let weekend_fill = mix(&p.bg, &p.text, 0.045)?;
    let grid_color = mix(&p.bg, &p.text, 0.09)?;
    let row_line_color = mix(&p.bg, &p.text, 0.06)?;
    let today_color = mix(&p.bg, "#ef4444", 0.85)?;
    let padding = options.padding;

    let title_text = chart
        .title
        .as_ref()
        .map(|title| wrap_text(title, TITLE_MAX_WIDTH, 18.0, 600).join("\n"));
    let title_line_height = 18.0 * 1.3;
    let title_height = title_text
        .as_ref()
        .map(|text| text.split('\n').count() as f64 * title_line_height)
        .unwrap_or(0.0);
    let content_top = padding
        + if chart.title.is_some() {
            title_height + 16.0
        } else {
            0.0
        };
    let rows_top = content_top + HEADER_HEIGHT;

    let mut natural_column = COLUMN_MIN_WIDTH;
    for section in &chart.sections {
        if !section.name.is_empty() {
            natural_column = natural_column.max(
                measure_text_width(&section.name, SECTION_LABEL_SIZE, SECTION_LABEL_WEIGHT) + 24.0,
            );
        }
        for task in &section.tasks {
            natural_column = natural_column
                .max(measure_text_width(&task.label, LEFT_LABEL_SIZE, LEFT_LABEL_WEIGHT) + 30.0);
        }
    }
    let column_width = natural_column.min(COLUMN_MAX_WIDTH);
    let plot_left = padding + column_width;
    let canvas_plot_right = plot_left + PLOT_WIDTH;

    let mut min_start = f64::INFINITY;
    let mut max_end = f64::NEG_INFINITY;
    for section in &chart.sections {
        for task in &section.tasks {
            min_start = min_start.min(task.start);
            max_end = max_end.max(task.end);
        }
    }
    if !min_start.is_finite() || !max_end.is_finite() {
        return Err("Gantt chart has no finite task dates".into());
    }
    let lo = min_start.floor() as i64 - 1;
    let mut hi = max_end.ceil() as i64 + 1;
    if hi - lo < 2 {
        hi = lo + 2;
    }
    let span = (hi - lo) as f64;
    let day_w = PLOT_WIDTH / span;
    if !day_w.is_finite() || day_w <= 0.0 {
        return Err("Gantt chart date range is invalid".into());
    }
    let ticks = compute_ticks(lo, hi, chart.axis_format);

    let mut section_layouts = Vec::with_capacity(chart.sections.len());
    let mut max_outside_right = 0.0_f64;
    let mut y = rows_top;
    for section in &chart.sections {
        let top = y;
        let name_lines = if section.name.is_empty() {
            Vec::new()
        } else {
            wrap_text(
                &section.name,
                (column_width - 22.0).max(20.0),
                SECTION_LABEL_SIZE,
                SECTION_LABEL_WEIGHT,
            )
        };
        let header_height = if section.name.is_empty() {
            0.0
        } else {
            (name_lines.len() as f64 * ROW_LINE_HEIGHT + 8.0).max(26.0)
        };
        y += header_height;
        let mut task_layouts = Vec::with_capacity(section.tasks.len());
        for task in &section.tasks {
            let left_lines = wrap_text(
                &task.label,
                (column_width - 28.0).max(20.0),
                LEFT_LABEL_SIZE,
                LEFT_LABEL_WEIGHT,
            );
            let bar_lines = wrap_text(
                &task.label,
                BAR_LABEL_MAX_WIDTH,
                BAR_LABEL_SIZE,
                BAR_LABEL_WEIGHT,
            );
            let bar_line_width = bar_lines
                .iter()
                .map(|line| measure_text_width(line, BAR_LABEL_SIZE, BAR_LABEL_WEIGHT))
                .fold(0.0, f64::max);
            let bar_x = ((task.start - lo as f64) * day_w).max(0.0);
            let bar_end = ((task.end - lo as f64) * day_w).max(bar_x);
            let raw_width = (bar_end - bar_x).max(0.0);
            let (placement, bar_width, label_x) = if task.flags.milestone {
                let label_x = bar_x + MILESTONE_RADIUS + 6.0;
                max_outside_right = max_outside_right.max(label_x + bar_line_width);
                (Placement::Milestone, 0.0, label_x)
            } else {
                let bar_width = if raw_width < 2.0 { 2.0 } else { raw_width };
                if bar_lines.len() == 1 && bar_width >= bar_line_width + 12.0 {
                    (Placement::Inside, bar_width, bar_x + bar_width / 2.0)
                } else {
                    let label_x = bar_x + bar_width + 6.0;
                    max_outside_right = max_outside_right.max(label_x + bar_line_width);
                    (Placement::Outside, bar_width, label_x)
                }
            };
            let left_height = left_lines.len() as f64 * ROW_LINE_HEIGHT + 8.0;
            let bar_block_height = bar_lines.len() as f64 * BAR_LINE_HEIGHT + 8.0;
            let row_height = 26.0_f64.max(left_height).max(bar_block_height);
            task_layouts.push(TaskLayout {
                left_lines,
                bar_lines,
                row_top: y,
                row_height,
                placement,
                bar_x,
                bar_width,
                label_x,
            });
            y += row_height;
        }
        section_layouts.push(SectionLayout {
            name_lines,
            header_height,
            top,
            height: y - top,
            tasks: task_layouts,
        });
    }
    let rows_bottom = y;

    let mut max_tick_right = 0.0_f64;
    for tick in &ticks {
        let x_rel = (tick.day - lo) as f64 * day_w;
        let label_width = measure_text_width(&tick.label, TICK_LABEL_SIZE, TICK_LABEL_WEIGHT);
        max_tick_right = max_tick_right.max(x_rel + 4.0 + label_width);
    }
    let required_right = PLOT_WIDTH
        .max(max_outside_right + 4.0)
        .max(max_tick_right + 4.0);
    let right_extent = if required_right.is_finite() {
        required_right.ceil().max(PLOT_WIDTH)
    } else {
        PLOT_WIDTH
    };
    let total_right = plot_left + right_extent;
    let width = round3(total_right + padding);
    let height = round3(rows_bottom + padding);

    let mut out = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" class="gantt" width="{width}" height="{height}" viewBox="0 0 {width} {height}" font-family="{}, system-ui, sans-serif">"#,
        escape(&options.font)
    );
    if !options.transparent {
        write!(out, r#"<rect width="100%" height="100%" fill="{}"/>"#, p.bg).unwrap();
    }
    if let Some(title) = &title_text {
        out.push_str(&plain_text(
            title,
            round3(width / 2.0),
            round3(padding + title_height / 2.0),
            18.0,
            600,
            &p.text,
            "middle",
        ));
    }

    for (index, layout) in section_layouts.iter().enumerate() {
        if index % 2 == 1 && layout.height > 0.0 {
            write!(
                out,
                r#"<rect class="gantt-band" x="{}" y="{}" width="{}" height="{}" fill="{band_fill}"/>"#,
                round3(plot_left),
                round3(layout.top),
                round3(PLOT_WIDTH),
                round3(layout.height)
            )
            .unwrap();
        }
    }

    if chart.excludes_weekends && hi - lo <= 1000 {
        let mut day = lo;
        while day < hi {
            if is_weekend(day) {
                let x = plot_left + (day - lo) as f64 * day_w;
                write!(
                    out,
                    r#"<rect class="gantt-weekend" x="{}" y="{}" width="{}" height="{}" fill="{weekend_fill}"/>"#,
                    round3(x),
                    round3(rows_top),
                    round3(day_w),
                    round3(rows_bottom - rows_top)
                )
                .unwrap();
            }
            day += 1;
        }
    }

    for tick in &ticks {
        let x = plot_left + (tick.day - lo) as f64 * day_w;
        write!(
            out,
            r#"<line class="gantt-grid" x1="{}" y1="{}" x2="{}" y2="{}" stroke="{grid_color}" stroke-width="1"/>"#,
            round3(x),
            round3(rows_top),
            round3(x),
            round3(rows_bottom)
        )
        .unwrap();
    }
    for layout in &section_layouts {
        for task_layout in &layout.tasks {
            let line_y = task_layout.row_top + task_layout.row_height;
            write!(
                out,
                r#"<line class="gantt-grid" x1="{}" y1="{}" x2="{}" y2="{}" stroke="{row_line_color}" stroke-width="1"/>"#,
                round3(plot_left),
                round3(line_y),
                round3(canvas_plot_right),
                round3(line_y)
            )
            .unwrap();
        }
    }

    write!(
        out,
        r#"<line class="gantt-divider" x1="{}" y1="{}" x2="{}" y2="{}" stroke="{}" stroke-width="1"/>"#,
        round3(plot_left),
        round3(content_top),
        round3(plot_left),
        round3(rows_bottom),
        p.inner_stroke
    )
    .unwrap();
    write!(
        out,
        r#"<line class="gantt-header-line" x1="{}" y1="{}" x2="{}" y2="{}" stroke="{}" stroke-width="1"/>"#,
        round3(plot_left),
        round3(rows_top),
        round3(total_right),
        round3(rows_top),
        p.inner_stroke
    )
    .unwrap();

    for tick in &ticks {
        let x = plot_left + (tick.day - lo) as f64 * day_w;
        out.push_str(&plain_text(
            &tick.label,
            round3(x + 4.0),
            round3(content_top + HEADER_HEIGHT / 2.0),
            TICK_LABEL_SIZE,
            TICK_LABEL_WEIGHT,
            &p.secondary,
            "start",
        ));
    }

    let today = if chart.today_marker {
        today_epoch_day().filter(|today| *today >= lo && *today <= hi)
    } else {
        None
    };
    if let Some(today) = today {
        let x = plot_left + (today - lo) as f64 * day_w;
        write!(
            out,
            r#"<g class="gantt-today"><line class="gantt-today-line" x1="{}" y1="{}" x2="{}" y2="{}" stroke="{today_color}" stroke-width="1.5" stroke-dasharray="4 4"/></g>"#,
            round3(x),
            round3(rows_top),
            round3(x),
            round3(rows_bottom)
        )
        .unwrap();
    }

    for (section, layout) in chart.sections.iter().zip(section_layouts.iter()) {
        write!(
            out,
            r#"<g class="gantt-section" data-section="{}">"#,
            escape(&section.name)
        )
        .unwrap();
        if !layout.name_lines.is_empty() {
            out.push_str(&plain_text(
                &layout.name_lines.join("\n"),
                round3(padding + 10.0),
                round3(layout.top + layout.header_height / 2.0),
                SECTION_LABEL_SIZE,
                SECTION_LABEL_WEIGHT,
                &p.text,
                "start",
            ));
        }
        for (task, task_layout) in section.tasks.iter().zip(layout.tasks.iter()) {
            let status = status_name(task.flags);
            let row_center = task_layout.row_top + task_layout.row_height / 2.0;
            write!(
                out,
                r#"<g class="gantt-task" data-id="{}" data-label="{}" data-status="{status}">"#,
                escape(task.id.as_deref().unwrap_or("")),
                escape(&task.label)
            )
            .unwrap();
            out.push_str(&plain_text(
                &task_layout.left_lines.join("\n"),
                round3(padding + 20.0),
                round3(row_center),
                LEFT_LABEL_SIZE,
                LEFT_LABEL_WEIGHT,
                &p.text,
                "start",
            ));

            let (fill, stroke, stroke_width) = if task.flags.crit {
                (crit_fill.as_str(), crit_stroke.as_str(), "1.6")
            } else if task.flags.active {
                (active_fill.as_str(), active_stroke.as_str(), "2.2")
            } else if task.flags.done {
                (done_fill.as_str(), done_stroke.as_str(), "1.2")
            } else {
                (normal_fill.as_str(), normal_stroke.as_str(), "1.0")
            };

            if task.flags.milestone {
                let milestone_fill = if task.flags.crit {
                    milestone_crit.as_str()
                } else if task.flags.done {
                    milestone_done.as_str()
                } else {
                    milestone_accent.as_str()
                };
                let cx = round3(plot_left + task_layout.bar_x);
                let cy = round3(row_center);
                let radius = MILESTONE_RADIUS;
                let top_y = round3(cy - radius);
                let bottom_y = round3(cy + radius);
                let left_x = round3(cx - radius);
                let right_x = round3(cx + radius);
                write!(
                    out,
                    r#"<polygon class="gantt-milestone" data-status="{status}" points="{cx},{top_y} {right_x},{cy} {cx},{bottom_y} {left_x},{cy}" fill="{milestone_fill}" stroke="{}" stroke-width="1.2" stroke-linejoin="round"/>"#,
                    p.bg
                )
                .unwrap();
            } else {
                let bar_x = plot_left + task_layout.bar_x;
                let bar_y = row_center - BAR_HEIGHT / 2.0;
                write!(
                    out,
                    r#"<rect class="gantt-bar" data-status="{status}" x="{}" y="{}" width="{}" height="{BAR_HEIGHT}" rx="4" ry="4" fill="{fill}" stroke="{stroke}" stroke-width="{stroke_width}"/>"#,
                    round3(bar_x),
                    round3(bar_y),
                    round3(task_layout.bar_width)
                )
                .unwrap();
            }

            let label_y = round3(row_center);
            let label_x = plot_left + task_layout.label_x;
            let label = task_layout.bar_lines.join("\n");
            match task_layout.placement {
                Placement::Inside => {
                    let text_color = readable_on(fill, &p)?;
                    out.push_str(&plain_text(
                        &label,
                        round3(label_x),
                        label_y,
                        BAR_LABEL_SIZE,
                        BAR_LABEL_WEIGHT,
                        &text_color,
                        "middle",
                    ));
                }
                Placement::Outside | Placement::Milestone => {
                    out.push_str(&plain_text(
                        &label,
                        round3(label_x),
                        label_y,
                        BAR_LABEL_SIZE,
                        BAR_LABEL_WEIGHT,
                        &p.text,
                        "start",
                    ));
                }
            }
            out.push_str("</g>");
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
    fn civil_date_round_trip_handles_before_epoch_and_leap_days() {
        let cases = [
            (1, 1, 1),
            (1900, 2, 28),
            (1969, 12, 31),
            (1970, 1, 1),
            (2000, 2, 29),
            (2014, 1, 1),
            (9999, 12, 31),
        ];
        for (year, month, day) in cases {
            let epoch = days_from_civil(year, month, day);
            assert_eq!(civil_from_days(epoch), (year, month, day));
        }
        assert!(!is_weekend(days_from_civil(2014, 1, 1)));
        assert!(is_weekend(days_from_civil(2014, 1, 4)));
        assert!(is_weekend(days_from_civil(2014, 1, 5)));
    }

    #[test]
    fn working_days_skip_weekends() {
        let monday = days_from_civil(2014, 1, 6);
        assert_eq!(add_working_days(monday, 5), days_from_civil(2014, 1, 13));
        assert_eq!(add_working_days(monday, 1), days_from_civil(2014, 1, 7));
        assert_eq!(add_working_days(monday, 0), monday);
    }

    #[test]
    fn renders_basic_chart_with_escaped_text() {
        let source = "gantt\n    title \"Plan & <test>\"\n    dateFormat YYYY-MM-DD\n    axisFormat %m/%d\n    section Build\n    Design :done, a1, 2014-01-01, 5d\n    Ship :milestone, m1, 2014-01-10, 0d\n";
        let svg = render(source, &RenderOptions::default()).unwrap();
        assert!(svg.contains("class=\"gantt\""));
        assert!(svg.contains("Plan &amp; &lt;test&gt;"));
        assert!(svg.contains("class=\"gantt-bar\""));
        assert!(svg.contains("class=\"gantt-milestone\""));
        assert!(svg.contains("data-id=\"a1\""));
        assert!(!svg.contains("gantt-today"));
    }

    #[test]
    fn rejects_invalid_metadata_and_unknown_after() {
        assert!(
            render(
                "gantt\n    dateFormat YYYY-MM-DD\n    Task :2014-02-30, 5d\n",
                &RenderOptions::default()
            )
            .is_err()
        );
        assert!(
            render(
                "gantt\n    dateFormat YYYY-MM-DD\n    Task :after missing, 5d\n",
                &RenderOptions::default()
            )
            .is_err()
        );
        assert!(
            render(
                "gantt\n    axisFormat %H\n    Task :2014-01-01, 5d\n",
                &RenderOptions::default()
            )
            .is_err()
        );
    }

    #[test]
    fn chained_after_skips_weekends() {
        let svg = render(
            "gantt\n    excludes weekends\n    dateFormat YYYY-MM-DD\n    A :a1, 2014-01-03, 1d\n    B :after a1, 1d\n",
            &RenderOptions::default(),
        )
        .unwrap();
        assert!(svg.contains("class=\"gantt-weekend\""));
        assert!(svg.contains("data-id=\"a1\""));
        assert!(svg.contains("B"));
    }
}
