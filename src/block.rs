//! Native Mermaid `block-beta` / `block` diagram renderer.
use crate::{
    RenderOptions,
    metrics::{measure_text_width, wrap_text},
    render::{escape, plain_text, rounded_polyline_path},
    theme::{self, Palette},
    types::Point,
    xychart::{mix, series_color},
};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fmt::Write,
};

const MAX_INPUT_BYTES: usize = 65_536;
const MAX_LEAVES: usize = 200;
const MAX_GROUPS: usize = 64;
const MAX_EDGES: usize = 300;
const MAX_DEPTH: usize = 8;
const MAX_COLUMNS: usize = 24;

const LABEL_SIZE: f64 = 12.5;
const LABEL_WEIGHT: u16 = 500;
const LABEL_LINE_HEIGHT: f64 = LABEL_SIZE * 1.3;
const MAX_LABEL_WIDTH: f64 = 132.0;
const MIN_NODE_WIDTH: f64 = 72.0;
const NODE_PAD_X: f64 = 12.0;
const NODE_PAD_Y: f64 = 9.0;
const COL_GAP: f64 = 24.0;
const ROW_GAP: f64 = 26.0;
const GROUP_PAD_X: f64 = 18.0;
const GROUP_HEADER_GAP: f64 = 6.0;
const GROUP_PAD_BOTTOM: f64 = 18.0;
const GROUP_MIN_WIDTH: f64 = 120.0;
const DEFAULT_COLUMNS: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ArrowDirection {
    Right,
    Left,
    Up,
    Down,
}

impl ArrowDirection {
    fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "right" => Some(Self::Right),
            "left" => Some(Self::Left),
            "up" => Some(Self::Up),
            "down" => Some(Self::Down),
            _ => None,
        }
    }

    fn data_name(self) -> &'static str {
        match self {
            Self::Right => "arrow-right",
            Self::Left => "arrow-left",
            Self::Up => "arrow-up",
            Self::Down => "arrow-down",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    Plain,
    Rect,
    Rounded,
    Stadium,
    Cylinder,
    Circle,
    Diamond,
    Hexagon,
    Arrow(ArrowDirection),
    Space,
}

impl Shape {
    fn data_name(self) -> &'static str {
        match self {
            Self::Plain => "plain",
            Self::Rect => "rect",
            Self::Rounded => "rounded",
            Self::Stadium => "stadium",
            Self::Cylinder => "cylinder",
            Self::Circle => "circle",
            Self::Diamond => "diamond",
            Self::Hexagon => "hexagon",
            Self::Arrow(direction) => direction.data_name(),
            Self::Space => "space",
        }
    }
}

#[derive(Clone, Debug)]
struct Leaf {
    id: String,
    label: String,
    shape: Shape,
    accent: usize,
}

#[derive(Clone, Copy, Debug)]
enum ChildRef {
    Leaf(usize),
    Group(usize),
}

#[derive(Clone, Debug)]
struct Placement {
    child: ChildRef,
    span: usize,
}

#[derive(Clone, Debug)]
struct Container {
    id: Option<String>,
    label: String,
    columns: usize,
    placements: Vec<Placement>,
}

#[derive(Clone, Debug)]
struct Edge {
    from: String,
    to: String,
    label: Option<String>,
    arrow: bool,
    dashed: bool,
    thick: bool,
}

struct Diagram {
    containers: Vec<Container>,
    leaves: Vec<Leaf>,
    edges: Vec<Edge>,
    styles: HashMap<String, BTreeMap<String, String>>,
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && !id.starts_with('-')
        && id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-'))
}

fn parse_label_content(raw: &str, line_no: usize) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(format!("Line {line_no}: label cannot be empty"));
    }
    let mut chars = trimmed.chars();
    let first = chars.next().unwrap();
    if first != '"' && first != '\'' {
        return Ok(trimmed.to_string());
    }
    if trimmed.len() < 2 || !trimmed.ends_with(first) {
        return Err(format!("Line {line_no}: unterminated quoted label"));
    }
    let inner = &trimmed[first.len_utf8()..trimmed.len() - first.len_utf8()];
    let mut out = String::with_capacity(inner.len());
    let mut escaped = false;
    for ch in inner.chars() {
        if escaped {
            match ch {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                other => out.push(other),
            }
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else {
            out.push(ch);
        }
    }
    if escaped {
        out.push('\\');
    }
    if out.trim().is_empty() {
        return Err(format!("Line {line_no}: label cannot be empty"));
    }
    Ok(out)
}

fn find_closing_sequence(text: &str, closing: &str, line_no: usize) -> Result<usize, String> {
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for (index, ch) in text.char_indices() {
        if let Some(open) = quote {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == open {
                quote = None;
            }
            continue;
        }
        if ch == '"' || ch == '\'' {
            quote = Some(ch);
            continue;
        }
        if text[index..].starts_with(closing) {
            return Ok(index);
        }
    }
    Err(format!(
        "Line {line_no}: unterminated shape label (missing '{closing}')"
    ))
}

fn parse_span(rest: &str, line_no: usize) -> Result<usize, String> {
    let rest = rest.trim();
    if rest.is_empty() {
        return Ok(1);
    }
    let Some(span_text) = rest.strip_prefix(':') else {
        return Err(format!("Line {line_no}: unexpected trailing text '{rest}'"));
    };
    let span: usize = span_text
        .trim()
        .parse()
        .map_err(|_| format!("Line {line_no}: invalid span '{span_text}'"))?;
    if !(1..=64).contains(&span) {
        return Err(format!("Line {line_no}: span must be between 1 and 64"));
    }
    Ok(span)
}

fn edge_operator_at(text: &str) -> Option<(usize, &'static str, bool, bool, bool)> {
    // (length, arrow, dashed, thick)
    const OPS: [(&str, bool, bool, bool); 6] = [
        ("-.->", true, true, false),
        ("-->", true, false, false),
        ("---", false, false, false),
        ("==>", true, false, true),
        ("-.-", false, true, false),
        ("===", false, false, true),
    ];
    OPS.iter()
        .find(|(pattern, _, _, _)| text.starts_with(pattern))
        .map(|(pattern, arrow, dashed, thick)| (pattern.len(), *pattern, *arrow, *dashed, *thick))
}

fn find_edge_operator(line: &str) -> Option<(usize, &'static str, bool, bool, bool)> {
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let mut depth = 0_i32;
    for (index, ch) in line.char_indices() {
        if let Some(open) = quote {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == open {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            '[' | '(' | '{' => depth += 1,
            ']' | ')' | '}' => depth -= 1,
            _ => {}
        }
        if depth == 0
            && quote.is_none()
            && let Some((_, pattern, arrow, dashed, thick)) = edge_operator_at(&line[index..])
        {
            return Some((index, pattern, arrow, dashed, thick));
        }
    }
    None
}

fn parse_edge(line: &str, line_no: usize) -> Result<Option<Edge>, String> {
    let Some((position, pattern, arrow, dashed, thick)) = find_edge_operator(line) else {
        return Ok(None);
    };
    let from = line[..position].trim();
    if !valid_id(from) {
        return Err(format!("Line {line_no}: invalid edge source '{from}'"));
    }
    let mut rest = line[position + pattern.len()..].trim();
    let mut label = None;
    if let Some(after_bar) = rest.strip_prefix('|') {
        let Some(end) = after_bar.find('|') else {
            return Err(format!("Line {line_no}: unterminated edge label"));
        };
        let label_text = parse_label_content(&after_bar[..end], line_no)?;
        label = Some(label_text);
        rest = after_bar[end + 1..].trim();
    }
    if !valid_id(rest) {
        return Err(format!("Line {line_no}: invalid edge target '{rest}'"));
    }
    Ok(Some(Edge {
        from: from.to_string(),
        to: rest.to_string(),
        label,
        arrow,
        dashed,
        thick,
    }))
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

fn parse_style(rest: &str, line_no: usize) -> Result<(String, BTreeMap<String, String>), String> {
    let rest = rest.trim();
    let mut words = rest.splitn(2, char::is_whitespace);
    let id = words.next().unwrap_or("").trim();
    if !valid_id(id) {
        return Err(format!("Line {line_no}: invalid style target '{id}'"));
    }
    let declarations = words.next().unwrap_or("").trim();
    if declarations.is_empty() {
        return Err(format!("Line {line_no}: style requires declarations"));
    }
    let parts: Vec<&str> = if declarations.contains(',') {
        declarations.split(',').map(str::trim).collect()
    } else {
        declarations.split_whitespace().collect()
    };
    let mut style = BTreeMap::new();
    for part in parts {
        if part.is_empty() {
            continue;
        }
        let Some((key, value)) = part.split_once(':') else {
            return Err(format!(
                "Line {line_no}: invalid style declaration '{part}'"
            ));
        };
        let key = key.trim().to_ascii_lowercase();
        let value = value.trim();
        match key.as_str() {
            "fill" | "stroke" | "color" => {
                let color = theme::color(value)
                    .map_err(|err| format!("Line {line_no}: invalid style color: {err}"))?;
                style.insert(key, color);
            }
            "stroke-width" => {
                let numeric = value.strip_suffix("px").unwrap_or(value).trim();
                let width: f64 = numeric
                    .parse()
                    .map_err(|_| format!("Line {line_no}: invalid stroke-width '{value}'"))?;
                if !width.is_finite() || !(0.0..=20.0).contains(&width) {
                    return Err(format!(
                        "Line {line_no}: stroke-width must be between 0 and 20"
                    ));
                }
                style.insert(key, numeric.to_string());
            }
            "stroke-dasharray" => {
                if value.is_empty()
                    || !value
                        .chars()
                        .all(|ch| ch.is_ascii_digit() || matches!(ch, ' ' | ',' | '.'))
                {
                    return Err(format!(
                        "Line {line_no}: invalid stroke-dasharray '{value}'"
                    ));
                }
                style.insert(key, value.to_string());
            }
            _ => {
                return Err(format!(
                    "Line {line_no}: unsupported style property '{key}'"
                ));
            }
        }
    }
    if style.is_empty() {
        return Err(format!("Line {line_no}: style requires declarations"));
    }
    Ok((id.to_string(), style))
}

enum ParsedStatement {
    Node {
        id: String,
        label: String,
        shape: Shape,
        span: usize,
    },
    GroupStart {
        id: String,
        label: String,
        span: usize,
    },
    Columns(usize),
    End,
    Style(String, BTreeMap<String, String>),
    Edge(Edge),
}

fn parse_shape_rest(rest: &str, line_no: usize) -> Result<Option<(Shape, String, usize)>, String> {
    // Order matters: check multi-character delimiters before single ones.
    const SHAPES: [(&str, &str, Shape); 7] = [
        ("[(", ")]", Shape::Cylinder),
        ("([", "])", Shape::Stadium),
        ("((", "))", Shape::Circle),
        ("{{", "}}", Shape::Hexagon),
        ("[", "]", Shape::Rect),
        ("(", ")", Shape::Rounded),
        ("{", "}", Shape::Diamond),
    ];
    if rest.is_empty() || rest.starts_with(':') {
        return Ok(None);
    }
    for (prefix, closing, shape) in SHAPES {
        if !rest.starts_with(prefix) {
            continue;
        }
        let after_prefix = &rest[prefix.len()..];
        let end = find_closing_sequence(after_prefix, closing, line_no)?;
        let content = &after_prefix[..end];
        let after = &after_prefix[end + closing.len()..];
        let label = parse_label_content(content, line_no)?;
        let span = parse_span(after, line_no)?;
        return Ok(Some((shape, label, span)));
    }
    Err(format!(
        "Line {line_no}: unrecognized block shape syntax '{rest}'"
    ))
}

fn parse_arrow_statement(line: &str, line_no: usize) -> Result<ParsedStatement, String> {
    let Some(lt) = line.find('<') else {
        return Err(format!("Line {line_no}: expected block arrow"));
    };
    let id = line[..lt].trim();
    if !valid_id(id) {
        return Err(format!("Line {line_no}: invalid block arrow id '{id}'"));
    }
    let rest = &line[lt..];
    if !rest.starts_with("<[") {
        return Err(format!(
            "Line {line_no}: expected block arrow syntax '<[\"Label\"]>(direction)'"
        ));
    }
    let payload = &rest[2..];
    let end = find_closing_sequence(payload, "]>", line_no)?;
    let content = &payload[..end];
    let label = if content.trim().is_empty() {
        return Err(format!("Line {line_no}: block arrow label cannot be empty"));
    } else {
        parse_label_content(content, line_no)?
    };
    let after = payload[end + 2..].trim_start();
    let Some(after_open) = after.strip_prefix('(') else {
        return Err(format!(
            "Line {line_no}: block arrow requires a direction in parentheses"
        ));
    };
    let Some(close) = after_open.find(')') else {
        return Err(format!(
            "Line {line_no}: unterminated block arrow direction"
        ));
    };
    let direction_text = &after_open[..close];
    let Some(direction) = ArrowDirection::parse(direction_text) else {
        return Err(format!(
            "Line {line_no}: block arrow direction must be right, left, up, or down"
        ));
    };
    let span = parse_span(&after_open[close + 1..], line_no)?;
    Ok(ParsedStatement::Node {
        id: id.to_string(),
        label,
        shape: Shape::Arrow(direction),
        span,
    })
}

fn parse_statement(line: &str, line_no: usize) -> Result<ParsedStatement, String> {
    if let Some(rest) = keyword_rest(line, "columns") {
        let value: usize = rest
            .parse()
            .map_err(|_| format!("Line {line_no}: invalid column count"))?;
        if !(1..=MAX_COLUMNS).contains(&value) {
            return Err(format!(
                "Line {line_no}: columns must be between 1 and {MAX_COLUMNS}"
            ));
        }
        return Ok(ParsedStatement::Columns(value));
    }
    if line.eq_ignore_ascii_case("end") {
        return Ok(ParsedStatement::End);
    }
    if let Some(rest) = keyword_rest(line, "style") {
        let (id, style) = parse_style(rest, line_no)?;
        return Ok(ParsedStatement::Style(id, style));
    }
    if let Some(edge) = parse_edge(line, line_no)? {
        return Ok(ParsedStatement::Edge(edge));
    }
    if line
        .get(..6)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("block:"))
    {
        let rest = line[6..].trim();
        let id_end = rest
            .find(|ch: char| ch == '[' || ch == ':' || ch.is_whitespace())
            .unwrap_or(rest.len());
        let id = rest[..id_end].trim();
        if !valid_id(id) {
            return Err(format!("Line {line_no}: invalid nested block id '{id}'"));
        }
        let mut after = rest[id_end..].trim();
        let mut label = id.to_string();
        if let Some(bracketed) = after.strip_prefix('[') {
            let end = find_closing_sequence(bracketed, "]", line_no)?;
            label = parse_label_content(&bracketed[..end], line_no)?;
            after = bracketed[end + 1..].trim();
        }
        let span = parse_span(after, line_no)?;
        return Ok(ParsedStatement::GroupStart {
            id: id.to_string(),
            label,
            span,
        });
    }
    if line.eq_ignore_ascii_case("space")
        || line
            .get(..6)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("space:"))
    {
        let rest = if line.eq_ignore_ascii_case("space") {
            ""
        } else {
            &line[5..]
        };
        let span = parse_span(rest, line_no)?;
        return Ok(ParsedStatement::Node {
            id: String::new(),
            label: String::new(),
            shape: Shape::Space,
            span,
        });
    }
    if let Some(lt) = line.find('<') {
        let candidate_id = line[..lt].trim();
        let rest = &line[lt..];
        if valid_id(candidate_id) && rest.starts_with("<[") {
            return parse_arrow_statement(line, line_no);
        }
    }
    let id_end = line
        .find(|ch: char| !(ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-')))
        .unwrap_or(line.len());
    let id = &line[..id_end];
    if !valid_id(id) {
        return Err(format!("Line {line_no}: invalid block statement"));
    }
    let rest = line[id_end..].trim();
    if let Some((shape, label, span)) = parse_shape_rest(rest, line_no)? {
        return Ok(ParsedStatement::Node {
            id: id.to_string(),
            label,
            shape,
            span,
        });
    }
    let span = parse_span(rest, line_no)?;
    Ok(ParsedStatement::Node {
        id: id.to_string(),
        label: id.to_string(),
        shape: Shape::Plain,
        span,
    })
}

fn split_top_level_tokens(line: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let mut depth = 0_i32;
    for ch in line.chars() {
        if let Some(open) = quote {
            current.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == open {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => {
                quote = Some(ch);
                current.push(ch);
            }
            '[' | '(' | '{' => {
                depth += 1;
                current.push(ch);
            }
            ']' | ')' | '}' => {
                depth -= 1;
                current.push(ch);
            }
            ch if ch.is_whitespace() && depth <= 0 => {
                if !current.is_empty() {
                    tokens.push(std::mem::take(&mut current));
                }
            }
            _ => current.push(ch),
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

fn parse(source: &str) -> Result<Diagram, String> {
    if source.len() > MAX_INPUT_BYTES {
        return Err("Block diagram exceeds the 64 KiB input limit".into());
    }
    let mut lines = source
        .lines()
        .enumerate()
        .map(|(index, line)| (index + 1, line.trim()))
        .filter(|(_, line)| !line.is_empty() && !line.starts_with("%%"));
    let (header_no, header) = lines.next().ok_or("Empty block diagram")?;
    if !header.eq_ignore_ascii_case("block-beta") && !header.eq_ignore_ascii_case("block") {
        return Err(format!(
            "Line {header_no}: expected 'block-beta' or 'block' header"
        ));
    }
    let mut diagram = Diagram {
        containers: vec![Container {
            id: None,
            label: String::new(),
            columns: DEFAULT_COLUMNS,
            placements: Vec::new(),
        }],
        leaves: Vec::new(),
        edges: Vec::new(),
        styles: HashMap::new(),
    };
    let mut stack: Vec<usize> = vec![0];
    let mut declared: HashSet<String> = HashSet::new();
    for (line_no, line) in lines {
        let is_keyword_line = keyword_rest(line, "columns").is_some()
            || keyword_rest(line, "style").is_some()
            || line.eq_ignore_ascii_case("end")
            || line
                .get(..6)
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case("block:"))
            || find_edge_operator(line).is_some();
        let statements: Vec<ParsedStatement> = if is_keyword_line {
            vec![parse_statement(line, line_no)?]
        } else {
            let chunks = split_top_level_tokens(line);
            if chunks.len() <= 1 {
                vec![parse_statement(line, line_no)?]
            } else {
                chunks
                    .iter()
                    .map(|chunk| parse_statement(chunk, line_no))
                    .collect::<Result<_, _>>()?
            }
        };
        for statement in statements {
            match statement {
                ParsedStatement::Columns(columns) => {
                    let current = *stack.last().unwrap();
                    diagram.containers[current].columns = columns;
                }
                ParsedStatement::End => {
                    if stack.len() <= 1 {
                        return Err(format!("Line {line_no}: unexpected 'end'"));
                    }
                    stack.pop();
                }
                ParsedStatement::Style(id, style) => {
                    diagram.styles.insert(id, style);
                }
                ParsedStatement::Edge(edge) => {
                    if diagram.edges.len() >= MAX_EDGES {
                        return Err(format!("Block diagram supports at most {MAX_EDGES} edges"));
                    }
                    diagram.edges.push(edge);
                }
                ParsedStatement::GroupStart { id, label, span } => {
                    if stack.len() > MAX_DEPTH {
                        return Err(format!(
                            "Line {line_no}: nested blocks exceed depth {MAX_DEPTH}"
                        ));
                    }
                    if !declared.insert(id.clone()) {
                        return Err(format!("Line {line_no}: duplicate block id '{id}'"));
                    }
                    if diagram
                        .containers
                        .iter()
                        .filter(|container| container.id.is_some())
                        .count()
                        >= MAX_GROUPS
                    {
                        return Err(format!(
                            "Block diagram supports at most {MAX_GROUPS} nested blocks"
                        ));
                    }
                    let container_index = diagram.containers.len();
                    diagram.containers.push(Container {
                        id: Some(id),
                        label,
                        columns: DEFAULT_COLUMNS,
                        placements: Vec::new(),
                    });
                    let parent = *stack.last().unwrap();
                    diagram.containers[parent].placements.push(Placement {
                        child: ChildRef::Group(container_index),
                        span,
                    });
                    stack.push(container_index);
                }
                ParsedStatement::Node {
                    id,
                    label,
                    shape,
                    span,
                } => {
                    if shape != Shape::Space && !declared.insert(id.clone()) {
                        return Err(format!("Line {line_no}: duplicate block id '{id}'"));
                    }
                    if diagram.leaves.len() >= MAX_LEAVES {
                        return Err(format!(
                            "Block diagram supports at most {MAX_LEAVES} blocks"
                        ));
                    }
                    let leaf_index = diagram.leaves.len();
                    let accent = diagram
                        .leaves
                        .iter()
                        .filter(|leaf| leaf.shape != Shape::Space)
                        .count();
                    diagram.leaves.push(Leaf {
                        id,
                        label,
                        shape,
                        accent,
                    });
                    let parent = *stack.last().unwrap();
                    diagram.containers[parent].placements.push(Placement {
                        child: ChildRef::Leaf(leaf_index),
                        span,
                    });
                }
            }
        }
    }
    if stack.len() > 1 {
        let open = *stack.last().unwrap();
        let id = diagram.containers[open].id.clone().unwrap_or_default();
        return Err(format!("Unclosed nested block '{id}'"));
    }
    if diagram.leaves.iter().all(|leaf| leaf.shape == Shape::Space) {
        return Err("Block diagram requires at least one visible block".into());
    }
    for edge in &diagram.edges {
        if !declared.contains(&edge.from) {
            return Err(format!("Edge references unknown block '{}'", edge.from));
        }
        if !declared.contains(&edge.to) {
            return Err(format!("Edge references unknown block '{}'", edge.to));
        }
    }
    for id in diagram.styles.keys() {
        if !declared.contains(id) {
            return Err(format!("Style references unknown block '{id}'"));
        }
    }
    Ok(diagram)
}

// ---------------------------------------------------------------------------
// Layout
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct LeafLayout {
    lines: Vec<String>,
    width: f64,
    height: f64,
    text_center_x: f64,
    text_center_y: f64,
}

#[derive(Clone, Debug)]
struct GridItem {
    child: ChildRef,
    span: usize,
    start: usize,
    width: f64,
    height: f64,
}

#[derive(Clone, Debug)]
struct GridRow {
    items: Vec<GridItem>,
    height: f64,
}

#[derive(Clone, Debug)]
struct GridInfo {
    rows: Vec<GridRow>,
    column_widths: Vec<f64>,
    content_width: f64,
    content_height: f64,
}

#[derive(Clone, Debug)]
struct ContainerLayout {
    grid: GridInfo,
    header_lines: Vec<String>,
    header_height: f64,
    outer_width: f64,
    outer_height: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Rect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl Rect {
    fn right(self) -> f64 {
        self.x + self.width
    }

    fn bottom(self) -> f64 {
        self.y + self.height
    }

    fn center(self) -> Point {
        Point {
            x: self.x + self.width / 2.0,
            y: self.y + self.height / 2.0,
        }
    }
}

fn leaf_layout(leaf: &Leaf) -> LeafLayout {
    if leaf.shape == Shape::Space {
        return LeafLayout {
            lines: Vec::new(),
            width: 0.0,
            height: 0.0,
            text_center_x: 0.0,
            text_center_y: 0.0,
        };
    }
    let max_text = match leaf.shape {
        Shape::Arrow(_) => 150.0,
        Shape::Diamond => 110.0,
        Shape::Circle => 100.0,
        _ => MAX_LABEL_WIDTH,
    };
    let lines = wrap_text(&leaf.label, max_text, LABEL_SIZE, LABEL_WEIGHT);
    let text_width = lines
        .iter()
        .map(|line| measure_text_width(line, LABEL_SIZE, LABEL_WEIGHT))
        .fold(0.0_f64, f64::max);
    let text_height = lines.len() as f64 * LABEL_LINE_HEIGHT;
    let mut width = (text_width + 2.0 * NODE_PAD_X).max(MIN_NODE_WIDTH);
    let mut height = (text_height + 2.0 * NODE_PAD_Y).max(36.0);
    let mut text_center_x = width / 2.0;
    let mut text_center_y = height / 2.0;
    match leaf.shape {
        Shape::Arrow(_) => {
            width = (text_width + 2.0 * NODE_PAD_X + 48.0).max(140.0);
            height = (text_height + 2.0 * NODE_PAD_Y + 10.0).max(46.0);
            text_center_x = width / 2.0;
            text_center_y = height / 2.0;
        }
        Shape::Diamond => {
            width = (width * 1.55).max(text_width * 1.8 + 32.0);
            height = (height * 1.45).max(text_height * 1.8 + 30.0);
            text_center_x = width / 2.0;
            text_center_y = height / 2.0;
        }
        Shape::Circle => {
            let side = (text_width.hypot(text_height) + 26.0).max(58.0);
            width = side;
            height = side;
            text_center_x = width / 2.0;
            text_center_y = height / 2.0;
        }
        Shape::Hexagon => {
            width += 32.0;
            text_center_x = width / 2.0;
        }
        Shape::Cylinder => {
            height += 10.0;
            text_center_y = height / 2.0 + 4.0;
        }
        Shape::Stadium => {
            width = width.max(height + 24.0);
            text_center_x = width / 2.0;
        }
        Shape::Plain | Shape::Rect | Shape::Rounded | Shape::Space => {}
    }
    LeafLayout {
        lines,
        width,
        height,
        text_center_x,
        text_center_y,
    }
}

struct LayoutState<'a> {
    diagram: &'a Diagram,
    leaf_layouts: Vec<LeafLayout>,
    container_layouts: Vec<Option<ContainerLayout>>,
}

impl<'a> LayoutState<'a> {
    fn child_size(&self, child: ChildRef) -> (f64, f64) {
        match child {
            ChildRef::Leaf(index) => {
                let layout = &self.leaf_layouts[index];
                (layout.width, layout.height)
            }
            ChildRef::Group(index) => {
                let layout = self.container_layouts[index].as_ref().unwrap();
                (layout.outer_width, layout.outer_height)
            }
        }
    }

    fn measure_container(&mut self, container_index: usize) -> (f64, f64) {
        let container = self.diagram.containers[container_index].clone();
        let columns = container.columns.clamp(1, MAX_COLUMNS);
        let mut rows: Vec<Vec<GridItem>> = Vec::new();
        let mut current_row: Vec<GridItem> = Vec::new();
        let mut cursor = 0usize;
        for placement in &container.placements {
            let span = placement.span.clamp(1, columns);
            if cursor + span > columns && !current_row.is_empty() {
                rows.push(std::mem::take(&mut current_row));
                cursor = 0;
            }
            let (width, height) = match placement.child {
                ChildRef::Group(group_index) => {
                    self.measure_container(group_index);
                    self.child_size(placement.child)
                }
                ChildRef::Leaf(leaf_index) => self.child_size(ChildRef::Leaf(leaf_index)),
            };
            let start = cursor;
            cursor += span;
            current_row.push(GridItem {
                child: placement.child,
                span,
                start,
                width,
                height,
            });
            if cursor == columns {
                rows.push(std::mem::take(&mut current_row));
                cursor = 0;
            }
        }
        if !current_row.is_empty() {
            rows.push(current_row);
        }
        let used_columns = rows
            .iter()
            .flat_map(|row| row.iter())
            .map(|item| item.start + item.span)
            .max()
            .unwrap_or(0)
            .max(1);
        let mut column_widths = vec![0.0_f64; used_columns];
        for row in &rows {
            for item in row {
                if item.span == 1 {
                    column_widths[item.start] = column_widths[item.start].max(item.width);
                }
            }
        }
        for row in &rows {
            for item in row {
                if item.span > 1 {
                    let start = item.start;
                    let end = (start + item.span).min(used_columns);
                    let span = end - start;
                    if span == 0 {
                        continue;
                    }
                    let gaps = (span - 1) as f64 * COL_GAP;
                    let needed = (item.width - gaps).max(0.0);
                    let current: f64 = column_widths[start..end].iter().sum();
                    if current < needed {
                        let share = (needed - current) / span as f64;
                        for width in &mut column_widths[start..end] {
                            *width += share;
                        }
                    }
                }
            }
        }
        for width in &mut column_widths {
            *width = width.max(48.0);
        }
        let mut row_heights = Vec::with_capacity(rows.len());
        for row in &rows {
            let height = row.iter().map(|item| item.height).fold(0.0_f64, f64::max);
            row_heights.push(height);
        }
        let rows: Vec<GridRow> = rows
            .into_iter()
            .zip(row_heights)
            .map(|(items, height)| GridRow { items, height })
            .collect();
        let content_width = column_widths.iter().sum::<f64>()
            + column_widths.len().saturating_sub(1) as f64 * COL_GAP;
        let content_height = rows.iter().map(|row| row.height).sum::<f64>()
            + rows.len().saturating_sub(1) as f64 * ROW_GAP;
        let grid = GridInfo {
            rows,
            column_widths,
            content_width,
            content_height,
        };
        let header_lines = if container.id.is_some() {
            wrap_text(&container.label, 220.0, 12.0, 600)
        } else {
            Vec::new()
        };
        let header_height = if header_lines.is_empty() {
            0.0
        } else {
            header_lines.len() as f64 * 12.0 * 1.3 + 12.0
        };
        let header_width = header_lines
            .iter()
            .map(|line| measure_text_width(line, 12.0, 600))
            .fold(0.0_f64, f64::max);
        let outer_width = if container.id.is_some() {
            (content_width + 2.0 * GROUP_PAD_X)
                .max(GROUP_MIN_WIDTH)
                .max(header_width + 2.0 * GROUP_PAD_X)
        } else {
            content_width
        };
        let outer_height = if container.id.is_some() {
            header_height + GROUP_HEADER_GAP + content_height + GROUP_PAD_BOTTOM
        } else {
            content_height
        };
        self.container_layouts[container_index] = Some(ContainerLayout {
            grid,
            header_lines,
            header_height,
            outer_width,
            outer_height,
        });
        (outer_width, outer_height)
    }

    fn place_container(
        &self,
        container_index: usize,
        origin_x: f64,
        origin_y: f64,
        leaf_rects: &mut [Rect],
        group_rects: &mut [Option<Rect>],
    ) {
        let layout = self.container_layouts[container_index].as_ref().unwrap();
        let mut row_top = 0.0;
        for row in &layout.grid.rows {
            for item in &row.items {
                let start = item.start;
                let end = start + item.span;
                let span_gap = (item.span.saturating_sub(1)) as f64 * COL_GAP;
                let span_left: f64 = layout.grid.column_widths
                    [..start.min(layout.grid.column_widths.len())]
                    .iter()
                    .sum::<f64>()
                    + start as f64 * COL_GAP;
                let span_width: f64 = layout.grid.column_widths[start
                    .min(layout.grid.column_widths.len())
                    ..end.min(layout.grid.column_widths.len())]
                    .iter()
                    .sum::<f64>()
                    + span_gap;
                let x = origin_x + span_left + (span_width - item.width).max(0.0) / 2.0;
                let y = origin_y + row_top + (row.height - item.height).max(0.0) / 2.0;
                match item.child {
                    ChildRef::Leaf(leaf_index) => {
                        leaf_rects[leaf_index] = Rect {
                            x,
                            y,
                            width: item.width,
                            height: item.height,
                        };
                    }
                    ChildRef::Group(group_index) => {
                        let group_layout = self.container_layouts[group_index].as_ref().unwrap();
                        let content_width = group_layout.grid.content_width;
                        let rect = Rect {
                            x,
                            y,
                            width: item.width,
                            height: item.height,
                        };
                        group_rects[group_index] = Some(rect);
                        self.place_container(
                            group_index,
                            x + (item.width - content_width) / 2.0,
                            y + group_layout.header_height + GROUP_HEADER_GAP,
                            leaf_rects,
                            group_rects,
                        );
                    }
                }
            }
            row_top += row.height + ROW_GAP;
        }
    }
}

// ---------------------------------------------------------------------------
// Rendering
// ---------------------------------------------------------------------------

fn root_svg(width: f64, height: f64, options: &RenderOptions, p: &Palette) -> String {
    let mut out = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" class="block-diagram" width="{width}" height="{height}" viewBox="0 0 {width} {height}" font-family="{}, system-ui, sans-serif">"#,
        escape(&options.font)
    );
    if !options.transparent {
        write!(out, r#"<rect width="100%" height="100%" fill="{}"/>"#, p.bg).unwrap();
    }
    out
}

fn polygon_points(points: &[(f64, f64)]) -> String {
    points
        .iter()
        .map(|(x, y)| format!("{x:.2},{y:.2}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn arrow_polygon(rect: Rect, direction: ArrowDirection) -> Vec<(f64, f64)> {
    let (x, y, w, h) = (rect.x, rect.y, rect.width, rect.height);
    let cx = x + w / 2.0;
    let cy = y + h / 2.0;
    match direction {
        ArrowDirection::Right => {
            let head = (w * 0.30).clamp(20.0, 38.0);
            let shaft = h * 0.27;
            vec![
                (x, cy - shaft),
                (x + w - head, cy - shaft),
                (x + w - head, y),
                (x + w, cy),
                (x + w - head, y + h),
                (x + w - head, cy + shaft),
                (x, cy + shaft),
            ]
        }
        ArrowDirection::Left => {
            let head = (w * 0.30).clamp(20.0, 38.0);
            let shaft = h * 0.27;
            vec![
                (x + w, cy - shaft),
                (x + head, cy - shaft),
                (x + head, y),
                (x, cy),
                (x + head, y + h),
                (x + head, cy + shaft),
                (x + w, cy + shaft),
            ]
        }
        ArrowDirection::Down => {
            let head = (h * 0.32).clamp(18.0, 30.0);
            let shaft = w * 0.27;
            vec![
                (cx - shaft, y),
                (cx + shaft, y),
                (cx + shaft, y + h - head),
                (x + w, y + h - head),
                (cx, y + h),
                (x, y + h - head),
                (cx - shaft, y + h - head),
            ]
        }
        ArrowDirection::Up => {
            let head = (h * 0.32).clamp(18.0, 30.0);
            let shaft = w * 0.27;
            vec![
                (cx - shaft, y + h),
                (cx + shaft, y + h),
                (cx + shaft, y + head),
                (x + w, y + head),
                (cx, y),
                (x, y + head),
                (cx - shaft, y + head),
            ]
        }
    }
}

fn style_color<'a>(style: Option<&'a BTreeMap<String, String>>, key: &str) -> Option<&'a str> {
    style.and_then(|map| map.get(key)).map(String::as_str)
}

fn draw_leaf(
    out: &mut String,
    leaf: &Leaf,
    layout: &LeafLayout,
    rect: Rect,
    p: &Palette,
    style: Option<&BTreeMap<String, String>>,
) -> Result<(), String> {
    let accent = series_color(leaf.accent % 6, &p.arrow, &p.bg)?;
    let fill = match style_color(style, "fill") {
        Some(value) => value.to_string(),
        None => mix(&p.bg, &accent, 0.10)?,
    };
    let stroke = match style_color(style, "stroke") {
        Some(value) => value.to_string(),
        None => mix(&p.bg, &accent, 0.58)?,
    };
    let text_color = style_color(style, "color").unwrap_or(&p.text).to_string();
    let stroke_width = style
        .and_then(|map| map.get("stroke-width"))
        .and_then(|value| value.parse::<f64>().ok())
        .unwrap_or(if leaf.shape == Shape::Plain { 1.2 } else { 1.4 });
    let dash = style
        .and_then(|map| map.get("stroke-dasharray"))
        .map(|value| format!(r#" stroke-dasharray="{value}""#))
        .unwrap_or_default();
    let (x, y, w, h) = (rect.x, rect.y, rect.width, rect.height);
    write!(
        out,
        r#"<g class="block-node" data-id="{}" data-shape="{}"><title>{}</title>"#,
        escape(&leaf.id),
        leaf.shape.data_name(),
        escape(&leaf.label)
    )
    .unwrap();
    match leaf.shape {
        Shape::Plain | Shape::Rect => {
            write!(
                out,
                r#"<rect class="block-shape" x="{x:.2}" y="{y:.2}" width="{w:.2}" height="{h:.2}" rx="4" ry="4" fill="{fill}" stroke="{stroke}" stroke-width="{stroke_width}"{dash}/>"#
            )
            .unwrap();
        }
        Shape::Rounded => {
            write!(
                out,
                r#"<rect class="block-shape" x="{x:.2}" y="{y:.2}" width="{w:.2}" height="{h:.2}" rx="12" ry="12" fill="{fill}" stroke="{stroke}" stroke-width="{stroke_width}"{dash}/>"#
            )
            .unwrap();
        }
        Shape::Stadium => {
            let r = (h / 2.0).min(w / 2.0);
            write!(
                out,
                r#"<rect class="block-shape" x="{x:.2}" y="{y:.2}" width="{w:.2}" height="{h:.2}" rx="{r:.2}" ry="{r:.2}" fill="{fill}" stroke="{stroke}" stroke-width="{stroke_width}"{dash}/>"#
            )
            .unwrap();
        }
        Shape::Cylinder => {
            let ry = (h / 4.0).clamp(4.0, 8.0);
            let cx = x + w / 2.0;
            let right = x + w;
            let top = y + ry;
            let bottom = y + h - ry;
            let bottom_y = y + h;
            let bottom_control_y = y + h - ry * 0.4;
            let left_control_x = x + w * 0.25;
            let right_control_x = x + w * 0.75;
            let body = format!(
                "M {x:.2},{top:.2} L {x:.2},{bottom:.2} C {x:.2},{bottom_control_y:.2} {left_control_x:.2},{bottom_y:.2} {cx:.2},{bottom_y:.2} C {right_control_x:.2},{bottom_y:.2} {right:.2},{bottom_control_y:.2} {right:.2},{bottom:.2} L {right:.2},{top:.2} Z"
            );
            write!(
                out,
                r#"<path class="block-shape" d="{body}" fill="{fill}" stroke="{stroke}" stroke-width="{stroke_width}"{dash}/><ellipse class="block-cylinder-cap" cx="{cx:.2}" cy="{top:.2}" rx="{:.2}" ry="{ry:.2}" fill="{fill}" stroke="{stroke}" stroke-width="{stroke_width}"/>"#,
                w / 2.0
            )
            .unwrap();
        }
        Shape::Circle => {
            write!(
                out,
                r#"<ellipse class="block-shape" cx="{:.2}" cy="{:.2}" rx="{:.2}" ry="{:.2}" fill="{fill}" stroke="{stroke}" stroke-width="{stroke_width}"{dash}/>"#,
                x + w / 2.0,
                y + h / 2.0,
                w / 2.0,
                h / 2.0
            )
            .unwrap();
        }
        Shape::Diamond => {
            let points = polygon_points(&[
                (x + w / 2.0, y),
                (x + w, y + h / 2.0),
                (x + w / 2.0, y + h),
                (x, y + h / 2.0),
            ]);
            write!(
                out,
                r#"<polygon class="block-shape" points="{points}" fill="{fill}" stroke="{stroke}" stroke-width="{stroke_width}"{dash}/>"#
            )
            .unwrap();
        }
        Shape::Hexagon => {
            let inset = (w * 0.12).clamp(8.0, 18.0);
            let points = polygon_points(&[
                (x + inset, y),
                (x + w - inset, y),
                (x + w, y + h / 2.0),
                (x + w - inset, y + h),
                (x + inset, y + h),
                (x, y + h / 2.0),
            ]);
            write!(
                out,
                r#"<polygon class="block-shape" points="{points}" fill="{fill}" stroke="{stroke}" stroke-width="{stroke_width}"{dash}/>"#
            )
            .unwrap();
        }
        Shape::Arrow(direction) => {
            let points = polygon_points(&arrow_polygon(rect, direction));
            write!(
                out,
                r#"<polygon class="block-shape block-arrow-shape" points="{points}" fill="{fill}" stroke="{stroke}" stroke-width="{stroke_width}"{dash}/>"#
            )
            .unwrap();
        }
        Shape::Space => {}
    }
    if leaf.shape != Shape::Space && !layout.lines.is_empty() {
        out.push_str(&plain_text(
            &layout.lines.join("\n"),
            x + layout.text_center_x,
            y + layout.text_center_y,
            LABEL_SIZE,
            LABEL_WEIGHT,
            &text_color,
            "middle",
        ));
    }
    out.push_str("</g>");
    Ok(())
}

fn draw_group(
    out: &mut String,
    container_index: usize,
    diagram: &Diagram,
    layout: &ContainerLayout,
    rect: Rect,
    p: &Palette,
) -> Result<(), String> {
    let container = &diagram.containers[container_index];
    let style = container.id.as_ref().and_then(|id| diagram.styles.get(id));
    let fill = match style_color(style, "fill") {
        Some(value) => value.to_string(),
        None => mix(&p.bg, &p.text, 0.028)?,
    };
    let stroke = match style_color(style, "stroke") {
        Some(value) => value.to_string(),
        None => p.inner_stroke.clone(),
    };
    let text_color = style_color(style, "color")
        .unwrap_or(&p.secondary)
        .to_string();
    let title = container.label.clone();
    let id = container.id.clone().unwrap_or_default();
    write!(
        out,
        r#"<g class="block-group" data-id="{}"><title>{}</title><rect class="block-group-box" x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" rx="10" ry="10" fill="{fill}" stroke="{stroke}" stroke-width="1.2"/>"#,
        escape(&id),
        escape(&title),
        rect.x,
        rect.y,
        rect.width,
        rect.height
    )
    .unwrap();
    if !layout.header_lines.is_empty() {
        out.push_str(&plain_text(
            &layout.header_lines.join("\n"),
            rect.x + GROUP_PAD_X,
            rect.y + layout.header_height / 2.0,
            12.0,
            600,
            &text_color,
            "start",
        ));
    }
    out.push_str("</g>");
    Ok(())
}

fn cleanup_route(points: Vec<Point>) -> Vec<Point> {
    let mut cleaned: Vec<Point> = Vec::with_capacity(points.len());
    for point in points {
        if cleaned
            .last()
            .is_some_and(|last| (last.x - point.x).abs() < 0.01 && (last.y - point.y).abs() < 0.01)
        {
            continue;
        }
        cleaned.push(point);
    }
    if cleaned.len() > 2 {
        let mut simplified = Vec::with_capacity(cleaned.len());
        simplified.push(cleaned[0]);
        for index in 1..cleaned.len() - 1 {
            let prev = simplified.last().unwrap();
            let current = cleaned[index];
            let next = cleaned[index + 1];
            let collinear = ((prev.x - current.x).abs() < 0.01
                && (current.x - next.x).abs() < 0.01)
                || ((prev.y - current.y).abs() < 0.01 && (current.y - next.y).abs() < 0.01);
            if !collinear {
                simplified.push(current);
            }
        }
        simplified.push(*cleaned.last().unwrap());
        return simplified;
    }
    cleaned
}

fn route_edge(from: Rect, to: Rect, self_loop: bool) -> Vec<Point> {
    if self_loop {
        let cy = from.center().y;
        return vec![
            Point {
                x: from.right(),
                y: cy - 4.0,
            },
            Point {
                x: from.right() + 18.0,
                y: cy - 4.0,
            },
            Point {
                x: from.right() + 18.0,
                y: cy + 16.0,
            },
            Point {
                x: from.right(),
                y: cy + 16.0,
            },
        ];
    }
    let sc = from.center();
    let tc = to.center();
    let horizontal = (tc.x - sc.x).abs() >= (tc.y - sc.y).abs();
    let (start_anchor, start_dir) = if horizontal {
        if tc.x >= sc.x {
            (
                Point {
                    x: from.right(),
                    y: sc.y,
                },
                (1.0, 0.0),
            )
        } else {
            (Point { x: from.x, y: sc.y }, (-1.0, 0.0))
        }
    } else if tc.y >= sc.y {
        (
            Point {
                x: sc.x,
                y: from.bottom(),
            },
            (0.0, 1.0),
        )
    } else {
        (Point { x: sc.x, y: from.y }, (0.0, -1.0))
    };
    let (end_anchor, end_dir) = if horizontal {
        if tc.x >= sc.x {
            (Point { x: to.x, y: tc.y }, (-1.0, 0.0))
        } else {
            (
                Point {
                    x: to.right(),
                    y: tc.y,
                },
                (1.0, 0.0),
            )
        }
    } else if tc.y >= sc.y {
        (Point { x: tc.x, y: to.y }, (0.0, -1.0))
    } else {
        (
            Point {
                x: tc.x,
                y: to.bottom(),
            },
            (0.0, 1.0),
        )
    };
    let stub = 16.0;
    let start_stub = Point {
        x: start_anchor.x + start_dir.0 * stub,
        y: start_anchor.y + start_dir.1 * stub,
    };
    let end_stub = Point {
        x: end_anchor.x + end_dir.0 * stub,
        y: end_anchor.y + end_dir.1 * stub,
    };
    let start_horizontal = start_dir.0 != 0.0;
    let end_horizontal = end_dir.0 != 0.0;
    let mut points = vec![start_anchor, start_stub];
    if start_horizontal && end_horizontal {
        let mid_x = (start_stub.x + end_stub.x) / 2.0;
        points.push(Point {
            x: mid_x,
            y: start_stub.y,
        });
        points.push(Point {
            x: mid_x,
            y: end_stub.y,
        });
    } else if !start_horizontal && !end_horizontal {
        let mid_y = (start_stub.y + end_stub.y) / 2.0;
        points.push(Point {
            x: start_stub.x,
            y: mid_y,
        });
        points.push(Point {
            x: end_stub.x,
            y: mid_y,
        });
    } else if start_horizontal {
        points.push(Point {
            x: end_stub.x,
            y: start_stub.y,
        });
    } else {
        points.push(Point {
            x: start_stub.x,
            y: end_stub.y,
        });
    }
    points.push(end_stub);
    points.push(end_anchor);
    cleanup_route(points)
}

fn midpoint(points: &[Point]) -> Point {
    if points.is_empty() {
        return Point { x: 0.0, y: 0.0 };
    }
    let total: f64 = points
        .windows(2)
        .map(|pair| (pair[1].x - pair[0].x).hypot(pair[1].y - pair[0].y))
        .sum();
    if total <= 1e-9 {
        return points[0];
    }
    let mut walked = 0.0;
    for pair in points.windows(2) {
        let dx = pair[1].x - pair[0].x;
        let dy = pair[1].y - pair[0].y;
        let length = dx.hypot(dy);
        if walked + length >= total / 2.0 {
            let t = if length > 0.0 {
                (total / 2.0 - walked) / length
            } else {
                0.0
            };
            return Point {
                x: pair[0].x + dx * t,
                y: pair[0].y + dy * t,
            };
        }
        walked += length;
    }
    *points.last().unwrap()
}

/// Parse and render a block diagram to static SVG.
pub fn render(source: &str, options: &RenderOptions) -> Result<String, String> {
    if !options.padding.is_finite() || !(0.0..=10_000.0).contains(&options.padding) {
        return Err("Spacing must be finite and between 0 and 10000 pixels".into());
    }
    let diagram = parse(source)?;
    let p = theme::resolve(&options.colors)?;
    let padding = options.padding;
    let leaf_layouts: Vec<LeafLayout> = diagram.leaves.iter().map(leaf_layout).collect();
    let mut state = LayoutState {
        diagram: &diagram,
        leaf_layouts,
        container_layouts: vec![None; diagram.containers.len()],
    };
    state.measure_container(0);
    let mut leaf_rects = vec![
        Rect {
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
        };
        diagram.leaves.len()
    ];
    let mut group_rects = vec![None; diagram.containers.len()];
    state.place_container(0, padding, padding, &mut leaf_rects, &mut group_rects);
    let root_layout = state.container_layouts[0].as_ref().unwrap();
    let mut width = root_layout.grid.content_width + 2.0 * padding;
    let mut height = root_layout.grid.content_height + 2.0 * padding;

    let mut rect_by_id: HashMap<&str, Rect> = HashMap::new();
    for (leaf, rect) in diagram.leaves.iter().zip(&leaf_rects) {
        if !leaf.id.is_empty() {
            rect_by_id.insert(leaf.id.as_str(), *rect);
        }
    }
    for (container, rect) in diagram.containers.iter().zip(&group_rects) {
        if let (Some(id), Some(rect)) = (&container.id, rect) {
            rect_by_id.insert(id.as_str(), *rect);
        }
    }

    let mut routes: Vec<Vec<Point>> = Vec::with_capacity(diagram.edges.len());
    for edge in &diagram.edges {
        let from = *rect_by_id
            .get(edge.from.as_str())
            .ok_or_else(|| format!("Missing geometry for block '{}'", edge.from))?;
        let to = *rect_by_id
            .get(edge.to.as_str())
            .ok_or_else(|| format!("Missing geometry for block '{}'", edge.to))?;
        let route = route_edge(from, to, edge.from == edge.to);
        for point in &route {
            width = width.max(point.x + padding);
            height = height.max(point.y + padding);
        }
        routes.push(route);
    }

    struct LabelLayout {
        center_x: f64,
        center_y: f64,
        width: f64,
        height: f64,
        text: String,
    }
    let mut labels: Vec<Option<LabelLayout>> = Vec::with_capacity(diagram.edges.len());
    for (edge, route) in diagram.edges.iter().zip(&routes) {
        let Some(label) = &edge.label else {
            labels.push(None);
            continue;
        };
        let mid = midpoint(route);
        let pill_width = measure_text_width(label, 10.5, 500) + 24.0;
        let pill_height = 20.0;
        width = width
            .max(mid.x + pill_width / 2.0 + padding)
            .max(pill_width + 8.0);
        height = height
            .max(mid.y + pill_height / 2.0 + padding)
            .max(pill_height + 8.0);
        labels.push(Some(LabelLayout {
            center_x: mid.x,
            center_y: mid.y,
            width: pill_width,
            height: pill_height,
            text: label.clone(),
        }));
    }
    for label in labels.iter_mut().flatten() {
        let min_x = label.width / 2.0 + 4.0;
        let max_x = (width - label.width / 2.0 - 4.0).max(min_x);
        label.center_x = label.center_x.clamp(min_x, max_x);
        let min_y = label.height / 2.0 + 4.0;
        let max_y = (height - label.height / 2.0 - 4.0).max(min_y);
        label.center_y = label.center_y.clamp(min_y, max_y);
    }

    let mut out = root_svg(width, height, options, &p);
    write!(
        out,
        r#"<defs><marker id="block-arrow" markerWidth="10" markerHeight="8" refX="9" refY="4" orient="auto-start-reverse"><path d="M0,0 L10,4 L0,8 z" fill="{}"/></marker></defs>"#,
        p.arrow
    )
    .unwrap();

    // Draw nested group boxes from outermost to innermost.
    let mut group_order: Vec<(usize, usize)> = Vec::new();
    fn collect_groups(
        diagram: &Diagram,
        container_index: usize,
        depth: usize,
        out: &mut Vec<(usize, usize)>,
    ) {
        for placement in &diagram.containers[container_index].placements {
            if let ChildRef::Group(group_index) = placement.child {
                out.push((depth, group_index));
                collect_groups(diagram, group_index, depth + 1, out);
            }
        }
    }
    collect_groups(&diagram, 0, 0, &mut group_order);
    group_order.sort_by_key(|(depth, index)| (*depth, *index));
    for (_, group_index) in &group_order {
        if let Some(rect) = group_rects[*group_index] {
            let layout = state.container_layouts[*group_index].as_ref().unwrap();
            draw_group(&mut out, *group_index, &diagram, layout, rect, &p)?;
        }
    }

    let edge_stroke = mix(&p.bg, &p.arrow, 0.82)?;
    for (edge, route) in diagram.edges.iter().zip(&routes) {
        let path = rounded_polyline_path(route, 9.0);
        let marker = if edge.arrow {
            r#" marker-end="url(#block-arrow)""#
        } else {
            ""
        };
        let dash = if edge.dashed {
            r#" stroke-dasharray="6 4""#
        } else {
            ""
        };
        let stroke_width = if edge.thick { 2.8 } else { 1.5 };
        write!(
            out,
            r#"<path class="block-edge" data-from="{}" data-to="{}" d="{path}" fill="none" stroke="{edge_stroke}" stroke-width="{stroke_width}" stroke-linecap="round" stroke-linejoin="round"{dash}{marker}/>"#,
            escape(&edge.from),
            escape(&edge.to)
        )
        .unwrap();
    }

    for (leaf_index, leaf) in diagram.leaves.iter().enumerate() {
        if leaf.shape == Shape::Space {
            continue;
        }
        let layout = &state.leaf_layouts[leaf_index];
        let rect = leaf_rects[leaf_index];
        let style = diagram.styles.get(&leaf.id);
        draw_leaf(&mut out, leaf, layout, rect, &p, style)?;
    }

    for ((edge, _route), label) in diagram.edges.iter().zip(&routes).zip(&labels) {
        let Some(label) = label else {
            continue;
        };
        let pill_fill = mix(&p.bg, &p.arrow, 0.06)?;
        write!(
            out,
            r#"<g class="block-edge-label" data-from="{}" data-to="{}"><rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" rx="10" ry="10" fill="{pill_fill}" stroke="{}" stroke-width="1"/>"#,
            escape(&edge.from),
            escape(&edge.to),
            label.center_x - label.width / 2.0,
            label.center_y - label.height / 2.0,
            label.width,
            label.height,
            p.inner_stroke
        )
        .unwrap();
        out.push_str(&plain_text(
            &label.text,
            label.center_x,
            label.center_y,
            10.5,
            500,
            &p.secondary,
            "middle",
        ));
        out.push_str("</g>");
    }

    out.push_str("</svg>");
    Ok(out)
}
