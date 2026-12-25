//! Native Git graph renderer.
use crate::{
    RenderOptions,
    metrics::measure_text_width,
    render::{escape, plain_text},
    theme::{self, readable_on},
    xychart::{mix, series_color},
};
use std::{collections::HashMap, fmt::Write};

const MAX_COMMITS: usize = 300;
const MAX_BRANCHES: usize = 32;
const MAX_INPUT_BYTES: usize = 65_536;
const BADGE_HEIGHT: f64 = 22.0;
const BADGE_FONT_SIZE: f64 = 11.5;
const BADGE_FONT_WEIGHT: u16 = 600;
const LABEL_FONT_SIZE: f64 = 11.0;
const LABEL_FONT_WEIGHT: u16 = 500;
const TAG_FONT_SIZE: f64 = 10.0;
const TAG_FONT_WEIGHT: u16 = 600;
const TAG_HEIGHT: f64 = 18.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Orientation {
    Lr,
    Tb,
    Bt,
}

impl Orientation {
    fn as_str(self) -> &'static str {
        match self {
            Self::Lr => "LR",
            Self::Tb => "TB",
            Self::Bt => "BT",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CommitKind {
    Normal,
    Reverse,
    Highlight,
}

impl CommitKind {
    fn parse(value: &str, line_no: usize) -> Result<Self, String> {
        if value.eq_ignore_ascii_case("normal") {
            Ok(Self::Normal)
        } else if value.eq_ignore_ascii_case("reverse") {
            Ok(Self::Reverse)
        } else if value.eq_ignore_ascii_case("highlight") {
            Ok(Self::Highlight)
        } else {
            Err(format!(
                "Line {line_no}: invalid commit type '{value}' (expected NORMAL, REVERSE, or HIGHLIGHT)"
            ))
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Reverse => "reverse",
            Self::Highlight => "highlight",
        }
    }
}

#[derive(Clone, Debug)]
struct Branch {
    name: String,
    head: Option<usize>,
    insertion_index: usize,
    order: Option<i64>,
    lane: usize,
}

#[derive(Clone, Debug)]
struct Commit {
    id: String,
    branch: usize,
    parent: Option<usize>,
    second_parent: Option<usize>,
    cherry_from: Option<usize>,
    kind: CommitKind,
    tag: Option<String>,
}

impl Commit {
    fn is_merge(&self) -> bool {
        self.second_parent.is_some()
    }
}

struct GitGraph {
    orientation: Orientation,
    branches: Vec<Branch>,
    commits: Vec<Commit>,
}

#[derive(Clone, Debug)]
enum Token {
    Word(String),
    Quoted(String),
    Colon,
}

struct CommitSpec {
    line_no: usize,
    explicit_id: Option<String>,
    tag: Option<String>,
    kind: CommitKind,
    parent: Option<usize>,
    second_parent: Option<usize>,
    cherry_from: Option<usize>,
}

struct Builder {
    orientation: Orientation,
    branches: Vec<Branch>,
    branch_index: HashMap<String, usize>,
    commits: Vec<Commit>,
    commit_index: HashMap<String, usize>,
    current: usize,
    auto_counter: usize,
}

impl Builder {
    fn new(orientation: Orientation) -> Self {
        let main = Branch {
            name: "main".into(),
            head: None,
            insertion_index: 0,
            order: None,
            lane: 0,
        };
        let mut branch_index = HashMap::new();
        branch_index.insert("main".into(), 0);
        Self {
            orientation,
            branches: vec![main],
            branch_index,
            commits: Vec::new(),
            commit_index: HashMap::new(),
            current: 0,
            auto_counter: 0,
        }
    }

    fn add_commit(&mut self, spec: CommitSpec) -> Result<(), String> {
        let CommitSpec {
            line_no,
            explicit_id,
            tag,
            kind,
            parent,
            second_parent,
            cherry_from,
        } = spec;
        if self.commits.len() >= MAX_COMMITS {
            return Err(format!(
                "Line {line_no}: git graph supports at most {MAX_COMMITS} commits"
            ));
        }
        let id = match explicit_id {
            Some(id) => {
                if id.is_empty() {
                    return Err(format!("Line {line_no}: commit id cannot be empty"));
                }
                if self.commit_index.contains_key(&id) {
                    return Err(format!("Line {line_no}: duplicate commit id '{id}'"));
                }
                id
            }
            None => {
                let mut counter = self.auto_counter;
                let id = loop {
                    let candidate = format!("c{counter}");
                    counter += 1;
                    if !self.commit_index.contains_key(&candidate) {
                        break candidate;
                    }
                };
                self.auto_counter = counter;
                id
            }
        };
        let branch = self.current;
        let index = self.commits.len();
        self.commits.push(Commit {
            id: id.clone(),
            branch,
            parent,
            second_parent,
            cherry_from,
            kind,
            tag,
        });
        self.commit_index.insert(id, index);
        self.branches[branch].head = Some(index);
        Ok(())
    }
}

fn parse_header(header: &str, line_no: usize) -> Result<Orientation, String> {
    let keyword = "gitgraph";
    let Some(prefix) = header.get(..keyword.len()) else {
        return Err(format!("Line {line_no}: expected 'gitGraph' header"));
    };
    if !prefix.eq_ignore_ascii_case(keyword) {
        return Err(format!("Line {line_no}: expected 'gitGraph' header"));
    }
    let rest = &header[keyword.len()..];
    if !rest.is_empty() && !rest.starts_with(':') && !rest.starts_with(char::is_whitespace) {
        return Err(format!("Line {line_no}: expected 'gitGraph' header"));
    }
    let mut orientation = rest.trim();
    if let Some(stripped) = orientation.strip_prefix(':') {
        orientation = stripped.trim();
    }
    if let Some(stripped) = orientation.strip_suffix(':') {
        orientation = stripped.trim();
    }
    if orientation.is_empty() {
        return Ok(Orientation::Lr);
    }
    match orientation.to_ascii_uppercase().as_str() {
        "LR" => Ok(Orientation::Lr),
        "TB" => Ok(Orientation::Tb),
        "BT" => Ok(Orientation::Bt),
        _ => Err(format!(
            "Line {line_no}: invalid gitGraph orientation '{orientation}' (expected LR, TB, or BT)"
        )),
    }
}

fn tokenize(line: &str, line_no: usize) -> Result<Vec<Token>, String> {
    let mut tokens = Vec::new();
    let mut chars = line.chars().peekable();
    while let Some(&ch) = chars.peek() {
        if ch.is_whitespace() {
            chars.next();
        } else if ch == ':' {
            chars.next();
            tokens.push(Token::Colon);
        } else if ch == '"' {
            chars.next();
            let mut value = String::new();
            let mut closed = false;
            for next in chars.by_ref() {
                if next == '"' {
                    closed = true;
                    break;
                }
                value.push(next);
            }
            if !closed {
                return Err(format!("Line {line_no}: unterminated quoted string"));
            }
            tokens.push(Token::Quoted(value));
        } else {
            let mut word = String::new();
            while let Some(&next) = chars.peek() {
                if next.is_whitespace() || next == ':' || next == '"' {
                    break;
                }
                word.push(next);
                chars.next();
            }
            tokens.push(Token::Word(word));
        }
    }
    Ok(tokens)
}

fn take_name(
    tokens: &[Token],
    pos: &mut usize,
    line_no: usize,
    what: &str,
) -> Result<String, String> {
    match tokens.get(*pos) {
        Some(Token::Word(name)) | Some(Token::Quoted(name)) => {
            *pos += 1;
            Ok(name.clone())
        }
        Some(Token::Colon) => Err(format!("Line {line_no}: expected {what}, found ':'")),
        None => Err(format!("Line {line_no}: missing {what}")),
    }
}

fn parse_pairs(
    tokens: &[Token],
    mut pos: usize,
    line_no: usize,
) -> Result<HashMap<String, String>, String> {
    let mut pairs = HashMap::new();
    while pos < tokens.len() {
        let key = match &tokens[pos] {
            Token::Word(word) => word.to_ascii_lowercase(),
            Token::Quoted(word) => {
                return Err(format!(
                    "Line {line_no}: expected option name instead of \"{word}\""
                ));
            }
            Token::Colon => return Err(format!("Line {line_no}: unexpected ':'")),
        };
        pos += 1;
        if !matches!(tokens.get(pos), Some(Token::Colon)) {
            return Err(format!("Line {line_no}: expected ':' after '{key}'"));
        }
        pos += 1;
        let value = match tokens.get(pos) {
            Some(Token::Word(value)) | Some(Token::Quoted(value)) => value.clone(),
            Some(Token::Colon) => {
                return Err(format!("Line {line_no}: missing value for '{key}'"));
            }
            None => return Err(format!("Line {line_no}: missing value for '{key}'")),
        };
        pos += 1;
        if pairs.insert(key.clone(), value).is_some() {
            return Err(format!("Line {line_no}: duplicate option '{key}'"));
        }
    }
    Ok(pairs)
}

fn check_keys(
    pairs: &HashMap<String, String>,
    allowed: &[&str],
    line_no: usize,
) -> Result<(), String> {
    for key in pairs.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(format!("Line {line_no}: unknown option '{key}'"));
        }
    }
    Ok(())
}

fn parse_tag(pairs: &HashMap<String, String>, line_no: usize) -> Result<Option<String>, String> {
    match pairs.get("tag") {
        Some(tag) if tag.is_empty() => Err(format!("Line {line_no}: tag cannot be empty")),
        Some(tag) => Ok(Some(tag.clone())),
        None => Ok(None),
    }
}

fn parse_kind(pairs: &HashMap<String, String>, line_no: usize) -> Result<CommitKind, String> {
    match pairs.get("type") {
        Some(value) => CommitKind::parse(value, line_no),
        None => Ok(CommitKind::Normal),
    }
}

fn parse(source: &str) -> Result<GitGraph, String> {
    if source.len() > MAX_INPUT_BYTES {
        return Err("Git graph exceeds the 64 KiB input limit".into());
    }
    let mut lines = source
        .lines()
        .enumerate()
        .map(|(index, line)| (index + 1, line.trim()))
        .filter(|(_, line)| !line.is_empty() && !line.starts_with("%%"));
    let (header_no, header) = lines.next().ok_or("Empty git graph")?;
    let orientation = parse_header(header, header_no)?;
    let mut builder = Builder::new(orientation);
    for (line_no, line) in lines {
        let tokens = tokenize(line, line_no)?;
        let command = match tokens.first() {
            Some(Token::Word(word)) => word.clone(),
            Some(Token::Quoted(word)) => {
                return Err(format!(
                    "Line {line_no}: unknown gitGraph command \"{word}\""
                ));
            }
            Some(Token::Colon) => return Err(format!("Line {line_no}: unexpected ':'")),
            None => continue,
        };
        match command.to_ascii_lowercase().as_str() {
            "commit" => {
                let pairs = parse_pairs(&tokens, 1, line_no)?;
                check_keys(&pairs, &["id", "tag", "type"], line_no)?;
                let explicit_id = pairs.get("id").cloned();
                let tag = parse_tag(&pairs, line_no)?;
                let kind = parse_kind(&pairs, line_no)?;
                let parent = builder.branches[builder.current].head;
                builder.add_commit(CommitSpec {
                    line_no,
                    explicit_id,
                    tag,
                    kind,
                    parent,
                    second_parent: None,
                    cherry_from: None,
                })?;
            }
            "branch" => {
                let mut pos = 1;
                let name = take_name(&tokens, &mut pos, line_no, "branch name")?;
                if name.is_empty() {
                    return Err(format!("Line {line_no}: branch name cannot be empty"));
                }
                let pairs = parse_pairs(&tokens, pos, line_no)?;
                check_keys(&pairs, &["order"], line_no)?;
                let order =
                    match pairs.get("order") {
                        Some(value) => Some(value.parse::<i64>().map_err(|_| {
                            format!("Line {line_no}: branch order must be an integer")
                        })?),
                        None => None,
                    };
                if builder.branch_index.contains_key(&name) {
                    return Err(format!("Line {line_no}: duplicate branch '{name}'"));
                }
                if builder.branches.len() >= MAX_BRANCHES {
                    return Err(format!(
                        "Line {line_no}: git graph supports at most {MAX_BRANCHES} branches"
                    ));
                }
                let insertion_index = builder.branches.len();
                let head = builder.branches[builder.current].head;
                let index = builder.branches.len();
                builder.branches.push(Branch {
                    name: name.clone(),
                    head,
                    insertion_index,
                    order,
                    lane: 0,
                });
                builder.branch_index.insert(name, index);
                builder.current = index;
            }
            "checkout" | "switch" => {
                let mut pos = 1;
                let name = take_name(&tokens, &mut pos, line_no, "branch name")?;
                if pos < tokens.len() {
                    return Err(format!(
                        "Line {line_no}: unexpected token after branch name"
                    ));
                }
                if name.is_empty() {
                    return Err(format!("Line {line_no}: branch name cannot be empty"));
                }
                let Some(&index) = builder.branch_index.get(&name) else {
                    return Err(format!("Line {line_no}: unknown branch '{name}'"));
                };
                builder.current = index;
            }
            "merge" => {
                let mut pos = 1;
                let name = take_name(&tokens, &mut pos, line_no, "branch name")?;
                if name.is_empty() {
                    return Err(format!("Line {line_no}: branch name cannot be empty"));
                }
                let pairs = parse_pairs(&tokens, pos, line_no)?;
                check_keys(&pairs, &["id", "tag", "type"], line_no)?;
                let explicit_id = pairs.get("id").cloned();
                let tag = parse_tag(&pairs, line_no)?;
                let kind = parse_kind(&pairs, line_no)?;
                let Some(&target) = builder.branch_index.get(&name) else {
                    return Err(format!("Line {line_no}: unknown branch '{name}'"));
                };
                let current = builder.current;
                if target == current {
                    return Err(format!(
                        "Line {line_no}: cannot merge branch '{}' into itself",
                        builder.branches[current].name
                    ));
                }
                let parent = builder.branches[current].head.ok_or_else(|| {
                    format!(
                        "Line {line_no}: current branch '{}' has no commits to merge from",
                        builder.branches[current].name
                    )
                })?;
                let second_parent = builder.branches[target].head.ok_or_else(|| {
                    format!("Line {line_no}: branch '{name}' has no commits to merge")
                })?;
                builder.add_commit(CommitSpec {
                    line_no,
                    explicit_id,
                    tag,
                    kind,
                    parent: Some(parent),
                    second_parent: Some(second_parent),
                    cherry_from: None,
                })?;
            }
            "cherry-pick" | "cherrypick" => {
                let pairs = parse_pairs(&tokens, 1, line_no)?;
                check_keys(&pairs, &["id", "parent", "tag", "type"], line_no)?;
                let source_id = pairs
                    .get("id")
                    .ok_or_else(|| format!("Line {line_no}: cherry-pick requires id"))?;
                if source_id.is_empty() {
                    return Err(format!("Line {line_no}: commit id cannot be empty"));
                }
                let Some(&source) = builder.commit_index.get(source_id) else {
                    return Err(format!("Line {line_no}: unknown commit id '{source_id}'"));
                };
                let explicit_parent = match pairs.get("parent") {
                    Some(parent_id) => {
                        if parent_id.is_empty() {
                            return Err(format!(
                                "Line {line_no}: parent commit id cannot be empty"
                            ));
                        }
                        let Some(&parent_index) = builder.commit_index.get(parent_id) else {
                            return Err(format!(
                                "Line {line_no}: unknown parent commit id '{parent_id}'"
                            ));
                        };
                        if parent_index == source {
                            return Err(format!(
                                "Line {line_no}: cherry-pick parent must differ from the picked commit"
                            ));
                        }
                        Some(parent_index)
                    }
                    None => None,
                };
                let tag = parse_tag(&pairs, line_no)?;
                let kind = parse_kind(&pairs, line_no)?;
                let parent = explicit_parent.or(builder.branches[builder.current].head);
                builder.add_commit(CommitSpec {
                    line_no,
                    explicit_id: None,
                    tag,
                    kind,
                    parent,
                    second_parent: None,
                    cherry_from: Some(source),
                })?;
            }
            _ => {
                return Err(format!(
                    "Line {line_no}: unknown gitGraph command '{command}'"
                ));
            }
        }
    }
    Ok(GitGraph {
        orientation: builder.orientation,
        branches: builder.branches,
        commits: builder.commits,
    })
}

fn num(value: f64) -> String {
    if !value.is_finite() {
        return "0".into();
    }
    let rounded = (value * 1000.0).round() / 1000.0;
    if rounded == 0.0 {
        return "0".into();
    }
    if (rounded - rounded.round()).abs() < 1e-9 {
        format!("{rounded:.0}")
    } else {
        let text = format!("{rounded:.3}");
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

fn cubic_path(from: (f64, f64), to: (f64, f64), orientation: Orientation) -> String {
    let (c1, c2) = match orientation {
        Orientation::Lr => {
            let mid_x = (from.0 + to.0) / 2.0;
            ((mid_x, from.1), (mid_x, to.1))
        }
        Orientation::Tb | Orientation::Bt => {
            let mid_y = (from.1 + to.1) / 2.0;
            ((from.0, mid_y), (to.0, mid_y))
        }
    };
    format!(
        "M {} {} C {} {}, {} {}, {} {}",
        num(from.0),
        num(from.1),
        num(c1.0),
        num(c1.1),
        num(c2.0),
        num(c2.1),
        num(to.0),
        num(to.1)
    )
}

#[allow(clippy::too_many_arguments)]
fn write_edge(
    out: &mut String,
    from: (f64, f64),
    to: (f64, f64),
    orientation: Orientation,
    kind: &str,
    color: &str,
    faded: bool,
    dashed: bool,
    from_id: &str,
    to_id: &str,
) {
    let path = cubic_path(from, to, orientation);
    write!(
        out,
        r#"<path class="gitgraph-edge" data-kind="{}" data-from="{}" data-to="{}" d="{path}" fill="none" stroke="{color}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round""#,
        escape(kind),
        escape(from_id),
        escape(to_id)
    )
    .unwrap();
    if dashed {
        out.push_str(r#" stroke-dasharray="5 4""#);
    }
    if faded {
        out.push_str(r#" opacity="0.85""#);
    }
    out.push_str("/>");
}

/// Render a git graph to a self-contained static SVG.
pub fn render(source: &str, options: &RenderOptions) -> Result<String, String> {
    if source.len() > MAX_INPUT_BYTES {
        return Err("Git graph exceeds the 64 KiB input limit".into());
    }
    if !options.padding.is_finite() || !(0.0..=10_000.0).contains(&options.padding) {
        return Err("Padding must be finite and between 0 and 10000 pixels".into());
    }
    let mut graph = parse(source)?;
    let p = theme::resolve(&options.colors)?;
    let accent = options.colors.accent.as_deref().unwrap_or("#3b82f6");
    let padding = options.padding;

    let mut branch_order: Vec<usize> = (0..graph.branches.len()).collect();
    branch_order.sort_by_key(|&index| {
        let branch = &graph.branches[index];
        (
            branch.order.unwrap_or(branch.insertion_index as i64),
            branch.insertion_index,
        )
    });
    for (lane, &index) in branch_order.iter().enumerate() {
        graph.branches[index].lane = lane;
    }
    let colors: Vec<String> = (0..graph.branches.len())
        .map(|lane| series_color(lane, accent, &p.bg))
        .collect::<Result<_, _>>()?;

    let label_widths: Vec<f64> = graph
        .commits
        .iter()
        .map(|commit| measure_text_width(&commit.id, LABEL_FONT_SIZE, LABEL_FONT_WEIGHT))
        .collect();
    let tag_widths: Vec<Option<f64>> = graph
        .commits
        .iter()
        .map(|commit| {
            commit
                .tag
                .as_ref()
                .map(|tag| measure_text_width(tag, TAG_FONT_SIZE, TAG_FONT_WEIGHT) + 16.0)
        })
        .collect();
    let max_label_width = label_widths.iter().copied().fold(0.0_f64, f64::max);
    let max_tag_width = tag_widths.iter().flatten().copied().fold(0.0_f64, f64::max);
    let max_text_width = max_label_width.max(max_tag_width);
    let max_name_width = graph
        .branches
        .iter()
        .map(|branch| measure_text_width(&branch.name, BADGE_FONT_SIZE, BADGE_FONT_WEIGHT))
        .fold(0.0_f64, f64::max);
    let badge_col_width = max_name_width + 24.0;

    let branch_count = graph.branches.len();
    let commit_count = graph.commits.len();
    let mut positions = Vec::with_capacity(commit_count);
    let (width, height, plot_left, plot_top, step_x, step_y) = match graph.orientation {
        Orientation::Lr => {
            let step_x = 110.0_f64.max(max_text_width + 24.0);
            let step_y = 100.0_f64;
            let plot_left = padding + badge_col_width + 28.0 + max_text_width / 2.0;
            let plot_top = padding + 34.0;
            for (index, commit) in graph.commits.iter().enumerate() {
                let lane = graph.branches[commit.branch].lane;
                positions.push((
                    plot_left + index as f64 * step_x,
                    plot_top + lane as f64 * step_y,
                ));
            }
            let last_x = if commit_count == 0 {
                plot_left + 40.0
            } else {
                plot_left + (commit_count - 1) as f64 * step_x
            };
            let width = last_x + max_text_width / 2.0 + padding + 16.0;
            let last_lane_y = plot_top + (branch_count - 1) as f64 * step_y;
            let height = last_lane_y + 14.0 + TAG_HEIGHT + padding + 10.0;
            (width, height, plot_left, plot_top, step_x, step_y)
        }
        Orientation::Tb | Orientation::Bt => {
            let step_y = 72.0_f64;
            let step_x = 130.0_f64.max(max_text_width + 48.0);
            let plot_left = padding + badge_col_width + 28.0;
            let plot_top = padding + 18.0;
            for (index, commit) in graph.commits.iter().enumerate() {
                let lane = graph.branches[commit.branch].lane;
                let y = match graph.orientation {
                    Orientation::Tb => plot_top + index as f64 * step_y,
                    Orientation::Bt => {
                        plot_top + (commit_count.saturating_sub(1) - index) as f64 * step_y
                    }
                    Orientation::Lr => unreachable!(),
                };
                positions.push((plot_left + lane as f64 * step_x, y));
            }
            let last_lane_x = plot_left + (branch_count - 1) as f64 * step_x;
            let width = last_lane_x + (14.0 + max_text_width).max(24.0) + padding + 16.0;
            let commit_bottom = if commit_count == 0 {
                plot_top + 24.0
            } else {
                plot_top + (commit_count - 1) as f64 * step_y + 4.0 + TAG_HEIGHT + 12.0
            };
            let badge_stack_height =
                branch_count as f64 * BADGE_HEIGHT + branch_count.saturating_sub(1) as f64 * 10.0;
            let height = (commit_bottom + padding)
                .max(padding * 2.0 + badge_stack_height + 12.0)
                .max(48.0);
            (width, height, plot_left, plot_top, step_x, step_y)
        }
    };
    if !width.is_finite()
        || !height.is_finite()
        || width <= 0.0
        || height <= 0.0
        || positions
            .iter()
            .any(|(x, y)| !x.is_finite() || !y.is_finite())
    {
        return Err("Git graph layout produced non-finite dimensions".into());
    }

    let mut out = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" class="gitgraph" data-orientation="{}" width="{}" height="{}" viewBox="0 0 {} {}" font-family="{}, system-ui, sans-serif">"#,
        graph.orientation.as_str(),
        num(width),
        num(height),
        num(width),
        num(height),
        escape(&options.font)
    );
    if !options.transparent {
        write!(out, r#"<rect width="100%" height="100%" fill="{}"/>"#, p.bg).unwrap();
    }

    let guide_stroke = mix(&p.bg, &p.line, 0.25)?;
    for (branch_index, branch) in graph.branches.iter().enumerate() {
        let points: Vec<(f64, f64)> = graph
            .commits
            .iter()
            .enumerate()
            .filter(|(_, commit)| commit.branch == branch_index)
            .filter_map(|(index, _)| positions.get(index).copied())
            .collect();
        if points.is_empty() {
            continue;
        }
        let (x1, y1, x2, y2) = match graph.orientation {
            Orientation::Lr => {
                let y = plot_top + branch.lane as f64 * step_y;
                let min_x = points
                    .iter()
                    .map(|point| point.0)
                    .fold(f64::INFINITY, f64::min);
                let max_x = points
                    .iter()
                    .map(|point| point.0)
                    .fold(f64::NEG_INFINITY, f64::max);
                if (max_x - min_x).abs() < 1e-6 {
                    (min_x - 16.0, y, max_x + 16.0, y)
                } else {
                    (min_x, y, max_x, y)
                }
            }
            Orientation::Tb | Orientation::Bt => {
                let x = plot_left + branch.lane as f64 * step_x;
                let min_y = points
                    .iter()
                    .map(|point| point.1)
                    .fold(f64::INFINITY, f64::min);
                let max_y = points
                    .iter()
                    .map(|point| point.1)
                    .fold(f64::NEG_INFINITY, f64::max);
                if (max_y - min_y).abs() < 1e-6 {
                    let top = (min_y - 16.0).max(padding);
                    let bottom = (max_y + 16.0).min(height - padding);
                    if bottom <= top {
                        continue;
                    }
                    (x, top, x, bottom)
                } else {
                    (x, min_y, x, max_y)
                }
            }
        };
        write!(
            out,
            r#"<line class="gitgraph-lane" data-branch="{}" x1="{}" y1="{}" x2="{}" y2="{}" stroke="{guide_stroke}" stroke-width="1.2" stroke-dasharray="4 5" stroke-linecap="round"/>"#,
            escape(&branch.name),
            num(x1),
            num(y1),
            num(x2),
            num(y2)
        )
        .unwrap();
    }

    for (index, commit) in graph.commits.iter().enumerate() {
        let to = positions[index];
        if let Some(parent) = commit.parent {
            let from = positions[parent];
            let parent_branch = graph.commits[parent].branch;
            let (kind, color_branch) = if parent_branch != commit.branch {
                ("branch", parent_branch)
            } else {
                ("normal", commit.branch)
            };
            let color = &colors[graph.branches[color_branch].lane];
            write_edge(
                &mut out,
                from,
                to,
                graph.orientation,
                kind,
                color,
                kind != "normal",
                false,
                &graph.commits[parent].id,
                &commit.id,
            );
        }
        if let Some(second) = commit.second_parent {
            let from = positions[second];
            let color = &colors[graph.branches[graph.commits[second].branch].lane];
            write_edge(
                &mut out,
                from,
                to,
                graph.orientation,
                "merge",
                color,
                true,
                false,
                &graph.commits[second].id,
                &commit.id,
            );
        }
        if let Some(source) = commit.cherry_from {
            let from = positions[source];
            let color = &colors[graph.branches[graph.commits[source].branch].lane];
            write_edge(
                &mut out,
                from,
                to,
                graph.orientation,
                "cherry-pick",
                color,
                true,
                true,
                &graph.commits[source].id,
                &commit.id,
            );
        }
    }

    for branch in &graph.branches {
        let color = &colors[branch.lane];
        let fill = mix(&p.bg, color, 0.18)?;
        let stroke = mix(&p.bg, color, 0.6)?;
        let text_color = readable_on(&fill, &p)?;
        let badge_y = match graph.orientation {
            Orientation::Lr => plot_top + branch.lane as f64 * step_y - BADGE_HEIGHT / 2.0,
            Orientation::Tb | Orientation::Bt => {
                padding + branch.lane as f64 * (BADGE_HEIGHT + 10.0)
            }
        };
        let badge_x = padding;
        write!(
            out,
            r#"<g class="gitgraph-branch" data-branch="{}"><rect x="{}" y="{}" width="{}" height="{BADGE_HEIGHT}" rx="11" ry="11" fill="{fill}" stroke="{stroke}" stroke-width="1"/>"#,
            escape(&branch.name),
            num(badge_x),
            num(badge_y),
            num(badge_col_width)
        )
        .unwrap();
        out.push_str(&plain_text(
            &branch.name,
            badge_x + badge_col_width / 2.0,
            badge_y + BADGE_HEIGHT / 2.0,
            BADGE_FONT_SIZE,
            BADGE_FONT_WEIGHT,
            &text_color,
            "middle",
        ));
        out.push_str("</g>");
    }

    for (index, commit) in graph.commits.iter().enumerate() {
        let (x, y) = positions[index];
        let branch = &graph.branches[commit.branch];
        let color = &colors[branch.lane];
        let merge = commit.is_merge();
        write!(
            out,
            r#"<g class="gitgraph-commit" data-id="{}" data-branch="{}" data-type="{}" data-merge="{}""#,
            escape(&commit.id),
            escape(&branch.name),
            commit.kind.as_str(),
            if merge { "true" } else { "false" }
        )
        .unwrap();
        if let Some(source) = commit.cherry_from {
            write!(
                out,
                r#" data-cherry-pick="{}""#,
                escape(&graph.commits[source].id)
            )
            .unwrap();
        }
        out.push('>');
        if merge {
            write!(
                out,
                r#"<circle class="gitgraph-marker marker-merge" cx="{}" cy="{}" r="6.5" fill="{}" stroke="{color}" stroke-width="1.8"/><circle cx="{}" cy="{}" r="2.8" fill="{color}" stroke="none"/>"#,
                num(x),
                num(y),
                p.bg,
                num(x),
                num(y)
            )
            .unwrap();
        } else {
            match commit.kind {
                CommitKind::Highlight => {
                    write!(
                        out,
                        r#"<rect class="gitgraph-marker marker-highlight" x="{}" y="{}" width="10" height="10" rx="1.5" ry="1.5" fill="{color}" stroke="{}" stroke-width="1.5"/>"#,
                        num(x - 5.0),
                        num(y - 5.0),
                        p.bg
                    )
                    .unwrap();
                }
                CommitKind::Reverse => {
                    let fill = mix(&p.bg, color, 0.14)?;
                    write!(
                        out,
                        r#"<circle class="gitgraph-marker marker-reverse" cx="{}" cy="{}" r="5.5" fill="{fill}" stroke="{color}" stroke-width="1.8"/><line x1="{}" y1="{}" x2="{}" y2="{}" stroke="{color}" stroke-width="1.6" stroke-linecap="round"/><line x1="{}" y1="{}" x2="{}" y2="{}" stroke="{color}" stroke-width="1.6" stroke-linecap="round"/>"#,
                        num(x),
                        num(y),
                        num(x - 3.0),
                        num(y - 3.0),
                        num(x + 3.0),
                        num(y + 3.0),
                        num(x - 3.0),
                        num(y + 3.0),
                        num(x + 3.0),
                        num(y - 3.0)
                    )
                    .unwrap();
                }
                CommitKind::Normal => {
                    write!(
                        out,
                        r#"<circle class="gitgraph-marker marker-normal" cx="{}" cy="{}" r="5" fill="{color}" stroke="{}" stroke-width="1.5"/>"#,
                        num(x),
                        num(y),
                        p.bg
                    )
                    .unwrap();
                }
            }
        }
        match graph.orientation {
            Orientation::Lr => {
                out.push_str(&plain_text(
                    &commit.id,
                    x,
                    y - 16.0 - LABEL_FONT_SIZE * 0.35,
                    LABEL_FONT_SIZE,
                    LABEL_FONT_WEIGHT,
                    &p.text,
                    "middle",
                ));
            }
            Orientation::Tb | Orientation::Bt => {
                out.push_str(&plain_text(
                    &commit.id,
                    x + 14.0,
                    y - 2.0 - LABEL_FONT_SIZE * 0.35,
                    LABEL_FONT_SIZE,
                    LABEL_FONT_WEIGHT,
                    &p.text,
                    "start",
                ));
            }
        }
        if let Some(tag) = &commit.tag {
            let pill_w = tag_widths[index]
                .unwrap_or_else(|| measure_text_width(tag, TAG_FONT_SIZE, TAG_FONT_WEIGHT) + 16.0);
            let fill = mix(&p.bg, color, 0.20)?;
            let stroke = mix(&p.bg, color, 0.65)?;
            let text_color = readable_on(&fill, &p)?;
            let (pill_x, pill_top) = match graph.orientation {
                Orientation::Lr => (x - pill_w / 2.0, y + 14.0),
                Orientation::Tb | Orientation::Bt => (x + 14.0, y + 4.0),
            };
            write!(
                out,
                r#"<g class="gitgraph-tag" data-tag="{}"><rect x="{}" y="{}" width="{}" height="{TAG_HEIGHT}" rx="9" ry="9" fill="{fill}" stroke="{stroke}" stroke-width="1"/>"#,
                escape(tag),
                num(pill_x),
                num(pill_top),
                num(pill_w)
            )
            .unwrap();
            out.push_str(&plain_text(
                tag,
                pill_x + pill_w / 2.0,
                pill_top + TAG_HEIGHT / 2.0,
                TAG_FONT_SIZE,
                TAG_FONT_WEIGHT,
                &text_color,
                "middle",
            ));
            out.push_str("</g>");
        }
        out.push_str("</g>");
    }
    out.push_str("</svg>");
    Ok(out)
}
