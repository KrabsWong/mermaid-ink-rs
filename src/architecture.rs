//! Native Mermaid `architecture-beta` / `architecture` diagram renderer.
use crate::{
    RenderOptions,
    metrics::{measure_text_width, wrap_text},
    render::{escape, plain_text, rounded_polyline_path},
    theme::{self, Palette},
    types::Point,
    xychart::{mix, series_color},
};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    fmt::Write,
};

const MAX_INPUT_BYTES: usize = 65_536;
const MAX_GROUPS: usize = 64;
const MAX_NODES: usize = 200;
const MAX_EDGES: usize = 300;
const MAX_GROUP_DEPTH: usize = 16;

const LABEL_SIZE: f64 = 12.5;
const LABEL_WEIGHT: u16 = 500;
const LABEL_LINE_HEIGHT: f64 = LABEL_SIZE * 1.3;
const MAX_LABEL_WIDTH: f64 = 150.0;
const ICON_SIZE: f64 = 20.0;
const CARD_PAD_X: f64 = 12.0;
const CARD_PAD_Y: f64 = 8.0;
const ICON_GAP: f64 = 8.0;
const MIN_CARD_WIDTH: f64 = 96.0;
const MIN_CARD_HEIGHT: f64 = 44.0;
const JUNCTION_SIZE: f64 = 16.0;
const GROUP_HEADER_HEIGHT: f64 = 28.0;
const GROUP_PAD_X: f64 = 20.0;
const GROUP_PAD_TOP: f64 = 8.0;
const GROUP_PAD_BOTTOM: f64 = 18.0;
const GROUP_GUTTER: f64 = 36.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

impl Side {
    fn parse(ch: char) -> Option<Self> {
        match ch.to_ascii_uppercase() {
            'L' => Some(Self::Left),
            'R' => Some(Self::Right),
            'T' => Some(Self::Top),
            'B' => Some(Self::Bottom),
            _ => None,
        }
    }

    fn letter(self) -> &'static str {
        match self {
            Self::Left => "L",
            Self::Right => "R",
            Self::Top => "T",
            Self::Bottom => "B",
        }
    }

    fn horizontal(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EdgeOp {
    Line,
    Forward,
    Backward,
    Both,
}

impl EdgeOp {
    fn parse(text: &str) -> Option<Self> {
        match text {
            "--" => Some(Self::Line),
            "-->" => Some(Self::Forward),
            "<--" => Some(Self::Backward),
            "<-->" => Some(Self::Both),
            _ => None,
        }
    }

    fn arrow_start(self) -> bool {
        matches!(self, Self::Backward | Self::Both)
    }

    fn arrow_end(self) -> bool {
        matches!(self, Self::Forward | Self::Both)
    }
}

#[derive(Clone, Debug)]
struct Group {
    id: String,
    icon: String,
    label: String,
    parent_id: Option<String>,
    parent: Option<usize>,
    depth: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NodeKind {
    Service,
    Junction,
}

#[derive(Clone, Debug)]
struct Node {
    id: String,
    label: String,
    icon: Option<String>,
    parent_id: Option<String>,
    parent: Option<usize>,
    kind: NodeKind,
}

#[derive(Clone, Debug)]
struct RawEdge {
    from: (String, Option<String>, Side),
    to: (String, Option<String>, Side),
    op: EdgeOp,
}

#[derive(Clone, Debug)]
struct Edge {
    from: usize,
    to: usize,
    from_side: Side,
    to_side: Side,
    op: EdgeOp,
}

struct Diagram {
    groups: Vec<Group>,
    nodes: Vec<Node>,
    edges: Vec<Edge>,
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && !id.starts_with('-')
        && id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-'))
}

fn valid_icon_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.'))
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

fn find_closing_bracket(text: &str, line_no: usize) -> Result<usize, String> {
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
        } else if ch == ']' {
            return Ok(index);
        }
    }
    Err(format!("Line {line_no}: unterminated label (missing ']')"))
}

fn parse_label(raw: &str, line_no: usize) -> Result<String, String> {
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

fn parse_parent(rest: &str, line_no: usize) -> Result<Option<String>, String> {
    let rest = rest.trim();
    if rest.is_empty() {
        return Ok(None);
    }
    let parts: Vec<&str> = rest.split_whitespace().collect();
    if parts.len() != 2 || !parts[0].eq_ignore_ascii_case("in") {
        return Err(format!("Line {line_no}: expected optional 'in <group>'"));
    }
    if !valid_id(parts[1]) {
        return Err(format!(
            "Line {line_no}: invalid group reference '{}'",
            parts[1]
        ));
    }
    Ok(Some(parts[1].to_string()))
}

fn parse_declaration(
    rest: &str,
    is_group: bool,
    line_no: usize,
) -> Result<(String, String, String, Option<String>), String> {
    let Some(open) = rest.find('(') else {
        return Err(format!("Line {line_no}: expected '<id>(<icon>)[Label]'"));
    };
    let id = rest[..open].trim();
    if !valid_id(id) {
        return Err(format!("Line {line_no}: invalid id '{id}'"));
    }
    let after_open = &rest[open + 1..];
    let Some(close) = after_open.find(')') else {
        return Err(format!("Line {line_no}: unterminated icon reference"));
    };
    let icon = after_open[..close].trim();
    if !valid_icon_name(icon) {
        return Err(format!("Line {line_no}: invalid icon name '{icon}'"));
    }
    let after_icon = after_open[close + 1..].trim_start();
    let Some(bracketed) = after_icon.strip_prefix('[') else {
        return Err(format!("Line {line_no}: expected '[Label]' after icon"));
    };
    let end = find_closing_bracket(bracketed, line_no)?;
    let label = parse_label(&bracketed[..end], line_no)?;
    let parent = parse_parent(&bracketed[end + 1..], line_no)?;
    if !is_group && id.is_empty() {
        return Err(format!("Line {line_no}: service id cannot be empty"));
    }
    Ok((id.to_string(), icon.to_string(), label, parent))
}

fn parse_id_group(raw: &str, line_no: usize) -> Result<(String, Option<String>), String> {
    if let Some(open) = raw.find('{') {
        if !raw.ends_with('}') {
            return Err(format!(
                "Line {line_no}: malformed group qualifier in '{raw}'"
            ));
        }
        let id = &raw[..open];
        let group = &raw[open + 1..raw.len() - 1];
        if !valid_id(id) {
            return Err(format!("Line {line_no}: invalid element id '{id}'"));
        }
        if !valid_id(group) {
            return Err(format!("Line {line_no}: invalid group qualifier '{group}'"));
        }
        Ok((id.to_string(), Some(group.to_string())))
    } else {
        if !valid_id(raw) {
            return Err(format!("Line {line_no}: invalid element id '{raw}'"));
        }
        Ok((raw.to_string(), None))
    }
}

fn parse_single_side(text: &str) -> Option<Side> {
    let mut chars = text.chars();
    let first = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    Side::parse(first)
}

fn parse_endpoint(
    token: &str,
    line_no: usize,
    left_position: bool,
) -> Result<(String, Option<String>, Side), String> {
    let Some((before, after)) = token.rsplit_once(':') else {
        return Err(format!(
            "Line {line_no}: edge endpoint requires a side port (:L, :R, :T, or :B)"
        ));
    };
    let id_then_side = parse_single_side(after).and_then(|side| {
        parse_id_group(before, line_no)
            .ok()
            .map(|(id, group)| (id, group, side))
    });
    let side_then_id = parse_single_side(before).and_then(|side| {
        parse_id_group(after, line_no)
            .ok()
            .map(|(id, group)| (id, group, side))
    });
    let result = if left_position {
        id_then_side.or(side_then_id)
    } else {
        side_then_id.or(id_then_side)
    };
    result.ok_or_else(|| {
        format!("Line {line_no}: invalid edge endpoint '{token}' (expected id:Side or Side:id)")
    })
}

fn split_architecture_edge(line: &str) -> Option<(&str, &str, &str)> {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    if tokens.len() == 3 && EdgeOp::parse(tokens[1]).is_some() {
        return Some((tokens[0], tokens[1], tokens[2]));
    }
    for op in ["<-->", "<--", "-->", "--"] {
        if let Some(position) = line.find(op) {
            let left = line[..position].trim();
            let right = line[position + op.len()..].trim();
            if !left.is_empty()
                && !right.is_empty()
                && !left.contains(char::is_whitespace)
                && !right.contains(char::is_whitespace)
            {
                return Some((left, op, right));
            }
        }
    }
    None
}

fn parse(source: &str) -> Result<Diagram, String> {
    if source.len() > MAX_INPUT_BYTES {
        return Err("Architecture diagram exceeds the 64 KiB input limit".into());
    }
    let mut lines = source
        .lines()
        .enumerate()
        .map(|(index, line)| (index + 1, line.trim()))
        .filter(|(_, line)| !line.is_empty() && !line.starts_with("%%"));
    let (header_no, header) = lines.next().ok_or("Empty architecture diagram")?;
    let lower_header = header.to_ascii_lowercase();
    if lower_header != "architecture-beta" && lower_header != "architecture" {
        return Err(format!(
            "Line {header_no}: expected 'architecture-beta' or 'architecture' header"
        ));
    }
    let mut groups: Vec<Group> = Vec::new();
    let mut group_ids: HashMap<String, usize> = HashMap::new();
    let mut nodes: Vec<Node> = Vec::new();
    let mut node_scopes: HashSet<(String, Option<String>)> = HashSet::new();
    let mut raw_edges: Vec<RawEdge> = Vec::new();
    for (line_no, line) in lines {
        if let Some(rest) = keyword_rest(line, "group") {
            if groups.len() >= MAX_GROUPS {
                return Err(format!(
                    "Architecture diagram supports at most {MAX_GROUPS} groups"
                ));
            }
            let (id, icon, label, parent_id) = parse_declaration(rest, true, line_no)?;
            if group_ids.contains_key(&id) {
                return Err(format!("Line {line_no}: duplicate group id '{id}'"));
            }
            let index = groups.len();
            group_ids.insert(id.clone(), index);
            groups.push(Group {
                id,
                icon,
                label,
                parent_id,
                parent: None,
                depth: 0,
            });
            continue;
        }
        if let Some(rest) = keyword_rest(line, "service") {
            if nodes.len() >= MAX_NODES {
                return Err(format!(
                    "Architecture diagram supports at most {MAX_NODES} services and junctions"
                ));
            }
            let (id, icon, label, parent_id) = parse_declaration(rest, false, line_no)?;
            if !node_scopes.insert((id.clone(), parent_id.clone())) {
                return Err(format!(
                    "Line {line_no}: duplicate service or junction id '{id}'"
                ));
            }
            nodes.push(Node {
                id,
                label,
                icon: Some(icon),
                parent_id,
                parent: None,
                kind: NodeKind::Service,
            });
            continue;
        }
        if let Some(rest) = keyword_rest(line, "junction") {
            if nodes.len() >= MAX_NODES {
                return Err(format!(
                    "Architecture diagram supports at most {MAX_NODES} services and junctions"
                ));
            }
            let mut parts = rest.splitn(2, char::is_whitespace);
            let id = parts.next().unwrap_or("").trim();
            if !valid_id(id) {
                return Err(format!("Line {line_no}: invalid junction id '{id}'"));
            }
            let parent_id = parse_parent(parts.next().unwrap_or(""), line_no)?;
            if !node_scopes.insert((id.to_string(), parent_id.clone())) {
                return Err(format!(
                    "Line {line_no}: duplicate service or junction id '{id}'"
                ));
            }
            nodes.push(Node {
                id: id.to_string(),
                label: String::new(),
                icon: None,
                parent_id,
                parent: None,
                kind: NodeKind::Junction,
            });
            continue;
        }
        if raw_edges.len() >= MAX_EDGES {
            return Err(format!(
                "Architecture diagram supports at most {MAX_EDGES} edges"
            ));
        }
        let Some((from_token, op_token, to_token)) = split_architecture_edge(line) else {
            return Err(format!("Line {line_no}: unsupported architecture syntax"));
        };
        let Some(op) = EdgeOp::parse(op_token) else {
            return Err(format!(
                "Line {line_no}: unsupported edge operator '{op_token}'"
            ));
        };
        let from = parse_endpoint(from_token, line_no, true)?;
        let to = parse_endpoint(to_token, line_no, false)?;
        raw_edges.push(RawEdge { from, to, op });
    }
    if nodes.is_empty() {
        return Err("Architecture diagram requires at least one service or junction".into());
    }
    // Resolve group parents and nesting depth.
    let group_count = groups.len();
    for (index, group) in groups.iter_mut().enumerate() {
        if let Some(parent_id) = group.parent_id.clone() {
            let Some(&parent) = group_ids.get(&parent_id) else {
                return Err(format!(
                    "Group '{}' references unknown parent group '{parent_id}'",
                    group.id
                ));
            };
            if parent == index {
                return Err(format!("Group '{}' cannot contain itself", group.id));
            }
            group.parent = Some(parent);
        }
    }
    for index in 0..group_count {
        let mut depth = 0usize;
        let mut cursor = Some(index);
        let mut seen: HashSet<usize> = HashSet::new();
        while let Some(group_index) = cursor {
            if !seen.insert(group_index) {
                return Err(format!(
                    "Group nesting contains a cycle involving '{}'",
                    groups[index].id
                ));
            }
            depth += 1;
            if depth > MAX_GROUP_DEPTH {
                return Err(format!("Group nesting exceeds {MAX_GROUP_DEPTH} levels"));
            }
            cursor = groups[group_index].parent;
        }
        groups[index].depth = depth;
    }
    // Resolve node parents.
    for node in &mut nodes {
        if let Some(parent_id) = &node.parent_id {
            let Some(&parent) = group_ids.get(parent_id) else {
                return Err(format!(
                    "Element '{}' references unknown group '{parent_id}'",
                    node.id
                ));
            };
            node.parent = Some(parent);
        }
    }
    // Resolve edges, supporting optional {group} qualification.
    let resolve_endpoint =
        |(id, group_id, side): &(String, Option<String>, Side)| -> Result<(usize, Side), String> {
            let index = if let Some(group_id) = group_id {
                let Some(&group_index) = group_ids.get(group_id) else {
                    return Err(format!("Edge references unknown group '{group_id}'"));
                };
                let matches: Vec<usize> = nodes
                    .iter()
                    .enumerate()
                    .filter(|(_, node)| {
                        node.id == *id && node_is_in_group(node, group_index, &groups)
                    })
                    .map(|(index, _)| index)
                    .collect();
                match matches.len() {
                    0 => {
                        return Err(format!(
                            "Edge references unknown element '{id}' in group '{group_id}'"
                        ));
                    }
                    1 => matches[0],
                    _ => {
                        return Err(format!("Edge reference '{id}{{{group_id}}}' is ambiguous"));
                    }
                }
            } else {
                let matches: Vec<usize> = nodes
                    .iter()
                    .enumerate()
                    .filter(|(_, node)| node.id == *id)
                    .map(|(index, _)| index)
                    .collect();
                match matches.len() {
                    0 => return Err(format!("Edge references unknown element '{id}'")),
                    1 => matches[0],
                    _ => {
                        return Err(format!(
                            "Edge reference '{id}' is ambiguous; qualify it with '{{group}}'"
                        ));
                    }
                }
            };
            Ok((index, *side))
        };
    let mut edges = Vec::with_capacity(raw_edges.len());
    for raw in &raw_edges {
        let (from, from_side) = resolve_endpoint(&raw.from)?;
        let (to, to_side) = resolve_endpoint(&raw.to)?;
        edges.push(Edge {
            from,
            to,
            from_side,
            to_side,
            op: raw.op,
        });
    }
    Ok(Diagram {
        groups,
        nodes,
        edges,
    })
}

fn node_is_in_group(node: &Node, group_index: usize, groups: &[Group]) -> bool {
    let mut cursor = node.parent;
    while let Some(index) = cursor {
        if index == group_index {
            return true;
        }
        cursor = groups[index].parent;
    }
    false
}

fn icon_svg(icon: &str, x: f64, y: f64, size: f64, color: &str) -> String {
    let scale = size / 20.0;
    let key = icon.trim().to_ascii_lowercase();
    let body = match key.as_str() {
        "cloud" => {
            r#"<path d="M5.4 15.6h9a3.5 3.5 0 0 0 .4-7 5 5 0 0 0-9.6-1.2 4.1 4.1 0 0 0 .2 8.2z"/>"#
        }
        "database" => {
            r#"<ellipse cx="10" cy="5" rx="6" ry="2.6"/><path d="M4 5v10c0 1.4 2.7 2.6 6 2.6s6-1.2 6-2.6V5"/><path d="M4 10c0 1.4 2.7 2.6 6 2.6s6-1.2 6-2.6"/>"#
        }
        "disk" => {
            r#"<rect x="3" y="4.5" width="14" height="11" rx="2"/><circle cx="10" cy="10" r="2.8"/><circle cx="10" cy="10" r="0.8" fill="{color}" stroke="none"/><path d="M13.6 15.2h1.6"/>"#
        }
        "internet" => {
            r#"<circle cx="10" cy="10" r="7"/><ellipse cx="10" cy="10" rx="3.2" ry="7"/><path d="M3 10h14M4.4 6.5h11.2M4.4 13.5h11.2"/>"#
        }
        "server" => {
            r#"<rect x="4" y="2.5" width="12" height="5.5" rx="1.5"/><rect x="4" y="12" width="12" height="5.5" rx="1.5"/><circle cx="6.6" cy="5.25" r="0.8" fill="{color}" stroke="none"/><circle cx="6.6" cy="14.75" r="0.8" fill="{color}" stroke="none"/><path d="M10 5.25h4M10 14.75h4"/>"#
        }
        _ => {
            r#"<path d="M10 2.2 17 6.1v7.8L10 17.8 3 13.9V6.1Z M3 6.1 10 10l7-3.9M10 10v7.8"/>"#
        }
    }
    .replace("{color}", color);
    format!(
        r#"<g class="architecture-icon" data-icon="{}" transform="translate({x:.2},{y:.2}) scale({scale:.4})" fill="none" stroke="{color}" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">{body}</g>"#,
        escape(icon)
    )
}

fn root_svg(width: f64, height: f64, options: &RenderOptions, p: &Palette) -> String {
    let mut out = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" class="architecture-diagram" width="{width}" height="{height}" viewBox="0 0 {width} {height}" font-family="{}, system-ui, sans-serif">"#,
        escape(&options.font)
    );
    if !options.transparent {
        write!(out, r#"<rect width="100%" height="100%" fill="{}"/>"#, p.bg).unwrap();
    }
    out
}

#[derive(Clone, Debug)]
struct NodeLayout {
    lines: Vec<String>,
    width: f64,
    height: f64,
}

fn node_layout(node: &Node) -> NodeLayout {
    if node.kind == NodeKind::Junction {
        return NodeLayout {
            lines: Vec::new(),
            width: JUNCTION_SIZE,
            height: JUNCTION_SIZE,
        };
    }
    let lines = wrap_text(&node.label, MAX_LABEL_WIDTH, LABEL_SIZE, LABEL_WEIGHT);
    let text_width = lines
        .iter()
        .map(|line| measure_text_width(line, LABEL_SIZE, LABEL_WEIGHT))
        .fold(0.0_f64, f64::max);
    let text_height = lines.len() as f64 * LABEL_LINE_HEIGHT;
    let width = (CARD_PAD_X * 2.0 + ICON_SIZE + ICON_GAP + text_width).max(MIN_CARD_WIDTH);
    let height = (CARD_PAD_Y * 2.0 + text_height.max(ICON_SIZE)).max(MIN_CARD_HEIGHT);
    NodeLayout {
        lines,
        width,
        height,
    }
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

fn reachable(adjacency: &[Vec<usize>], start: usize, goal: usize) -> bool {
    let mut stack = vec![start];
    let mut seen = vec![false; adjacency.len()];
    seen[start] = true;
    while let Some(node) = stack.pop() {
        if node == goal {
            return true;
        }
        for &next in &adjacency[node] {
            if !seen[next] {
                seen[next] = true;
                stack.push(next);
            }
        }
    }
    false
}

struct ConstraintAxis {
    adjacency: Vec<Vec<usize>>,
    edges: Vec<(usize, usize)>,
}

impl ConstraintAxis {
    fn new(count: usize) -> Self {
        Self {
            adjacency: vec![Vec::new(); count],
            edges: Vec::new(),
        }
    }

    fn add(&mut self, from: usize, to: usize) {
        if from == to || self.adjacency[from].contains(&to) {
            return;
        }
        if reachable(&self.adjacency, to, from) {
            return;
        }
        self.adjacency[from].push(to);
        self.edges.push((from, to));
    }
}

fn find_free_cell(lower_col: i64, lower_row: i64, occupied: &HashSet<(i64, i64)>) -> (i64, i64) {
    for distance in 0i64.. {
        for dc in 0..=distance {
            let dr = distance - dc;
            let cell = (lower_col + dc, lower_row + dr);
            if !occupied.contains(&cell) {
                return cell;
            }
        }
        if distance > 10_000 {
            break;
        }
    }
    (lower_col + 10_000, lower_row)
}

fn find_nearest_free_cell(
    preferred_col: i64,
    preferred_row: i64,
    lower_col: i64,
    lower_row: i64,
    occupied: &HashSet<(i64, i64)>,
) -> (i64, i64) {
    let col = preferred_col.max(lower_col);
    let row = preferred_row.max(lower_row);
    if !occupied.contains(&(col, row)) {
        return (col, row);
    }
    for distance in 1i64..=10_000 {
        for dc in 0..=distance {
            let dr = distance - dc;
            for (c, r) in [
                (col + dc, row + dr),
                (col - dc, row + dr),
                (col + dc, row - dr),
                (col - dc, row - dr),
            ] {
                if c >= lower_col && r >= lower_row && !occupied.contains(&(c, r)) {
                    return (c, r);
                }
            }
        }
    }
    (col + 10_000, row)
}

#[derive(Clone, Copy, Debug)]
struct AlignedEdge {
    from: usize,
    to: usize,
    delta_col: i64,
    delta_row: i64,
}

fn aligned_edge(edge: &Edge) -> Option<AlignedEdge> {
    if edge.from == edge.to {
        return None;
    }
    let (delta_col, delta_row) = match (edge.from_side, edge.to_side) {
        (Side::Bottom, Side::Top) => (0, 1),
        (Side::Top, Side::Bottom) => (0, -1),
        (Side::Right, Side::Left) => (1, 0),
        (Side::Left, Side::Right) => (-1, 0),
        _ => return None,
    };
    Some(AlignedEdge {
        from: edge.from,
        to: edge.to,
        delta_col,
        delta_row,
    })
}

fn preferred_cell(
    node: usize,
    aligned: &[AlignedEdge],
    col: &[i64],
    row: &[i64],
    placed: &[bool],
    lower_col: i64,
    lower_row: i64,
) -> Option<(i64, i64)> {
    for relation in aligned {
        let candidate = if relation.from == node && placed[relation.to] {
            Some((
                col[relation.to] - relation.delta_col,
                row[relation.to] - relation.delta_row,
            ))
        } else if relation.to == node && placed[relation.from] {
            Some((
                col[relation.from] + relation.delta_col,
                row[relation.from] + relation.delta_row,
            ))
        } else {
            None
        };
        if let Some((candidate_col, candidate_row)) = candidate
            && candidate_col >= lower_col
            && candidate_row >= lower_row
        {
            return Some((candidate_col, candidate_row));
        }
    }
    None
}

fn place_grid(
    count: usize,
    edges: &[Edge],
    horizontal: &ConstraintAxis,
    vertical: &ConstraintAxis,
) -> (Vec<i64>, Vec<i64>) {
    let mut predecessors_h = vec![Vec::new(); count];
    let mut predecessors_v = vec![Vec::new(); count];
    let mut successors_h = vec![Vec::new(); count];
    let mut successors_v = vec![Vec::new(); count];
    let mut indegree = vec![0usize; count];
    for &(from, to) in &horizontal.edges {
        predecessors_h[to].push(from);
        successors_h[from].push(to);
        indegree[to] += 1;
    }
    for &(from, to) in &vertical.edges {
        predecessors_v[to].push(from);
        successors_v[from].push(to);
        indegree[to] += 1;
    }
    let aligned: Vec<AlignedEdge> = edges.iter().filter_map(aligned_edge).collect();
    let mut ready: BTreeSet<usize> = indegree
        .iter()
        .enumerate()
        .filter(|(_, degree)| **degree == 0)
        .map(|(index, _)| index)
        .collect();
    let mut col = vec![0i64; count];
    let mut row = vec![0i64; count];
    let mut placed = vec![false; count];
    let mut occupied: HashSet<(i64, i64)> = HashSet::new();
    let mut placed_count = 0usize;
    while placed_count < count {
        let node = if let Some(&first) = ready.iter().next() {
            ready.remove(&first);
            first
        } else {
            (0..count).find(|index| !placed[*index]).unwrap_or(0)
        };
        if placed[node] {
            continue;
        }
        let mut lower_col = 0i64;
        for &predecessor in &predecessors_h[node] {
            if placed[predecessor] {
                lower_col = lower_col.max(col[predecessor] + 1);
            }
        }
        let mut lower_row = 0i64;
        for &predecessor in &predecessors_v[node] {
            if placed[predecessor] {
                lower_row = lower_row.max(row[predecessor] + 1);
            }
        }
        let (c, r) = if let Some((preferred_col, preferred_row)) =
            preferred_cell(node, &aligned, &col, &row, &placed, lower_col, lower_row)
        {
            find_nearest_free_cell(
                preferred_col,
                preferred_row,
                lower_col,
                lower_row,
                &occupied,
            )
        } else {
            find_free_cell(lower_col, lower_row, &occupied)
        };
        col[node] = c;
        row[node] = r;
        occupied.insert((c, r));
        placed[node] = true;
        placed_count += 1;
        for &successor in &successors_h[node] {
            indegree[successor] = indegree[successor].saturating_sub(1);
            if indegree[successor] == 0 {
                ready.insert(successor);
            }
        }
        for &successor in &successors_v[node] {
            indegree[successor] = indegree[successor].saturating_sub(1);
            if indegree[successor] == 0 {
                ready.insert(successor);
            }
        }
    }
    for _ in 0..(count * 8 + 32) {
        let mut changed = false;
        for &(from, to) in &horizontal.edges {
            if col[to] <= col[from] {
                col[to] = col[from] + 1;
                changed = true;
            }
        }
        for &(from, to) in &vertical.edges {
            if row[to] <= row[from] {
                row[to] = row[from] + 1;
                changed = true;
            }
        }
        let mut seen: HashMap<(i64, i64), usize> = HashMap::new();
        for index in 0..count {
            let cell = (col[index], row[index]);
            if seen.contains_key(&cell) {
                let lower_col = predecessors_h[index]
                    .iter()
                    .map(|&predecessor| col[predecessor] + 1)
                    .fold(col[index], i64::max);
                let lower_row = predecessors_v[index]
                    .iter()
                    .map(|&predecessor| row[predecessor] + 1)
                    .fold(row[index], i64::max);
                let occupied: HashSet<(i64, i64)> = (0..count)
                    .filter(|other| *other != index)
                    .map(|other| (col[other], row[other]))
                    .collect();
                let (new_col, new_row) = find_free_cell(lower_col, lower_row, &occupied);
                col[index] = new_col;
                row[index] = new_row;
                changed = true;
                seen.insert((new_col, new_row), index);
            } else {
                seen.insert(cell, index);
            }
        }
        if !changed {
            break;
        }
    }
    (col, row)
}

fn side_anchor(rect: Rect, side: Side) -> (Point, (f64, f64)) {
    let center = rect.center();
    match side {
        Side::Left => (
            Point {
                x: rect.x,
                y: center.y,
            },
            (-1.0, 0.0),
        ),
        Side::Right => (
            Point {
                x: rect.right(),
                y: center.y,
            },
            (1.0, 0.0),
        ),
        Side::Top => (
            Point {
                x: center.x,
                y: rect.y,
            },
            (0.0, -1.0),
        ),
        Side::Bottom => (
            Point {
                x: center.x,
                y: rect.bottom(),
            },
            (0.0, 1.0),
        ),
    }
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
            let prev = *simplified.last().unwrap();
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

fn route_edge(from: Rect, to: Rect, edge: &Edge, same_node: bool) -> Vec<Point> {
    let (start_anchor, start_dir) = side_anchor(from, edge.from_side);
    let (end_anchor, end_dir) = side_anchor(to, edge.to_side);
    let stub = 18.0;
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
    if same_node {
        let outer_x = if start_dir.0 > 0.0 || end_dir.0 > 0.0 {
            from.right() + 26.0
        } else if start_dir.0 < 0.0 || end_dir.0 < 0.0 {
            from.x - 26.0
        } else {
            from.center().x
        };
        let outer_y = if start_dir.1 > 0.0 || end_dir.1 > 0.0 {
            from.bottom() + 26.0
        } else if start_dir.1 < 0.0 || end_dir.1 < 0.0 {
            from.y - 26.0
        } else {
            from.center().y
        };
        if start_horizontal && end_horizontal {
            let x = outer_x;
            points.push(Point { x, y: start_stub.y });
            points.push(Point { x, y: end_stub.y });
        } else if !start_horizontal && !end_horizontal {
            let y = outer_y;
            points.push(Point { x: start_stub.x, y });
            points.push(Point { x: end_stub.x, y });
        } else if start_horizontal {
            points.push(Point {
                x: outer_x,
                y: start_stub.y,
            });
            points.push(Point {
                x: outer_x,
                y: outer_y,
            });
            points.push(Point {
                x: end_stub.x,
                y: outer_y,
            });
        } else {
            points.push(Point {
                x: start_stub.x,
                y: outer_y,
            });
            points.push(Point {
                x: outer_x,
                y: outer_y,
            });
            points.push(Point {
                x: outer_x,
                y: end_stub.y,
            });
        }
    } else if start_horizontal && end_horizontal {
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

fn compute_group_rects(
    diagram: &Diagram,
    node_rects: &[Rect],
    group_header_lines: &[Vec<String>],
    group_header_heights: &[f64],
) -> Vec<Option<Rect>> {
    let mut group_rects: Vec<Option<Rect>> = vec![None; diagram.groups.len()];
    let mut group_order: Vec<usize> = (0..diagram.groups.len()).collect();
    group_order.sort_by_key(|index| std::cmp::Reverse(diagram.groups[*index].depth));
    for &group_index in &group_order {
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        let mut has_content = false;
        for (node_index, node) in diagram.nodes.iter().enumerate() {
            if node.parent == Some(group_index) {
                let rect = node_rects[node_index];
                min_x = min_x.min(rect.x);
                min_y = min_y.min(rect.y);
                max_x = max_x.max(rect.right());
                max_y = max_y.max(rect.bottom());
                has_content = true;
            }
        }
        for (child_index, child) in diagram.groups.iter().enumerate() {
            if child.parent == Some(group_index)
                && let Some(rect) = group_rects[child_index]
            {
                min_x = min_x.min(rect.x);
                min_y = min_y.min(rect.y);
                max_x = max_x.max(rect.right());
                max_y = max_y.max(rect.bottom());
                has_content = true;
            }
        }
        if !has_content {
            continue;
        }
        let header_height = group_header_heights[group_index];
        let header_width: f64 = group_header_lines[group_index]
            .iter()
            .map(|line| measure_text_width(line, 12.0, 600))
            .fold(0.0_f64, f64::max);
        let needed_header_width = 10.0 + 16.0 + 6.0 + header_width + 12.0;
        let width = (max_x - min_x + 2.0 * GROUP_PAD_X).max(needed_header_width);
        let height = max_y - min_y + header_height + GROUP_PAD_TOP + GROUP_PAD_BOTTOM;
        group_rects[group_index] = Some(Rect {
            x: min_x - GROUP_PAD_X,
            y: min_y - header_height - GROUP_PAD_TOP,
            width,
            height,
        });
    }
    group_rects
}

fn rects_separated(a: Rect, b: Rect, gutter: f64) -> bool {
    a.right() + gutter <= b.x
        || b.right() + gutter <= a.x
        || a.bottom() + gutter <= b.y
        || b.bottom() + gutter <= a.y
}

fn separate_sibling_groups(
    diagram: &Diagram,
    node_rects: &mut [Rect],
    group_header_lines: &[Vec<String>],
    group_header_heights: &[f64],
) {
    let max_iterations = diagram
        .groups
        .len()
        .saturating_mul(diagram.groups.len())
        .saturating_add(16);
    for _ in 0..max_iterations {
        let group_rects = compute_group_rects(
            diagram,
            node_rects,
            group_header_lines,
            group_header_heights,
        );
        let mut shifted = false;
        'search: for first in 0..diagram.groups.len() {
            for second in (first + 1)..diagram.groups.len() {
                if diagram.groups[first].parent != diagram.groups[second].parent {
                    continue;
                }
                let (Some(a), Some(b)) = (group_rects[first], group_rects[second]) else {
                    continue;
                };
                if rects_separated(a, b, GROUP_GUTTER) {
                    continue;
                }
                let a_center = a.center();
                let b_center = b.center();
                let (dx, dy) = if (b_center.y - a_center.y).abs() > (b_center.x - a_center.x).abs()
                {
                    let dy = if b_center.y >= a_center.y {
                        a.bottom() + GROUP_GUTTER - b.y
                    } else {
                        a.y - GROUP_GUTTER - b.bottom()
                    };
                    (0.0, dy)
                } else {
                    let dx = if b_center.x >= a_center.x {
                        a.right() + GROUP_GUTTER - b.x
                    } else {
                        a.x - GROUP_GUTTER - b.right()
                    };
                    (dx, 0.0)
                };
                for (node_index, node) in diagram.nodes.iter().enumerate() {
                    if node_is_in_group(node, second, &diagram.groups) {
                        node_rects[node_index].x += dx;
                        node_rects[node_index].y += dy;
                    }
                }
                shifted = true;
                break 'search;
            }
        }
        if !shifted {
            break;
        }
    }
}

/// Parse and render an architecture diagram to static SVG.
pub fn render(source: &str, options: &RenderOptions) -> Result<String, String> {
    if !options.padding.is_finite() || !(0.0..=10_000.0).contains(&options.padding) {
        return Err("Spacing must be finite and between 0 and 10000 pixels".into());
    }
    let diagram = parse(source)?;
    let p = theme::resolve(&options.colors)?;
    let padding = options.padding;
    let layouts: Vec<NodeLayout> = diagram.nodes.iter().map(node_layout).collect();

    let mut horizontal = ConstraintAxis::new(diagram.nodes.len());
    let mut vertical = ConstraintAxis::new(diagram.nodes.len());
    for edge in &diagram.edges {
        if edge.from == edge.to {
            continue;
        }
        let s1 = edge.from_side;
        let s2 = edge.to_side;
        if s1.horizontal() || s2.horizontal() {
            if s1 == Side::Right || s2 == Side::Left {
                horizontal.add(edge.from, edge.to);
            } else if s1 == Side::Left || s2 == Side::Right {
                horizontal.add(edge.to, edge.from);
            }
        }
        if !s1.horizontal() || !s2.horizontal() {
            if s1 == Side::Bottom || s2 == Side::Top {
                vertical.add(edge.from, edge.to);
            } else if s1 == Side::Top || s2 == Side::Bottom {
                vertical.add(edge.to, edge.from);
            }
        }
    }
    let (col_coords, row_coords) =
        place_grid(diagram.nodes.len(), &diagram.edges, &horizontal, &vertical);

    let mut unique_cols: Vec<i64> = col_coords.clone();
    unique_cols.sort_unstable();
    unique_cols.dedup();
    let mut unique_rows: Vec<i64> = row_coords.clone();
    unique_rows.sort_unstable();
    unique_rows.dedup();
    let col_index: HashMap<i64, usize> = unique_cols
        .iter()
        .enumerate()
        .map(|(index, value)| (*value, index))
        .collect();
    let row_index: HashMap<i64, usize> = unique_rows
        .iter()
        .enumerate()
        .map(|(index, value)| (*value, index))
        .collect();

    let group_header_lines: Vec<Vec<String>> = diagram
        .groups
        .iter()
        .map(|group| wrap_text(&group.label, 180.0, 12.0, 600))
        .collect();
    let group_header_heights: Vec<f64> = group_header_lines
        .iter()
        .map(|lines| (lines.len() as f64 * 12.0 * 1.3 + 14.0).max(GROUP_HEADER_HEIGHT))
        .collect();
    let max_group_depth = diagram
        .groups
        .iter()
        .map(|group| group.depth)
        .max()
        .unwrap_or(0);
    let mut max_top_extension = 0.0_f64;
    let mut max_bottom_extension = 0.0_f64;
    for (index, group) in diagram.groups.iter().enumerate() {
        let top_extension = group_header_heights[index] + GROUP_PAD_TOP;
        let mut total_top = top_extension;
        let mut total_bottom = GROUP_PAD_BOTTOM;
        let mut cursor = group.parent;
        while let Some(parent) = cursor {
            total_top += group_header_heights[parent] + GROUP_PAD_TOP;
            total_bottom += GROUP_PAD_BOTTOM;
            cursor = diagram.groups[parent].parent;
        }
        max_top_extension = max_top_extension.max(total_top);
        max_bottom_extension = max_bottom_extension.max(total_bottom);
    }
    let gap_x = 64.0 + 2.0 * max_group_depth as f64 * GROUP_PAD_X;
    let gap_y = 64.0 + max_top_extension + max_bottom_extension;

    let mut column_widths = vec![0.0_f64; unique_cols.len()];
    let mut row_heights = vec![0.0_f64; unique_rows.len()];
    for (node_index, layout) in layouts.iter().enumerate() {
        let ci = col_index[&col_coords[node_index]];
        let ri = row_index[&row_coords[node_index]];
        column_widths[ci] = column_widths[ci].max(layout.width);
        row_heights[ri] = row_heights[ri].max(layout.height);
    }
    let mut column_lefts = vec![0.0_f64; unique_cols.len()];
    let mut cursor = 0.0;
    for (index, width) in column_widths.iter().enumerate() {
        column_lefts[index] = cursor;
        cursor += width + gap_x;
    }
    let mut row_tops = vec![0.0_f64; unique_rows.len()];
    let mut cursor = 0.0;
    for (index, height) in row_heights.iter().enumerate() {
        row_tops[index] = cursor;
        cursor += height + gap_y;
    }
    let mut node_rects: Vec<Rect> = Vec::with_capacity(diagram.nodes.len());
    for (node_index, layout) in layouts.iter().enumerate() {
        let ci = col_index[&col_coords[node_index]];
        let ri = row_index[&row_coords[node_index]];
        let x = column_lefts[ci] + (column_widths[ci] - layout.width) / 2.0;
        let y = row_tops[ri] + (row_heights[ri] - layout.height) / 2.0;
        node_rects.push(Rect {
            x,
            y,
            width: layout.width,
            height: layout.height,
        });
    }
    separate_sibling_groups(
        &diagram,
        &mut node_rects,
        &group_header_lines,
        &group_header_heights,
    );
    let mut group_rects = compute_group_rects(
        &diagram,
        &node_rects,
        &group_header_lines,
        &group_header_heights,
    );
    // Place empty groups to the right of populated content.
    let mut bounds_min_x = f64::INFINITY;
    let mut bounds_min_y = f64::INFINITY;
    let mut bounds_max_x = f64::NEG_INFINITY;
    let mut bounds_max_y = f64::NEG_INFINITY;
    for rect in node_rects.iter().chain(group_rects.iter().flatten()) {
        bounds_min_x = bounds_min_x.min(rect.x);
        bounds_min_y = bounds_min_y.min(rect.y);
        bounds_max_x = bounds_max_x.max(rect.right());
        bounds_max_y = bounds_max_y.max(rect.bottom());
    }
    let mut empty_cursor_y = bounds_min_y;
    for group_index in 0..diagram.groups.len() {
        if group_rects[group_index].is_some() {
            continue;
        }
        let header_lines = &group_header_lines[group_index];
        let header_width: f64 = header_lines
            .iter()
            .map(|line| measure_text_width(line, 12.0, 600))
            .fold(0.0_f64, f64::max);
        let width = (10.0 + 16.0 + 6.0 + header_width + 12.0).max(120.0);
        let height = group_header_heights[group_index] + 26.0;
        let rect = Rect {
            x: bounds_max_x + gap_x,
            y: empty_cursor_y,
            width,
            height,
        };
        group_rects[group_index] = Some(rect);
        empty_cursor_y += height + GROUP_GUTTER;
        bounds_max_x = bounds_max_x.max(rect.right());
        bounds_max_y = bounds_max_y.max(rect.bottom());
    }
    let margin = padding + 32.0;
    let shift_x = margin - bounds_min_x;
    let shift_y = margin - bounds_min_y;
    let translate = |rect: &mut Rect| {
        rect.x += shift_x;
        rect.y += shift_y;
    };
    for rect in &mut node_rects {
        translate(rect);
    }
    for rect in group_rects.iter_mut().flatten() {
        translate(rect);
    }
    let width = (bounds_max_x - bounds_min_x) + 2.0 * margin;
    let height = (bounds_max_y - bounds_min_y) + 2.0 * margin;

    let mut routes: Vec<Vec<Point>> = Vec::with_capacity(diagram.edges.len());
    for edge in &diagram.edges {
        let route = route_edge(
            node_rects[edge.from],
            node_rects[edge.to],
            edge,
            edge.from == edge.to,
        );
        routes.push(route);
    }

    let mut out = root_svg(width, height, options, &p);
    write!(
        out,
        r#"<defs><marker id="arch-arrow" markerWidth="10" markerHeight="8" refX="9" refY="4" orient="auto-start-reverse"><path d="M0,0 L10,4 L0,8 z" fill="{}"/></marker></defs>"#,
        p.arrow
    )
    .unwrap();

    let mut group_order_asc: Vec<usize> = (0..diagram.groups.len()).collect();
    group_order_asc.sort_by_key(|index| (diagram.groups[*index].depth, *index));
    let group_fill = mix(&p.bg, &p.text, 0.028)?;
    let group_stroke = p.inner_stroke.clone();
    for group_index in group_order_asc {
        let Some(rect) = group_rects[group_index] else {
            continue;
        };
        let group = &diagram.groups[group_index];
        write!(
            out,
            r#"<g class="architecture-group" data-id="{}" data-icon="{}"><title>{}</title><rect class="architecture-group-box" x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" rx="10" ry="10" fill="{group_fill}" stroke="{group_stroke}" stroke-width="1.2"/>"#,
            escape(&group.id),
            escape(&group.icon),
            escape(&group.label),
            rect.x,
            rect.y,
            rect.width,
            rect.height
        )
        .unwrap();
        let header_height = group_header_heights[group_index];
        out.push_str(&icon_svg(
            &group.icon,
            rect.x + 10.0,
            rect.y + (header_height - 16.0) / 2.0,
            16.0,
            &p.secondary,
        ));
        out.push_str(&plain_text(
            &group_header_lines[group_index].join("\n"),
            rect.x + 10.0 + 16.0 + 6.0,
            rect.y + header_height / 2.0,
            12.0,
            600,
            &p.secondary,
            "start",
        ));
        out.push_str("</g>");
    }

    let edge_stroke = mix(&p.bg, &p.arrow, 0.85)?;
    for (edge, route) in diagram.edges.iter().zip(&routes) {
        let path = rounded_polyline_path(route, 8.0);
        let from_node = &diagram.nodes[edge.from];
        let to_node = &diagram.nodes[edge.to];
        let mut markers = String::new();
        if edge.op.arrow_start() {
            markers.push_str(r#" marker-start="url(#arch-arrow)""#);
        }
        if edge.op.arrow_end() {
            markers.push_str(r#" marker-end="url(#arch-arrow)""#);
        }
        write!(
            out,
            r#"<path class="architecture-edge" data-from="{}" data-to="{}" data-from-side="{}" data-to-side="{}" d="{path}" fill="none" stroke="{edge_stroke}" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"{markers}/>"#,
            escape(&from_node.id),
            escape(&to_node.id),
            edge.from_side.letter(),
            edge.to_side.letter()
        )
        .unwrap();
    }

    for (node_index, node) in diagram.nodes.iter().enumerate() {
        let rect = node_rects[node_index];
        if node.kind == NodeKind::Junction {
            write!(
                out,
                r#"<g class="architecture-junction" data-id="{}"><title>{}</title><circle class="architecture-junction-dot" cx="{:.2}" cy="{:.2}" r="6.5" fill="{}" stroke="{}" stroke-width="2"/></g>"#,
                escape(&node.id),
                escape(&node.id),
                rect.x + rect.width / 2.0,
                rect.y + rect.height / 2.0,
                p.arrow,
                p.bg
            )
            .unwrap();
            continue;
        }
        let layout = &layouts[node_index];
        let accent = series_color(node_index % 6, &p.arrow, &p.bg)?;
        let fill = mix(&p.bg, &accent, 0.10)?;
        let stroke = mix(&p.bg, &accent, 0.58)?;
        let parent_attr = node
            .parent
            .map(|group_index| {
                format!(
                    r#" data-group="{}""#,
                    escape(&diagram.groups[group_index].id)
                )
            })
            .unwrap_or_default();
        let icon = node.icon.as_deref().unwrap_or("");
        write!(
            out,
            r#"<g class="architecture-service" data-id="{}" data-icon="{}"{parent_attr}><title>{}</title><rect class="architecture-card" x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" rx="8" ry="8" fill="{fill}" stroke="{stroke}" stroke-width="1.4"/>"#,
            escape(&node.id),
            escape(icon),
            escape(&node.label),
            rect.x,
            rect.y,
            rect.width,
            rect.height
        )
        .unwrap();
        let icon_x = rect.x + CARD_PAD_X;
        let icon_y = rect.y + (rect.height - ICON_SIZE) / 2.0;
        out.push_str(&icon_svg(icon, icon_x, icon_y, ICON_SIZE, &accent));
        out.push_str(&plain_text(
            &layout.lines.join("\n"),
            icon_x + ICON_SIZE + ICON_GAP,
            rect.y + rect.height / 2.0,
            LABEL_SIZE,
            LABEL_WEIGHT,
            &p.text,
            "start",
        ));
        out.push_str("</g>");
    }

    out.push_str("</svg>");
    Ok(out)
}
