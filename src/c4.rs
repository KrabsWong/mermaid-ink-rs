//! Native renderer for the five Mermaid C4 diagram types.
use crate::{
    RenderOptions,
    metrics::{measure_text_width, wrap_text},
    render::{escape, plain_text, rounded_polyline_path},
    theme::{self, Palette, readable_on},
    types::Point,
    xychart::{mix, series_color},
};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    fmt::Write,
};

const MAX_INPUT_BYTES: usize = 65_536;
const MAX_LEAVES: usize = 200;
const MAX_BOUNDARIES: usize = 64;
const MAX_BOUNDARY_DEPTH: usize = 16;
const MAX_RELATIONSHIPS: usize = 300;
const MAX_ARGS: usize = 24;

const CARD_PAD_X: f64 = 14.0;
const CARD_PAD_TOP: f64 = 12.0;
const CARD_PAD_BOTTOM: f64 = 12.0;
const MAX_TEXT_WIDTH: f64 = 220.0;
const MIN_CARD_WIDTH: f64 = 168.0;
const PERSON_MIN_WIDTH: f64 = 196.0;
const PERSON_ICON_SPACE: f64 = 34.0;
const QUEUE_EXTRA_RIGHT: f64 = 12.0;
const HEADER_SIZE: f64 = 10.0;
const HEADER_WEIGHT: u16 = 600;
const HEADER_LINE: f64 = 13.0;
const TITLE_SIZE: f64 = 13.0;
const TITLE_WEIGHT: u16 = 700;
const TITLE_LINE: f64 = TITLE_SIZE * 1.3;
const DESCR_SIZE: f64 = 11.0;
const DESCR_LINE: f64 = DESCR_SIZE * 1.3;
const DB_EXTRA_TOP: f64 = 14.0;
const TITLE_BANNER_SIZE: f64 = 16.0;
const TITLE_BANNER_WEIGHT: u16 = 600;
const TITLE_BANNER_LINE: f64 = TITLE_BANNER_SIZE * 1.3;
const EDGE_FONT_SIZE: f64 = 10.5;
const EDGE_FONT_WEIGHT: u16 = 500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum C4Kind {
    Context,
    Container,
    Component,
    Dynamic,
    Deployment,
}

impl C4Kind {
    fn parse(header: &str) -> Option<Self> {
        let lower = header.to_ascii_lowercase();
        match lower.as_str() {
            "c4context" => Some(Self::Context),
            "c4container" => Some(Self::Container),
            "c4component" => Some(Self::Component),
            "c4dynamic" => Some(Self::Dynamic),
            "c4deployment" => Some(Self::Deployment),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BaseKind {
    Person,
    System,
    Container,
    Component,
}

impl BaseKind {
    fn label(self) -> &'static str {
        match self {
            Self::Person => "Person",
            Self::System => "System",
            Self::Container => "Container",
            Self::Component => "Component",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct LeafKind {
    base: BaseKind,
    db: bool,
    queue: bool,
    external: bool,
}

impl LeafKind {
    fn parse(keyword: &str) -> Option<Self> {
        let lower = keyword.to_ascii_lowercase();
        let (stem, external) = if let Some(stem) = lower.strip_suffix("_ext") {
            (stem, true)
        } else {
            (lower.as_str(), false)
        };
        let (base, db, queue) = match stem {
            "person" => (BaseKind::Person, false, false),
            "system" => (BaseKind::System, false, false),
            "systemdb" => (BaseKind::System, true, false),
            "systemqueue" => (BaseKind::System, false, true),
            "container" => (BaseKind::Container, false, false),
            "containerdb" => (BaseKind::Container, true, false),
            "containerqueue" => (BaseKind::Container, false, true),
            "component" => (BaseKind::Component, false, false),
            "componentdb" => (BaseKind::Component, true, false),
            "componentqueue" => (BaseKind::Component, false, true),
            _ => return None,
        };
        Some(Self {
            base,
            db,
            queue,
            external,
        })
    }

    fn kind_label(self) -> String {
        let mut out = String::new();
        if self.external {
            out.push_str("External ");
        }
        out.push_str(self.base.label());
        if self.db {
            out.push_str(" Database");
        } else if self.queue {
            out.push_str(" Queue");
        }
        out
    }

    fn data_kind(self) -> String {
        let base = match self.base {
            BaseKind::Person => "person",
            BaseKind::System => "system",
            BaseKind::Container => "container",
            BaseKind::Component => "component",
        };
        if self.db {
            format!("{base}-db")
        } else if self.queue {
            format!("{base}-queue")
        } else {
            base.to_string()
        }
    }

    fn accent_index(self) -> usize {
        if self.db {
            4
        } else if self.queue {
            5
        } else {
            match self.base {
                BaseKind::Person => 0,
                BaseKind::System => 1,
                BaseKind::Container => 2,
                BaseKind::Component => 3,
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BoundaryAlign {
    Left,
    Right,
}

#[derive(Clone, Debug)]
struct Boundary {
    id: String,
    label: String,
    type_text: String,
    descr: String,
    align: BoundaryAlign,
    children: Vec<Child>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Child {
    Node(usize),
    Boundary(usize),
}

#[derive(Clone, Debug)]
struct Leaf {
    id: String,
    label: String,
    technology: String,
    descr: String,
    kind: LeafKind,
}

#[derive(Clone, Debug)]
struct Relationship {
    from: String,
    to: String,
    source: String,
    target: String,
    label: String,
    technology: String,
    keyword: String,
    direction: String,
    bidirectional: bool,
    step: Option<u32>,
}

#[derive(Clone, Debug)]
struct ParsedDiagram {
    kind: C4Kind,
    title: Option<String>,
    leaves: Vec<Leaf>,
    boundaries: Vec<Boundary>,
    root_children: Vec<Child>,
    relationships: Vec<Relationship>,
}

#[derive(Clone, Debug, Default)]
struct ParsedArgs {
    positional: Vec<String>,
    named: Vec<(String, String)>,
}

impl ParsedArgs {
    fn named(&self, keys: &[&str]) -> Option<&str> {
        self.named
            .iter()
            .rev()
            .find(|(key, _)| keys.contains(&key.as_str()))
            .map(|(_, value)| value.as_str())
    }

    fn positional(&self, index: usize) -> Option<&str> {
        self.positional.get(index).map(String::as_str)
    }
}

fn strip_comment(line: &str) -> &str {
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let mut chars = line.char_indices().peekable();
    while let Some((index, ch)) = chars.next() {
        if let Some(open) = quote {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == open {
                quote = None;
            }
        } else if ch == '"' || ch == '\'' {
            quote = Some(ch);
        } else if ch == '%' && chars.peek().map(|(_, next)| *next) == Some('%') {
            return &line[..index];
        }
    }
    line
}

fn unquote(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    let Some(first) = trimmed.chars().next() else {
        return Ok(String::new());
    };
    if first != '"' && first != '\'' {
        return Ok(trimmed.to_string());
    }
    if trimmed.len() < 2 || !trimmed.ends_with(first) {
        return Err("Unterminated string literal".into());
    }
    let inner = &trimmed[1..trimmed.len() - 1];
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('"') => out.push('"'),
            Some('\'') => out.push('\''),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    Ok(out)
}

fn split_top_level(raw: &str, line_no: usize) -> Result<Vec<String>, String> {
    if raw.trim().is_empty() {
        return Ok(Vec::new());
    }
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let mut depth = 0_i32;
    for ch in raw.chars() {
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
            '(' | '[' | '{' => {
                depth += 1;
                current.push(ch);
            }
            ')' | ']' | '}' => {
                depth -= 1;
                if depth < 0 {
                    return Err(format!("Line {line_no}: unmatched closing bracket"));
                }
                current.push(ch);
            }
            ',' if depth == 0 => {
                if current.trim().is_empty() {
                    return Err(format!("Line {line_no}: empty argument"));
                }
                parts.push(std::mem::take(&mut current));
            }
            _ => current.push(ch),
        }
    }
    if quote.is_some() {
        return Err(format!("Line {line_no}: unterminated string literal"));
    }
    if depth != 0 {
        return Err(format!("Line {line_no}: unbalanced brackets in arguments"));
    }
    if current.trim().is_empty() {
        return Err(format!("Line {line_no}: empty argument"));
    }
    parts.push(current);
    if parts.len() > MAX_ARGS {
        return Err(format!(
            "Line {line_no}: statement has too many arguments (max {MAX_ARGS})"
        ));
    }
    Ok(parts)
}

fn find_top_level_equals(raw: &str) -> Option<usize> {
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let mut depth = 0_i32;
    for (index, ch) in raw.char_indices() {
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
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            '=' if depth == 0 => return Some(index),
            _ => {}
        }
    }
    None
}

fn valid_named_key(raw: &str) -> bool {
    let key = raw.trim();
    if key.is_empty()
        || !key
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '$' | '_' | '-'))
    {
        return false;
    }
    key.starts_with('$')
        || matches!(
            key.to_ascii_lowercase().as_str(),
            "label"
                | "alias"
                | "descr"
                | "description"
                | "techn"
                | "technology"
                | "from"
                | "to"
                | "index"
                | "type"
        )
}

fn parse_args(raw: &str, line_no: usize) -> Result<ParsedArgs, String> {
    let mut args = ParsedArgs::default();
    for part in split_top_level(raw, line_no)? {
        let trimmed = part.trim();
        if let Some(eq) = find_top_level_equals(trimmed) {
            let left = &trimmed[..eq];
            if valid_named_key(left) {
                let key = left.trim().trim_start_matches('$').to_ascii_lowercase();
                let value =
                    unquote(&trimmed[eq + 1..]).map_err(|e| format!("Line {line_no}: {e}"))?;
                args.named.push((key, value));
                continue;
            }
        }
        if let Some(rest) = trimmed.strip_prefix('=') {
            args.positional
                .push(unquote(rest).map_err(|e| format!("Line {line_no}: {e}"))?);
        } else {
            args.positional
                .push(unquote(trimmed).map_err(|e| format!("Line {line_no}: {e}"))?);
        }
    }
    Ok(args)
}

fn parse_call(line: &str, line_no: usize) -> Result<(String, ParsedArgs), String> {
    let open = line
        .find('(')
        .ok_or_else(|| format!("Line {line_no}: expected a statement with parentheses"))?;
    let keyword = line[..open].trim();
    if keyword.is_empty()
        || !keyword
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '$'))
    {
        return Err(format!(
            "Line {line_no}: invalid statement name '{keyword}'"
        ));
    }
    let rest = line[open + 1..].trim_end();
    let inner = rest
        .strip_suffix(')')
        .ok_or_else(|| format!("Line {line_no}: missing closing ')'"))?;
    let args = parse_args(inner, line_no)?;
    Ok((keyword.to_string(), args))
}

fn valid_alias(alias: &str) -> bool {
    !alias.is_empty()
        && !alias
            .chars()
            .any(|ch| ch.is_whitespace() || matches!(ch, '{' | '}' | '(' | ')' | ',' | '"' | '\''))
}

fn boundary_keyword(keyword_lower: &str) -> Option<(&'static str, BoundaryAlign)> {
    match keyword_lower {
        "enterprise_boundary" => Some(("Enterprise", BoundaryAlign::Left)),
        "system_boundary" => Some(("System", BoundaryAlign::Left)),
        "container_boundary" => Some(("Container", BoundaryAlign::Left)),
        "boundary" => Some(("Boundary", BoundaryAlign::Left)),
        "deployment_node" => Some(("Deployment Node", BoundaryAlign::Left)),
        "deployment_node_l" => Some(("Deployment Node", BoundaryAlign::Left)),
        "deployment_node_r" => Some(("Deployment Node", BoundaryAlign::Right)),
        "node" => Some(("Node", BoundaryAlign::Left)),
        "node_l" => Some(("Node", BoundaryAlign::Left)),
        "node_r" => Some(("Node", BoundaryAlign::Right)),
        _ => None,
    }
}

struct RelKeyword {
    direction: &'static str,
    bidirectional: bool,
    backward: bool,
    indexed: bool,
}

fn relation_keyword(keyword_lower: &str) -> Option<RelKeyword> {
    let rel = |direction, bidirectional, backward| {
        Some(RelKeyword {
            direction,
            bidirectional,
            backward,
            indexed: false,
        })
    };
    match keyword_lower {
        "rel" => rel("", false, false),
        "rel_u" => rel("u", false, false),
        "rel_d" => rel("d", false, false),
        "rel_l" => rel("l", false, false),
        "rel_r" => rel("r", false, false),
        "rel_back" => rel("back", false, true),
        "birel" => rel("", true, false),
        "birel_u" => rel("u", true, false),
        "birel_d" => rel("d", true, false),
        "birel_l" => rel("l", true, false),
        "birel_r" => rel("r", true, false),
        "relindex" => Some(RelKeyword {
            direction: "",
            bidirectional: false,
            backward: false,
            indexed: true,
        }),
        _ => None,
    }
}

fn add_child(
    root_children: &mut Vec<Child>,
    boundaries: &mut [Boundary],
    stack: &[usize],
    child: Child,
) {
    if let Some(parent) = stack.last() {
        boundaries[*parent].children.push(child);
    } else {
        root_children.push(child);
    }
}

fn parse_relationship(
    keyword_lower: &str,
    info: RelKeyword,
    args: &ParsedArgs,
    kind: C4Kind,
    line_no: usize,
) -> Result<Relationship, String> {
    let indexed = info.indexed;
    let (index_pos, from_pos, to_pos, label_pos, tech_pos) = if indexed {
        (Some(0), 1, 2, 3, 4)
    } else {
        (None, 0, 1, 2, 3)
    };
    let from = args
        .named(&["from"])
        .or_else(|| args.positional(from_pos))
        .unwrap_or("")
        .trim()
        .to_string();
    let to = args
        .named(&["to"])
        .or_else(|| args.positional(to_pos))
        .unwrap_or("")
        .trim()
        .to_string();
    if from.is_empty() || to.is_empty() {
        return Err(format!(
            "Line {line_no}: relationship requires source and target"
        ));
    }
    let label_present = args.named(&["label"]).is_some() || args.positional(label_pos).is_some();
    if !label_present {
        return Err(format!(
            "Line {line_no}: relationship requires a label argument"
        ));
    }
    let label = args
        .named(&["label"])
        .or_else(|| args.positional(label_pos))
        .unwrap_or("")
        .trim()
        .to_string();
    let technology = args
        .named(&["techn", "technology"])
        .or_else(|| args.positional(tech_pos))
        .unwrap_or("")
        .trim()
        .to_string();
    if label.is_empty() && technology.is_empty() {
        return Err(format!(
            "Line {line_no}: relationship label cannot be empty"
        ));
    }
    let explicit_step = if indexed {
        let raw_index = args
            .named(&["index"])
            .or_else(|| index_pos.and_then(|pos| args.positional(pos)))
            .unwrap_or("")
            .trim();
        let index: u32 = raw_index
            .parse()
            .ok()
            .filter(|value| *value > 0 && *value <= 9999)
            .ok_or_else(|| format!("Line {line_no}: RelIndex requires a positive integer index"))?;
        Some(index)
    } else {
        None
    };
    let step = if kind == C4Kind::Dynamic {
        explicit_step
    } else {
        None
    };
    let (source, target) = if info.backward {
        (to.clone(), from.clone())
    } else {
        (from.clone(), to.clone())
    };
    Ok(Relationship {
        from,
        to,
        source,
        target,
        label,
        technology,
        keyword: keyword_lower.to_string(),
        direction: info.direction.to_string(),
        bidirectional: info.bidirectional,
        step,
    })
}

fn parse_boundary_into(
    keyword_lower: &str,
    args: &ParsedArgs,
    line_no: usize,
    diagram: &mut ParsedDiagram,
    declared: &mut HashSet<String>,
    stack: &mut Vec<usize>,
) -> Result<(), String> {
    let (default_type, align) = boundary_keyword(keyword_lower)
        .ok_or_else(|| format!("Line {line_no}: unsupported boundary type '{keyword_lower}'"))?;
    let alias = args
        .positional(0)
        .ok_or_else(|| format!("Line {line_no}: boundary requires an alias"))?
        .trim()
        .to_string();
    if !valid_alias(&alias) {
        return Err(format!("Line {line_no}: invalid boundary alias '{alias}'"));
    }
    let label = args
        .named(&["label"])
        .or_else(|| args.positional(1))
        .unwrap_or("")
        .trim()
        .to_string();
    if label.is_empty() {
        return Err(format!(
            "Line {line_no}: boundary '{alias}' requires a label"
        ));
    }
    let type_text = args
        .named(&["type"])
        .or_else(|| args.positional(2))
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(default_type)
        .to_string();
    let descr = args
        .named(&["descr", "description"])
        .or_else(|| args.positional(3))
        .unwrap_or("")
        .trim()
        .to_string();
    if diagram.boundaries.len() >= MAX_BOUNDARIES {
        return Err(format!(
            "Line {line_no}: C4 diagram supports at most {MAX_BOUNDARIES} boundaries"
        ));
    }
    if stack.len() >= MAX_BOUNDARY_DEPTH {
        return Err(format!(
            "Line {line_no}: boundary nesting exceeds {MAX_BOUNDARY_DEPTH} levels"
        ));
    }
    if !declared.insert(alias.clone()) {
        return Err(format!("Line {line_no}: duplicate alias '{alias}'"));
    }
    let boundary_index = diagram.boundaries.len();
    diagram.boundaries.push(Boundary {
        id: alias,
        label,
        type_text,
        descr,
        align,
        children: Vec::new(),
    });
    add_child(
        &mut diagram.root_children,
        &mut diagram.boundaries,
        stack,
        Child::Boundary(boundary_index),
    );
    stack.push(boundary_index);
    Ok(())
}

fn parse(source: &str) -> Result<ParsedDiagram, String> {
    if source.len() > MAX_INPUT_BYTES {
        return Err("C4 diagram exceeds the 64 KiB input limit".into());
    }
    let mut diagram = ParsedDiagram {
        kind: C4Kind::Context,
        title: None,
        leaves: Vec::new(),
        boundaries: Vec::new(),
        root_children: Vec::new(),
        relationships: Vec::new(),
    };
    let mut stack: Vec<usize> = Vec::new();
    let mut declared: HashSet<String> = HashSet::new();
    let mut header_seen = false;

    for (index, raw_line) in source.lines().enumerate() {
        let line_no = index + 1;
        let cleaned = strip_comment(raw_line).trim();
        if cleaned.is_empty() {
            continue;
        }
        if !header_seen {
            let Some(kind) = C4Kind::parse(cleaned) else {
                return Err(format!("Line {line_no}: expected a C4 diagram header"));
            };
            diagram.kind = kind;
            header_seen = true;
            continue;
        }
        let line = cleaned.trim_end_matches(';').trim();
        if line.is_empty() {
            continue;
        }
        if line == "}" {
            if stack.pop().is_none() {
                return Err(format!("Line {line_no}: unexpected closing brace"));
            }
            continue;
        }
        if let Some(declaration) = line.strip_suffix('{') {
            let declaration = declaration.trim();
            let (keyword, args) = parse_call(declaration, line_no)?;
            let keyword_lower = keyword.to_ascii_lowercase();
            parse_boundary_into(
                &keyword_lower,
                &args,
                line_no,
                &mut diagram,
                &mut declared,
                &mut stack,
            )?;
            continue;
        }
        if line.contains('{') {
            return Err(format!(
                "Line {line_no}: opening brace must end the declaration line"
            ));
        }
        if line.starts_with('}') {
            return Err(format!(
                "Line {line_no}: unexpected text after closing brace"
            ));
        }
        let first_word = line.split_whitespace().next().unwrap_or("");
        if first_word.eq_ignore_ascii_case("title") {
            let rest = line[first_word.len()..].trim();
            if rest.is_empty() {
                return Err(format!("Line {line_no}: title cannot be empty"));
            }
            let title = unquote(rest).map_err(|e| format!("Line {line_no}: {e}"))?;
            if title.trim().is_empty() {
                return Err(format!("Line {line_no}: title cannot be empty"));
            }
            diagram.title = Some(title);
            continue;
        }
        let (keyword, args) = parse_call(line, line_no)?;
        let keyword_lower = keyword.to_ascii_lowercase();
        if matches!(
            keyword_lower.as_str(),
            "updatelayoutconfig" | "updateelementstyle" | "updaterelstyle"
        ) {
            continue;
        }
        if let Some(kind) = LeafKind::parse(&keyword_lower) {
            if diagram.leaves.len() >= MAX_LEAVES {
                return Err(format!(
                    "Line {line_no}: C4 diagram supports at most {MAX_LEAVES} elements"
                ));
            }
            let alias = args
                .named(&["alias"])
                .or_else(|| args.positional(0))
                .unwrap_or("")
                .trim()
                .to_string();
            if !valid_alias(&alias) {
                return Err(format!("Line {line_no}: invalid element alias '{alias}'"));
            }
            if !declared.insert(alias.clone()) {
                return Err(format!("Line {line_no}: duplicate alias '{alias}'"));
            }
            let label = args
                .named(&["label"])
                .or_else(|| args.positional(1))
                .unwrap_or("")
                .trim()
                .to_string();
            if label.is_empty() {
                return Err(format!(
                    "Line {line_no}: element '{alias}' requires a label"
                ));
            }
            let (mut technology, mut descr) = match kind.base {
                BaseKind::Person | BaseKind::System => (
                    String::new(),
                    args.positional(2).unwrap_or("").trim().to_string(),
                ),
                BaseKind::Container | BaseKind::Component => (
                    args.positional(2).unwrap_or("").trim().to_string(),
                    args.positional(3).unwrap_or("").trim().to_string(),
                ),
            };
            if let Some(value) = args.named(&["techn", "technology"]) {
                technology = value.trim().to_string();
            }
            if let Some(value) = args.named(&["descr", "description"]) {
                descr = value.trim().to_string();
            }
            let leaf_index = diagram.leaves.len();
            diagram.leaves.push(Leaf {
                id: alias,
                label,
                technology,
                descr,
                kind,
            });
            add_child(
                &mut diagram.root_children,
                &mut diagram.boundaries,
                &stack,
                Child::Node(leaf_index),
            );
            continue;
        }
        if boundary_keyword(&keyword_lower).is_some() {
            return Err(format!(
                "Line {line_no}: boundary declaration '{keyword}' must end with '{{'"
            ));
        }
        if let Some(info) = relation_keyword(&keyword_lower) {
            if diagram.relationships.len() >= MAX_RELATIONSHIPS {
                return Err(format!(
                    "Line {line_no}: C4 diagram supports at most {MAX_RELATIONSHIPS} relationships"
                ));
            }
            let relationship =
                parse_relationship(&keyword_lower, info, &args, diagram.kind, line_no)?;
            diagram.relationships.push(relationship);
            continue;
        }
        return Err(format!("Line {line_no}: unsupported C4 syntax '{keyword}'"));
    }

    if !header_seen {
        return Err("Expected a C4 diagram header".into());
    }
    if let Some(open) = stack.last() {
        return Err(format!(
            "Unclosed boundary '{}'",
            diagram.boundaries[*open].id
        ));
    }
    if diagram.leaves.is_empty() && diagram.boundaries.is_empty() {
        return Err("C4 diagram is empty".into());
    }
    for relationship in &diagram.relationships {
        if !declared.contains(&relationship.source) {
            return Err(format!(
                "Relationship references unknown element '{}'",
                relationship.source
            ));
        }
        if !declared.contains(&relationship.target) {
            return Err(format!(
                "Relationship references unknown element '{}'",
                relationship.target
            ));
        }
    }
    if diagram.kind == C4Kind::Dynamic {
        let mut used: HashSet<u32> = diagram
            .relationships
            .iter()
            .filter_map(|relationship| relationship.step)
            .collect();
        let mut next = 1_u32;
        for relationship in &mut diagram.relationships {
            if relationship.step.is_some() {
                continue;
            }
            while used.contains(&next) {
                next += 1;
            }
            relationship.step = Some(next);
            used.insert(next);
            next += 1;
        }
    }
    Ok(diagram)
}

#[derive(Clone, Debug)]
struct CardLayout {
    width: f64,
    height: f64,
    kind: LeafKind,
    header_lines: Vec<String>,
    title_lines: Vec<String>,
    descr_lines: Vec<String>,
}

fn card_layout(leaf: &Leaf) -> CardLayout {
    let kind = leaf.kind;
    let header_text = if leaf.technology.trim().is_empty() {
        format!("[{}]", kind.kind_label())
    } else {
        format!("[{}: {}]", kind.kind_label(), leaf.technology.trim())
    };
    let header_lines = wrap_text(&header_text, MAX_TEXT_WIDTH, HEADER_SIZE, HEADER_WEIGHT);
    let title_lines = wrap_text(&leaf.label, MAX_TEXT_WIDTH, TITLE_SIZE, TITLE_WEIGHT);
    let descr_lines = if leaf.descr.trim().is_empty() {
        Vec::new()
    } else {
        wrap_text(&leaf.descr, MAX_TEXT_WIDTH, DESCR_SIZE, 400)
    };
    let extra_left = if kind.base == BaseKind::Person {
        PERSON_ICON_SPACE
    } else {
        0.0
    };
    let extra_right = if kind.queue { QUEUE_EXTRA_RIGHT } else { 0.0 };
    let mut content_width = 0.0_f64;
    for line in &header_lines {
        content_width = content_width.max(measure_text_width(line, HEADER_SIZE, HEADER_WEIGHT));
    }
    for line in &title_lines {
        content_width = content_width.max(measure_text_width(line, TITLE_SIZE, TITLE_WEIGHT));
    }
    for line in &descr_lines {
        content_width = content_width.max(measure_text_width(line, DESCR_SIZE, 400));
    }
    let min_width = if kind.base == BaseKind::Person {
        PERSON_MIN_WIDTH
    } else {
        MIN_CARD_WIDTH
    };
    let min_content = (min_width - 2.0 * CARD_PAD_X - extra_left - extra_right).max(20.0);
    let content_width = content_width.max(min_content);
    let width = content_width + 2.0 * CARD_PAD_X + extra_left + extra_right;

    let db_extra = if kind.db { DB_EXTRA_TOP } else { 0.0 };
    let mut height = CARD_PAD_TOP
        + db_extra
        + header_lines.len() as f64 * HEADER_LINE
        + 4.0
        + title_lines.len() as f64 * TITLE_LINE;
    if !descr_lines.is_empty() {
        height += 4.0 + descr_lines.len() as f64 * DESCR_LINE;
    }
    height += CARD_PAD_BOTTOM;
    if kind.base == BaseKind::Person {
        height = height.max(68.0);
    } else {
        height = height.max(56.0);
    }
    CardLayout {
        width,
        height,
        kind,
        header_lines,
        title_lines,
        descr_lines,
    }
}

fn title_lines(title: Option<&str>) -> Vec<String> {
    match title {
        Some(text) => wrap_text(text, 520.0, TITLE_BANNER_SIZE, TITLE_BANNER_WEIGHT),
        None => Vec::new(),
    }
}

fn unique_root_id(ids: &[&str]) -> String {
    let mut root = String::from("root");
    while ids.iter().any(|id| *id == root) {
        root.push('_');
    }
    root
}

fn boundary_layout_options() -> Value {
    json!({
        "elk.algorithm": "layered",
        "elk.direction": "RIGHT",
        "elk.edgeRouting": "ORTHOGONAL",
        "elk.padding": "[top=56,left=28,bottom=28,right=28]",
        "elk.spacing.nodeNode": "36",
        "elk.layered.spacing.nodeNodeBetweenLayers": "64",
        "elk.spacing.edgeEdge": "14",
        "elk.layered.spacing.edgeEdgeBetweenLayers": "14",
        "elk.layered.spacing.edgeNodeBetweenLayers": "20",
        "elk.layered.nodePlacement.bk.fixedAlignment": "BALANCED",
        "elk.contentAlignment": "H_CENTER V_CENTER"
    })
}

fn leaf_json(leaf: &Leaf, layout: &CardLayout) -> Value {
    json!({
        "id": leaf.id,
        "width": layout.width,
        "height": layout.height
    })
}

fn boundary_json(index: usize, diagram: &ParsedDiagram, layouts: &[CardLayout]) -> Value {
    let boundary = &diagram.boundaries[index];
    let children: Vec<Value> = boundary
        .children
        .iter()
        .map(|child| match child {
            Child::Node(node) => leaf_json(&diagram.leaves[*node], &layouts[*node]),
            Child::Boundary(nested) => boundary_json(*nested, diagram, layouts),
        })
        .collect();
    let empty = children.is_empty();
    let mut node = json!({
        "id": boundary.id,
        "layoutOptions": boundary_layout_options(),
        "children": children
    });
    if empty {
        let width = (measure_text_width(&boundary.label, 11.0, 600) + 56.0).max(140.0);
        node["width"] = json!(width);
        node["height"] = json!(76.0);
    }
    node
}

fn edge_label_text(relationship: &Relationship) -> String {
    let label = relationship.label.trim();
    let techn = relationship.technology.trim();
    if techn.is_empty() {
        label.to_string()
    } else if label.is_empty() {
        format!("[{techn}]")
    } else {
        format!("{label} [{techn}]")
    }
}

fn elk_input(
    diagram: &ParsedDiagram,
    layouts: &[CardLayout],
    padding: f64,
    title_height: f64,
) -> Value {
    let mut ids: Vec<&str> = diagram.leaves.iter().map(|leaf| leaf.id.as_str()).collect();
    ids.extend(
        diagram
            .boundaries
            .iter()
            .map(|boundary| boundary.id.as_str()),
    );
    let root_id = unique_root_id(&ids);
    let children: Vec<Value> = diagram
        .root_children
        .iter()
        .map(|child| match child {
            Child::Node(node) => leaf_json(&diagram.leaves[*node], &layouts[*node]),
            Child::Boundary(boundary) => boundary_json(*boundary, diagram, layouts),
        })
        .collect();
    let edges: Vec<Value> = diagram
        .relationships
        .iter()
        .enumerate()
        .map(|(index, relationship)| {
            let text = edge_label_text(relationship);
            let label_width = measure_text_width(&text, EDGE_FONT_SIZE, EDGE_FONT_WEIGHT) + 36.0;
            json!({
                "id": format!("e{index}"),
                "sources": [relationship.source],
                "targets": [relationship.target],
                "labels": [{
                    "text": text,
                    "width": label_width,
                    "height": 21.0
                }]
            })
        })
        .collect();
    let top_padding = padding
        + if title_height > 0.0 {
            title_height + 12.0
        } else {
            0.0
        };
    json!({
        "id": root_id,
        "layoutOptions": {
            "elk.algorithm": "layered",
            "elk.direction": "RIGHT",
            "elk.edgeRouting": "ORTHOGONAL",
            "elk.edgeLabels.placement": "CENTER",
            "elk.hierarchyHandling": "INCLUDE_CHILDREN",
            "elk.spacing.nodeNode": "48",
            "elk.layered.spacing.nodeNodeBetweenLayers": "96",
            "elk.spacing.edgeEdge": "14",
            "elk.layered.spacing.edgeEdgeBetweenLayers": "14",
            "elk.layered.spacing.edgeNodeBetweenLayers": "22",
            "elk.layered.nodePlacement.bk.fixedAlignment": "BALANCED",
            "elk.layered.considerModelOrder.strategy": "NODES_AND_EDGES",
            "elk.contentAlignment": "H_CENTER V_CENTER",
            "elk.padding": format!(
                "[top={top_padding},left={padding},bottom={padding},right={padding}]"
            )
        },
        "children": children,
        "edges": edges
    })
}

fn number(value: &Value, key: &str) -> Result<f64, String> {
    value[key]
        .as_f64()
        .filter(|n| n.is_finite())
        .ok_or_else(|| format!("Missing finite layout value {key}"))
}

#[derive(Clone)]
struct Rect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

fn collect_geometry(
    value: &Value,
    parent_x: f64,
    parent_y: f64,
    geometry: &mut HashMap<String, Rect>,
    offsets: &mut HashMap<String, Point>,
) {
    let x = parent_x + number(value, "x").unwrap_or(0.0);
    let y = parent_y + number(value, "y").unwrap_or(0.0);
    if let Some(id) = value["id"].as_str() {
        geometry.insert(
            id.to_string(),
            Rect {
                x,
                y,
                width: number(value, "width").unwrap_or(0.0),
                height: number(value, "height").unwrap_or(0.0),
            },
        );
        offsets.insert(id.to_string(), Point { x, y });
    }
    if let Some(children) = value["children"].as_array() {
        for child in children {
            collect_geometry(child, x, y, geometry, offsets);
        }
    }
}

fn section_points(section: &Value, origin: Point) -> Result<Vec<Point>, String> {
    let start = &section["startPoint"];
    let end = &section["endPoint"];
    let mut points = vec![Point {
        x: number(start, "x")? + origin.x,
        y: number(start, "y")? + origin.y,
    }];
    if let Some(bends) = section["bendPoints"].as_array() {
        for bend in bends {
            points.push(Point {
                x: number(bend, "x")? + origin.x,
                y: number(bend, "y")? + origin.y,
            });
        }
    }
    points.push(Point {
        x: number(end, "x")? + origin.x,
        y: number(end, "y")? + origin.y,
    });
    Ok(points)
}

fn collect_edges(
    value: &Value,
    parent_x: f64,
    parent_y: f64,
    offsets: &HashMap<String, Point>,
    routes: &mut [Option<Vec<Point>>],
) -> Result<(), String> {
    let x = parent_x + number(value, "x").unwrap_or(0.0);
    let y = parent_y + number(value, "y").unwrap_or(0.0);
    if let Some(edges) = value["edges"].as_array() {
        for edge in edges {
            let id = edge["id"]
                .as_str()
                .ok_or("ELK returned an edge without an ID")?;
            let index = id
                .strip_prefix('e')
                .and_then(|rest| rest.split('_').next())
                .and_then(|rest| rest.parse::<usize>().ok())
                .ok_or_else(|| format!("ELK returned invalid edge ID '{id}'"))?;
            if index >= routes.len() {
                return Err(format!("ELK returned unknown edge ID '{id}'"));
            }
            let origin = edge["container"]
                .as_str()
                .and_then(|container| offsets.get(container))
                .copied()
                .unwrap_or(Point { x, y });
            let mut route: Vec<Point> = Vec::new();
            if let Some(sections) = edge["sections"].as_array() {
                for section in sections {
                    let part = section_points(section, origin)?;
                    if let Some(last) = route.last() {
                        if let Some(first) = part.first()
                            && (last.x - first.x).abs() < 1e-6
                            && (last.y - first.y).abs() < 1e-6
                        {
                            route.extend(part.into_iter().skip(1));
                        } else {
                            route.extend(part);
                        }
                    } else {
                        route.extend(part);
                    }
                }
            }
            if route.len() >= 2 {
                routes[index] = Some(route);
            }
        }
    }
    if let Some(children) = value["children"].as_array() {
        for child in children {
            collect_edges(child, x, y, offsets, routes)?;
        }
    }
    Ok(())
}

struct C4Layout {
    width: f64,
    height: f64,
    node_rects: Vec<Rect>,
    boundary_rects: Vec<Rect>,
    routes: Vec<Vec<Point>>,
}

fn layout_diagram(
    diagram: &ParsedDiagram,
    layouts: &[CardLayout],
    padding: f64,
) -> Result<C4Layout, String> {
    let title_lines = title_lines(diagram.title.as_deref());
    let title_height = title_lines.len() as f64 * TITLE_BANNER_LINE;
    let input = elk_input(diagram, layouts, padding, title_height);
    let raw = crate::elk::layout_value(input)?;
    let mut width = number(&raw, "width")?;
    let mut height = number(&raw, "height")?;
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return Err("C4 diagram layout produced an invalid size".into());
    }
    let mut geometry = HashMap::new();
    let mut offsets = HashMap::new();
    collect_geometry(&raw, 0.0, 0.0, &mut geometry, &mut offsets);

    let mut boundary_rects = Vec::with_capacity(diagram.boundaries.len());
    for boundary in &diagram.boundaries {
        let rect = geometry
            .get(&boundary.id)
            .cloned()
            .ok_or_else(|| format!("Missing layout for boundary '{}'", boundary.id))?;
        boundary_rects.push(rect);
    }
    let mut node_rects = Vec::with_capacity(diagram.leaves.len());
    for leaf in &diagram.leaves {
        let rect = geometry
            .get(&leaf.id)
            .cloned()
            .ok_or_else(|| format!("Missing layout for element '{}'", leaf.id))?;
        node_rects.push(rect);
    }

    let mut routes: Vec<Option<Vec<Point>>> = vec![None; diagram.relationships.len()];
    collect_edges(&raw, 0.0, 0.0, &offsets, &mut routes)?;
    let mut resolved = Vec::with_capacity(routes.len());
    for (index, route) in routes.into_iter().enumerate() {
        let relationship = &diagram.relationships[index];
        let route = route.ok_or_else(|| {
            format!(
                "Missing layout route for relationship {} -> {}",
                relationship.from, relationship.to
            )
        })?;
        resolved.push(route);
    }

    for rect in node_rects.iter().chain(boundary_rects.iter()) {
        width = width.max(rect.x + rect.width + padding);
        height = height.max(rect.y + rect.height + padding);
    }

    if !title_lines.is_empty() {
        let title_width = title_lines
            .iter()
            .map(|line| measure_text_width(line, TITLE_BANNER_SIZE, TITLE_BANNER_WEIGHT))
            .fold(0.0_f64, f64::max);
        let needed = title_width + 2.0 * padding + 8.0;
        if needed > width {
            let shift = (needed - width) / 2.0;
            width = needed;
            for rect in node_rects.iter_mut().chain(boundary_rects.iter_mut()) {
                rect.x += shift;
            }
            for route in &mut resolved {
                for point in route {
                    point.x += shift;
                }
            }
        }
    }

    Ok(C4Layout {
        width: width.ceil(),
        height: height.ceil(),
        node_rects,
        boundary_rects,
        routes: resolved,
    })
}

fn root_svg(width: f64, height: f64, options: &RenderOptions, p: &Palette) -> String {
    let mut out = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" class="c4-diagram" width="{width}" height="{height}" viewBox="0 0 {width} {height}" font-family="{}, system-ui, sans-serif">"#,
        escape(&options.font)
    );
    if !options.transparent {
        write!(out, r#"<rect width="100%" height="100%" fill="{}"/>"#, p.bg).unwrap();
    }
    out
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

fn point_along(points: &[Point], distance: f64) -> Point {
    if points.is_empty() {
        return Point { x: 0.0, y: 0.0 };
    }
    if points.len() == 1 {
        return points[0];
    }
    let mut remaining = distance.max(0.0);
    for pair in points.windows(2) {
        let dx = pair[1].x - pair[0].x;
        let dy = pair[1].y - pair[0].y;
        let length = dx.hypot(dy);
        if length <= 1e-9 {
            continue;
        }
        if remaining <= length {
            let t = remaining / length;
            return Point {
                x: pair[0].x + dx * t,
                y: pair[0].y + dy * t,
            };
        }
        remaining -= length;
    }
    *points.last().unwrap()
}

fn render_boundary(
    out: &mut String,
    boundary: &Boundary,
    rect: &Rect,
    p: &Palette,
) -> Result<(), String> {
    let fill = mix(&p.bg, &p.text, 0.018)?;
    let stroke = mix(&p.bg, &p.text_muted, 0.62)?;
    let (x, y, w, h) = (rect.x, rect.y, rect.width, rect.height);
    write!(
        out,
        r#"<g class="c4-boundary" data-id="{}" data-type="{}"><title>{} [{}]</title>"#,
        escape(&boundary.id),
        escape(&boundary.type_text),
        escape(&boundary.label),
        escape(&boundary.type_text)
    )
    .unwrap();
    if !boundary.descr.is_empty() {
        write!(out, "<title>{}</title>", escape(&boundary.descr)).unwrap();
    }
    write!(
        out,
        r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="10" ry="10" fill="{fill}" stroke="{stroke}" stroke-width="1.2" stroke-dasharray="7 4"/>"#
    )
    .unwrap();
    let header = format!("{} [{}]", boundary.label, boundary.type_text);
    let (text_x, anchor) = match boundary.align {
        BoundaryAlign::Right => (x + w - 14.0, "end"),
        BoundaryAlign::Left => (x + 14.0, "start"),
    };
    out.push_str(&plain_text(
        &header,
        text_x,
        y + 19.0,
        11.0,
        600,
        &p.secondary,
        anchor,
    ));
    out.push_str("</g>");
    Ok(())
}

fn render_leaf(
    out: &mut String,
    leaf: &Leaf,
    layout: &CardLayout,
    rect: &Rect,
    p: &Palette,
) -> Result<(), String> {
    let kind = layout.kind;
    let accent = series_color(kind.accent_index(), &p.arrow, &p.bg)?;
    let fill = if kind.external {
        mix(&p.bg, &p.text, 0.045)?
    } else {
        mix(&p.bg, &accent, 0.12)?
    };
    let stroke = if kind.external {
        mix(&p.bg, &accent, 0.42)?
    } else {
        mix(&p.bg, &accent, 0.62)?
    };
    let dash = if kind.external {
        r#" stroke-dasharray="6 4""#
    } else {
        ""
    };
    let (x, y, w, h) = (rect.x, rect.y, rect.width, rect.height);
    write!(
        out,
        r#"<g class="c4-node" data-id="{}" data-kind="{}" data-external="{}"><title>{} — {}</title>"#,
        escape(&leaf.id),
        escape(&kind.data_kind()),
        if kind.external { "true" } else { "false" },
        escape(&leaf.label),
        escape(&kind.kind_label())
    )
    .unwrap();

    if kind.db {
        let cap_fill = mix(&p.bg, &accent, 0.22)?;
        let body = format!(
            "M {x},{} L {x},{} C {x},{} {},{} {},{} C {},{} {},{:.3} {},{} L {},{} Z",
            y + 12.0,
            y + h - 12.0,
            y + h - 4.0,
            x + w * 0.22,
            y + h,
            x + w / 2.0,
            y + h,
            x + w * 0.78,
            y + h,
            x + w,
            y + h - 4.0,
            x + w,
            y + h - 12.0,
            x + w,
            y + 12.0
        );
        write!(
            out,
            r#"<path class="c4-card c4-db-body" d="{body}" fill="{fill}" stroke="{stroke}" stroke-width="1.2"{dash}/>"#
        )
        .unwrap();
        write!(
            out,
            r#"<ellipse class="c4-db-cap" cx="{}" cy="{}" rx="{}" ry="9" fill="{cap_fill}" stroke="{stroke}" stroke-width="1.2"{dash}/>"#,
            x + w / 2.0,
            y + 12.0,
            w / 2.0
        )
        .unwrap();
    } else {
        let radius = if kind.queue {
            (h / 2.0).min(20.0)
        } else {
            match kind.base {
                BaseKind::Person => 12.0,
                BaseKind::System => 10.0,
                BaseKind::Container => 8.0,
                BaseKind::Component => 6.0,
            }
        };
        let stroke_width = if kind.base == BaseKind::Container {
            "1.5"
        } else {
            "1.2"
        };
        write!(
            out,
            r#"<rect class="c4-card" x="{x}" y="{y}" width="{w}" height="{h}" rx="{radius}" ry="{radius}" fill="{fill}" stroke="{stroke}" stroke-width="{stroke_width}"{dash}/>"#
        )
        .unwrap();
    }

    if kind.queue {
        let bar_fill = accent.clone();
        let start_y = y + h / 2.0 - 7.0;
        for offset in [0.0, 5.0, 10.0] {
            write!(
                out,
                r#"<rect x="{}" y="{}" width="7" height="2.4" rx="1.2" ry="1.2" fill="{bar_fill}"/>"#,
                x + w - 17.0,
                start_y + offset
            )
            .unwrap();
        }
    }

    if kind.base == BaseKind::Person {
        let center_x = x + CARD_PAD_X + 12.0;
        let center_y = y + h / 2.0 - 8.0;
        let icon_fill = mix(&p.bg, &accent, 0.82)?;
        write!(
            out,
            r#"<circle class="c4-person-head" cx="{center_x}" cy="{center_y}" r="5.5" fill="{icon_fill}"/>"#
        )
        .unwrap();
        let body = format!(
            "M {},{} C {},{} {},{} {},{} C {},{} {},{} {},{} Z",
            center_x - 10.0,
            center_y + 22.0,
            center_x - 10.0,
            center_y + 13.0,
            center_x - 5.0,
            center_y + 10.0,
            center_x,
            center_y + 10.0,
            center_x + 5.0,
            center_y + 10.0,
            center_x + 10.0,
            center_y + 13.0,
            center_x + 10.0,
            center_y + 22.0
        );
        write!(
            out,
            r#"<path class="c4-person-body" d="{body}" fill="{icon_fill}"/>"#
        )
        .unwrap();
    }

    let extra_left = if kind.base == BaseKind::Person {
        PERSON_ICON_SPACE
    } else {
        0.0
    };
    let content_x = x + CARD_PAD_X + extra_left;
    let mut cursor = y + CARD_PAD_TOP + if kind.db { DB_EXTRA_TOP } else { 0.0 };
    let header_height = layout.header_lines.len() as f64 * HEADER_LINE;
    out.push_str(&plain_text(
        &layout.header_lines.join("\n"),
        content_x,
        cursor + header_height / 2.0,
        HEADER_SIZE,
        HEADER_WEIGHT,
        &p.secondary,
        "start",
    ));
    cursor += header_height + 4.0;

    let title_height = layout.title_lines.len() as f64 * TITLE_LINE;
    out.push_str(&plain_text(
        &layout.title_lines.join("\n"),
        content_x,
        cursor + title_height / 2.0,
        TITLE_SIZE,
        TITLE_WEIGHT,
        &p.text,
        "start",
    ));
    cursor += title_height;

    if !layout.descr_lines.is_empty() {
        cursor += 4.0;
        let descr_height = layout.descr_lines.len() as f64 * DESCR_LINE;
        out.push_str(&plain_text(
            &layout.descr_lines.join("\n"),
            content_x,
            cursor + descr_height / 2.0,
            DESCR_SIZE,
            400,
            &p.secondary,
            "start",
        ));
    }

    out.push_str("</g>");
    Ok(())
}

/// Parse and render any of the five C4 diagram families to static SVG.
pub fn render(source: &str, options: &RenderOptions) -> Result<String, String> {
    if !options.padding.is_finite() || !(0.0..=10_000.0).contains(&options.padding) {
        return Err("Spacing must be finite and between 0 and 10000 pixels".into());
    }
    let diagram = parse(source)?;
    let layouts: Vec<CardLayout> = diagram.leaves.iter().map(card_layout).collect();
    let lay = layout_diagram(&diagram, &layouts, options.padding)?;
    let p = theme::resolve(&options.colors)?;
    let mut out = root_svg(lay.width, lay.height, options, &p);

    let title_lines = title_lines(diagram.title.as_deref());
    if !title_lines.is_empty() {
        let title_height = title_lines.len() as f64 * TITLE_BANNER_LINE;
        out.push_str(&plain_text(
            &title_lines.join("\n"),
            lay.width / 2.0,
            options.padding + title_height / 2.0,
            TITLE_BANNER_SIZE,
            TITLE_BANNER_WEIGHT,
            &p.text,
            "middle",
        ));
    }

    write!(
        out,
        r#"<defs><marker id="c4-arrow" markerWidth="10" markerHeight="8" refX="9" refY="4" orient="auto-start-reverse"><path d="M0,0 L10,4 L0,8 z" fill="{}"/></marker></defs>"#,
        p.arrow
    )
    .unwrap();

    for (boundary, rect) in diagram.boundaries.iter().zip(&lay.boundary_rects) {
        render_boundary(&mut out, boundary, rect, &p)?;
    }

    let edge_stroke = mix(&p.bg, &p.arrow, 0.82)?;
    for (index, relationship) in diagram.relationships.iter().enumerate() {
        let points = &lay.routes[index];
        let path = rounded_polyline_path(points, 8.0);
        let mut markers = String::new();
        if relationship.bidirectional {
            markers.push_str(r#" marker-start="url(#c4-arrow)""#);
        }
        markers.push_str(r#" marker-end="url(#c4-arrow)""#);
        let step_attr = relationship
            .step
            .map(|step| format!(r#" data-step="{step}""#))
            .unwrap_or_default();
        write!(
            out,
            r#"<g class="c4-relationship" data-from="{}" data-to="{}" data-rel="{}" data-direction="{}"{step_attr}><path class="c4-edge" d="{path}" fill="none" stroke="{edge_stroke}" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"{markers}/>"#,
            escape(&relationship.from),
            escape(&relationship.to),
            escape(&relationship.keyword),
            escape(&relationship.direction)
        )
        .unwrap();
        if let Some(step) = relationship.step {
            let badge = point_along(points, 18.0);
            let text_color = readable_on(&p.arrow, &p)?;
            write!(
                out,
                r#"<circle class="c4-step-badge" cx="{}" cy="{}" r="9" fill="{}" stroke="{}" stroke-width="1.5"/>"#,
                badge.x, badge.y, p.arrow, p.bg
            )
            .unwrap();
            out.push_str(&plain_text(
                &step.to_string(),
                badge.x,
                badge.y,
                9.5,
                700,
                &text_color,
                "middle",
            ));
        }
        out.push_str("</g>");
    }

    for ((leaf, layout), rect) in diagram.leaves.iter().zip(&layouts).zip(&lay.node_rects) {
        render_leaf(&mut out, leaf, layout, rect, &p)?;
    }

    for (index, relationship) in diagram.relationships.iter().enumerate() {
        let text = edge_label_text(relationship);
        if text.is_empty() {
            continue;
        }
        let mid = midpoint(&lay.routes[index]);
        let width = measure_text_width(&text, EDGE_FONT_SIZE, EDGE_FONT_WEIGHT) + 36.0;
        let pill_fill = mix(&p.bg, &p.arrow, 0.055)?;
        let height = 21.0;
        let radius = height / 2.0;
        write!(
            out,
            r#"<g class="c4-relationship-label" data-from="{}" data-to="{}"><rect x="{}" y="{}" width="{width}" height="{height}" rx="{radius}" ry="{radius}" fill="{pill_fill}" stroke="{}" stroke-width="1"/>"#,
            escape(&relationship.from),
            escape(&relationship.to),
            mid.x - width / 2.0,
            mid.y - height / 2.0,
            p.inner_stroke
        )
        .unwrap();
        out.push_str(&plain_text(
            &text,
            mid.x,
            mid.y,
            EDGE_FONT_SIZE,
            EDGE_FONT_WEIGHT,
            &p.secondary,
            "middle",
        ));
        out.push_str("</g>");
    }

    out.push_str("</svg>");
    Ok(out)
}
