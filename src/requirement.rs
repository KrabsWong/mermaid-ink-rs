//! Native requirement diagram renderer (SysML-style requirement cards).
use crate::{
    RenderOptions,
    metrics::{measure_text_width, wrap_text},
    render::{escape, plain_text, rounded_polyline_path},
    theme::{self, Palette},
    types::Point,
    xychart::{mix, series_color},
};
use regex::Regex;
use serde_json::json;
use std::{
    collections::{HashMap, HashSet},
    fmt::Write,
    sync::LazyLock,
};

const MAX_INPUT_BYTES: usize = 65_536;
const MAX_NODES: usize = 200;
const MAX_RELATIONSHIPS: usize = 300;
const MAX_FIELDS: usize = 12;

const CARD_PAD_X: f64 = 14.0;
const CARD_PAD_TOP: f64 = 12.0;
const CARD_PAD_BOTTOM: f64 = 12.0;
const CARD_MIN_WIDTH: f64 = 176.0;
const MAX_TEXT_WIDTH: f64 = 216.0;
const STEREO_SIZE: f64 = 10.0;
const STEREO_LINE: f64 = 13.0;
const TITLE_SIZE: f64 = 13.0;
const TITLE_WEIGHT: u16 = 700;
const TITLE_LINE: f64 = TITLE_SIZE * 1.3;
const FIELD_LABEL_SIZE: f64 = 8.5;
const FIELD_LABEL_LINE: f64 = 11.0;
const FIELD_VALUE_SIZE: f64 = 10.5;
const FIELD_VALUE_LINE: f64 = FIELD_VALUE_SIZE * 1.3;
const FIELD_GAP: f64 = 6.0;
const PILL_SIZE: f64 = 9.5;
const PILL_HEIGHT: f64 = 20.0;

static FORWARD_REL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\S+)\s*-\s*([A-Za-z]+)\s*->\s*(\S+)$").unwrap());
static REVERSE_REL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\S+)\s*<-\s*([A-Za-z]+)\s*-\s*(\S+)$").unwrap());

const RELATIONS: [&str; 7] = [
    "contains",
    "copies",
    "derives",
    "satisfies",
    "verifies",
    "refines",
    "traces",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NodeKind {
    Requirement,
    FunctionalRequirement,
    InterfaceRequirement,
    PerformanceRequirement,
    PhysicalRequirement,
    DesignConstraint,
    Element,
}

impl NodeKind {
    fn parse(keyword: &str) -> Option<Self> {
        if keyword.eq_ignore_ascii_case("requirement") {
            Some(Self::Requirement)
        } else if keyword.eq_ignore_ascii_case("functionalRequirement") {
            Some(Self::FunctionalRequirement)
        } else if keyword.eq_ignore_ascii_case("interfaceRequirement") {
            Some(Self::InterfaceRequirement)
        } else if keyword.eq_ignore_ascii_case("performanceRequirement") {
            Some(Self::PerformanceRequirement)
        } else if keyword.eq_ignore_ascii_case("physicalRequirement") {
            Some(Self::PhysicalRequirement)
        } else if keyword.eq_ignore_ascii_case("designConstraint") {
            Some(Self::DesignConstraint)
        } else if keyword.eq_ignore_ascii_case("element") {
            Some(Self::Element)
        } else {
            None
        }
    }

    fn keyword(self) -> &'static str {
        match self {
            Self::Requirement => "requirement",
            Self::FunctionalRequirement => "functionalRequirement",
            Self::InterfaceRequirement => "interfaceRequirement",
            Self::PerformanceRequirement => "performanceRequirement",
            Self::PhysicalRequirement => "physicalRequirement",
            Self::DesignConstraint => "designConstraint",
            Self::Element => "element",
        }
    }

    fn is_element(self) -> bool {
        self == Self::Element
    }

    fn stereotype(self) -> &'static str {
        if self.is_element() {
            "<<Element>>"
        } else {
            "<<Requirement>>"
        }
    }

    fn accent_index(self) -> usize {
        if self.is_element() { 1 } else { 0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Risk {
    Low,
    Medium,
    High,
}

impl Risk {
    fn parse(value: &str) -> Result<Self, String> {
        if value.eq_ignore_ascii_case("low") {
            Ok(Self::Low)
        } else if value.eq_ignore_ascii_case("medium") {
            Ok(Self::Medium)
        } else if value.eq_ignore_ascii_case("high") {
            Ok(Self::High)
        } else {
            Err(format!(
                "invalid risk '{value}' (expected low, medium, or high)"
            ))
        }
    }

    fn color(self) -> &'static str {
        match self {
            Self::Low => "#22c55e",
            Self::Medium => "#d97706",
            Self::High => "#ef4444",
        }
    }
}

#[derive(Clone, Debug)]
struct NodeSpec {
    id: String,
    kind: NodeKind,
    fields: Vec<(String, String)>,
    risk: Option<Risk>,
}

#[derive(Clone, Debug)]
struct Relationship {
    from: String,
    to: String,
    kind: String,
}

#[derive(Clone, Debug)]
struct Diagram {
    nodes: Vec<NodeSpec>,
    relationships: Vec<Relationship>,
}

#[derive(Default)]
struct BlockFields {
    fields: Vec<(String, String)>,
    seen: Vec<String>,
    risk: Option<Risk>,
}

impl BlockFields {
    fn insert(
        &mut self,
        kind: NodeKind,
        key: &str,
        value: &str,
        line_no: usize,
    ) -> Result<(), String> {
        if value.is_empty() {
            return Err(format!("Line {line_no}: field '{key}' cannot be empty"));
        }
        let normalized = key.to_ascii_lowercase().replace('_', "");
        let canonical = if kind.is_element() {
            match normalized.as_str() {
                "type" => "type",
                "docref" => "docref",
                _ => {
                    return Err(format!(
                        "Line {line_no}: unsupported element field '{key}' (expected type or docref)"
                    ));
                }
            }
        } else {
            match normalized.as_str() {
                "id" => "id",
                "text" => "text",
                "risk" => "risk",
                "verifymethod" => "verifymethod",
                _ => {
                    return Err(format!(
                        "Line {line_no}: unsupported requirement field '{key}' (expected id, text, risk, or verifymethod)"
                    ));
                }
            }
        };
        if self.seen.iter().any(|k| k == canonical) {
            return Err(format!("Line {line_no}: duplicate field '{canonical}'"));
        }
        if self.fields.len() >= MAX_FIELDS {
            return Err(format!("Line {line_no}: too many fields in block"));
        }
        self.seen.push(canonical.to_string());
        if canonical == "risk" {
            self.risk = Some(Risk::parse(value).map_err(|e| format!("Line {line_no}: {e}"))?);
        }
        self.fields.push((canonical.to_string(), value.to_string()));
        Ok(())
    }
}

struct BlockBuilder {
    id: String,
    kind: NodeKind,
    fields: BlockFields,
    line_no: usize,
}

fn parse_block_header(line: &str, line_no: usize) -> Result<Option<(NodeKind, String)>, String> {
    let Some(head) = line.strip_suffix('{') else {
        return Ok(None);
    };
    let body = head.trim();
    if body.is_empty() {
        return Err(format!(
            "Line {line_no}: missing block declaration before '{{'"
        ));
    }
    let mut parts = body.split_whitespace();
    let keyword = parts.next().unwrap_or("");
    let name = parts.next().unwrap_or("");
    if parts.next().is_some() {
        return Err(format!("Line {line_no}: unexpected tokens in block header"));
    }
    let Some(kind) = NodeKind::parse(keyword) else {
        return Err(format!(
            "Line {line_no}: unsupported block type '{keyword}'"
        ));
    };
    if name.is_empty() || name.contains(['{', '}']) {
        return Err(format!("Line {line_no}: block name is required"));
    }
    Ok(Some((kind, name.to_string())))
}

fn parse_relationship(line: &str) -> Result<Option<Relationship>, String> {
    if let Some(caps) = FORWARD_REL.captures(line) {
        let raw_kind = caps.get(2).unwrap().as_str();
        let kind = raw_kind.to_ascii_lowercase();
        if !RELATIONS.contains(&kind.as_str()) {
            return Err(format!("Unsupported relationship type '{raw_kind}'"));
        }
        return Ok(Some(Relationship {
            from: caps[1].to_string(),
            to: caps[3].to_string(),
            kind,
        }));
    }
    if let Some(caps) = REVERSE_REL.captures(line) {
        let raw_kind = caps.get(2).unwrap().as_str();
        let kind = raw_kind.to_ascii_lowercase();
        if !RELATIONS.contains(&kind.as_str()) {
            return Err(format!("Unsupported relationship type '{raw_kind}'"));
        }
        return Ok(Some(Relationship {
            from: caps[3].to_string(),
            to: caps[1].to_string(),
            kind,
        }));
    }
    Ok(None)
}

fn parse(source: &str) -> Result<Diagram, String> {
    if source.len() > MAX_INPUT_BYTES {
        return Err("Requirement diagram exceeds the 64 KiB input limit".into());
    }
    let mut lines = source
        .lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty() && !line.trim().starts_with("%%"));
    let Some((header_no, header)) = lines.next() else {
        return Err("Expected requirementDiagram header".into());
    };
    if !header.trim().eq_ignore_ascii_case("requirementDiagram") {
        return Err(format!(
            "Line {}: expected requirementDiagram header",
            header_no + 1
        ));
    }

    let mut nodes = Vec::new();
    let mut relationships = Vec::new();
    let mut declared = HashSet::new();
    let mut current: Option<BlockBuilder> = None;

    for (line_no, raw_line) in lines {
        let line_no = line_no + 1;
        let line = raw_line.trim();
        if current.is_some() {
            if line == "}" {
                let finished = current.take().unwrap();
                if nodes.len() >= MAX_NODES {
                    return Err(format!(
                        "Line {line_no}: requirement diagram supports at most {MAX_NODES} blocks"
                    ));
                }
                nodes.push(NodeSpec {
                    id: finished.id,
                    kind: finished.kind,
                    fields: finished.fields.fields,
                    risk: finished.fields.risk,
                });
                continue;
            }
            let block = current.as_mut().unwrap();
            if line == "{" || line.ends_with('{') {
                return Err(format!(
                    "Line {line_no}: nested requirement blocks are not supported"
                ));
            }
            let Some((raw_key, raw_value)) = line.split_once(':') else {
                return Err(format!(
                    "Line {line_no}: expected 'key: value' inside {} block",
                    block.kind.keyword()
                ));
            };
            let key = raw_key.trim();
            if key.is_empty() || key.contains(char::is_whitespace) {
                return Err(format!("Line {line_no}: invalid field name '{key}'"));
            }
            block
                .fields
                .insert(block.kind, key, raw_value.trim(), line_no)?;
            continue;
        }

        if line == "}" {
            return Err(format!("Line {line_no}: unexpected closing brace"));
        }
        if line.ends_with('{') {
            let (kind, id) = parse_block_header(line, line_no)?
                .ok_or_else(|| format!("Line {line_no}: invalid block header"))?;
            if !declared.insert(id.clone()) {
                return Err(format!("Line {line_no}: duplicate block id '{id}'"));
            }
            current = Some(BlockBuilder {
                id,
                kind,
                fields: BlockFields::default(),
                line_no,
            });
            continue;
        }
        if let Some(rel) = parse_relationship(line).map_err(|e| format!("Line {line_no}: {e}"))? {
            if relationships.len() >= MAX_RELATIONSHIPS {
                return Err(format!(
                    "Line {line_no}: requirement diagram supports at most {MAX_RELATIONSHIPS} relationships"
                ));
            }
            relationships.push(rel);
            continue;
        }
        return Err(format!(
            "Line {line_no}: unsupported requirement syntax: {line}"
        ));
    }

    if let Some(block) = current {
        return Err(format!(
            "Line {}: unclosed {} block '{}'",
            block.line_no,
            block.kind.keyword(),
            block.id
        ));
    }
    if nodes.is_empty() {
        return Err("Requirement diagram is empty".into());
    }
    let node_ids: HashSet<&str> = nodes.iter().map(|n| n.id.as_str()).collect();
    for rel in &relationships {
        if !node_ids.contains(rel.from.as_str()) {
            return Err(format!(
                "Relationship references unknown block '{}'",
                rel.from
            ));
        }
        if !node_ids.contains(rel.to.as_str()) {
            return Err(format!(
                "Relationship references unknown block '{}'",
                rel.to
            ));
        }
    }
    Ok(Diagram {
        nodes,
        relationships,
    })
}

#[derive(Clone)]
struct CardLayout {
    width: f64,
    height: f64,
    stereotype: &'static str,
    title_lines: Vec<String>,
    fields: Vec<(String, Vec<String>)>,
    risk: Option<Risk>,
    kind: NodeKind,
}

fn card_layout(node: &NodeSpec) -> CardLayout {
    let title_lines = wrap_text(&node.id, MAX_TEXT_WIDTH, TITLE_SIZE, TITLE_WEIGHT);
    let fields: Vec<(String, Vec<String>)> = node
        .fields
        .iter()
        .map(|(key, value)| {
            (
                key.clone(),
                wrap_text(value, MAX_TEXT_WIDTH, FIELD_VALUE_SIZE, 400),
            )
        })
        .collect();
    let mut width = measure_text_width(node.kind.stereotype(), STEREO_SIZE, 600)
        .max(CARD_MIN_WIDTH - 2.0 * CARD_PAD_X);
    for line in &title_lines {
        width = width.max(measure_text_width(line, TITLE_SIZE, TITLE_WEIGHT));
    }
    for (key, lines) in &fields {
        width = width.max(measure_text_width(key, FIELD_LABEL_SIZE, 600));
        for line in lines {
            width = width.max(measure_text_width(line, FIELD_VALUE_SIZE, 400));
        }
    }
    let width = (width + 2.0 * CARD_PAD_X).max(CARD_MIN_WIDTH);

    let mut height =
        CARD_PAD_TOP + STEREO_LINE + 4.0 + title_lines.len() as f64 * TITLE_LINE + 8.0 + 8.0;
    if fields.is_empty() {
        height += 8.0;
    } else {
        for (_, lines) in &fields {
            height += FIELD_LABEL_LINE + lines.len() as f64 * FIELD_VALUE_LINE + FIELD_GAP;
        }
        height -= FIELD_GAP;
    }
    height += CARD_PAD_BOTTOM;

    CardLayout {
        width,
        height,
        stereotype: node.kind.stereotype(),
        title_lines,
        fields,
        risk: node.risk,
        kind: node.kind,
    }
}

fn unique_root_id(ids: &[&str]) -> String {
    let mut root = String::from("root");
    while ids.iter().any(|id| *id == root) {
        root.push('_');
    }
    root
}

fn elk_input(diagram: &Diagram, layouts: &[CardLayout], padding: f64) -> serde_json::Value {
    let ids: Vec<&str> = diagram.nodes.iter().map(|n| n.id.as_str()).collect();
    let root_id = unique_root_id(&ids);
    let children: Vec<_> = diagram
        .nodes
        .iter()
        .zip(layouts)
        .map(|(node, layout)| {
            json!({
                "id": node.id,
                "width": layout.width,
                "height": layout.height
            })
        })
        .collect();
    let edges: Vec<_> = diagram
        .relationships
        .iter()
        .enumerate()
        .map(|(index, rel)| {
            let text = format!("<<{}>>", rel.kind);
            let width = measure_text_width(&text, PILL_SIZE, 600) + 14.0;
            json!({
                "id": format!("e{index}"),
                "sources": [rel.from],
                "targets": [rel.to],
                "labels": [{
                    "text": text,
                    "width": width,
                    "height": PILL_HEIGHT
                }]
            })
        })
        .collect();
    json!({
        "id": root_id,
        "layoutOptions": {
            "elk.algorithm": "layered",
            "elk.direction": "RIGHT",
            "elk.edgeRouting": "ORTHOGONAL",
            "elk.edgeLabels.placement": "CENTER",
            "elk.spacing.nodeNode": "48",
            "elk.layered.spacing.nodeNodeBetweenLayers": "92",
            "elk.spacing.edgeEdge": "14",
            "elk.layered.spacing.edgeEdgeBetweenLayers": "14",
            "elk.layered.spacing.edgeNodeBetweenLayers": "24",
            "elk.layered.nodePlacement.bk.fixedAlignment": "BALANCED",
            "elk.contentAlignment": "H_CENTER V_CENTER",
            "elk.padding": format!(
                "[top={padding},left={padding},bottom={padding},right={padding}]"
            )
        },
        "children": children,
        "edges": edges
    })
}

fn number(value: &serde_json::Value, key: &str) -> Result<f64, String> {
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
    value: &serde_json::Value,
    parent_x: f64,
    parent_y: f64,
    out: &mut HashMap<String, Rect>,
    offsets: &mut HashMap<String, Point>,
) {
    let x = parent_x + number(value, "x").unwrap_or(0.0);
    let y = parent_y + number(value, "y").unwrap_or(0.0);
    if let Some(id) = value["id"].as_str() {
        out.insert(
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
            collect_geometry(child, x, y, out, offsets);
        }
    }
}

fn section_points(section: &serde_json::Value, origin: Point) -> Result<Vec<Point>, String> {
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
    value: &serde_json::Value,
    parent_x: f64,
    parent_y: f64,
    offsets: &HashMap<String, Point>,
    out: &mut Vec<Option<Vec<Point>>>,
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
            if index >= out.len() {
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
                out[index] = Some(route);
            }
        }
    }
    if let Some(children) = value["children"].as_array() {
        for child in children {
            collect_edges(child, x, y, offsets, out)?;
        }
    }
    Ok(())
}

fn midpoint(points: &[Point]) -> Point {
    if points.is_empty() {
        return Point { x: 0.0, y: 0.0 };
    }
    let total: f64 = points
        .windows(2)
        .map(|p| (p[1].x - p[0].x).hypot(p[1].y - p[0].y))
        .sum();
    if total <= 1e-9 {
        return points[0];
    }
    let mut walked = 0.0;
    for pair in points.windows(2) {
        let dx = pair[1].x - pair[0].x;
        let dy = pair[1].y - pair[0].y;
        let len = dx.hypot(dy);
        if walked + len >= total / 2.0 {
            let t = if len > 0.0 {
                (total / 2.0 - walked) / len
            } else {
                0.0
            };
            return Point {
                x: pair[0].x + dx * t,
                y: pair[0].y + dy * t,
            };
        }
        walked += len;
    }
    *points.last().unwrap()
}

struct Layout {
    width: f64,
    height: f64,
    rects: Vec<Rect>,
    routes: Vec<Vec<Point>>,
}

fn layout_diagram(
    diagram: &Diagram,
    layouts: &[CardLayout],
    padding: f64,
) -> Result<Layout, String> {
    let input = elk_input(diagram, layouts, padding);
    let raw = crate::elk::layout_value(input)?;
    let mut width = number(&raw, "width")?;
    let mut height = number(&raw, "height")?;
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return Err("Requirement diagram layout produced an invalid size".into());
    }
    let mut geometry = HashMap::new();
    let mut offsets = HashMap::new();
    collect_geometry(&raw, 0.0, 0.0, &mut geometry, &mut offsets);
    let mut rects = Vec::with_capacity(diagram.nodes.len());
    for node in &diagram.nodes {
        let rect = geometry
            .get(&node.id)
            .cloned()
            .ok_or_else(|| format!("Missing layout for block '{}'", node.id))?;
        width = width.max(rect.x + rect.width + padding);
        height = height.max(rect.y + rect.height + padding);
        rects.push(rect);
    }
    let mut routes: Vec<Option<Vec<Point>>> = vec![None; diagram.relationships.len()];
    collect_edges(&raw, 0.0, 0.0, &offsets, &mut routes)?;
    let mut resolved = Vec::with_capacity(routes.len());
    for (index, route) in routes.into_iter().enumerate() {
        let rel = &diagram.relationships[index];
        let route = route.ok_or_else(|| {
            format!(
                "Missing layout route for relationship {} -> {}",
                rel.from, rel.to
            )
        })?;
        for point in &route {
            width = width.max(point.x + padding);
            height = height.max(point.y + padding);
        }
        resolved.push(route);
    }
    Ok(Layout {
        width: width.ceil(),
        height: height.ceil(),
        rects,
        routes: resolved,
    })
}

fn root_svg(width: f64, height: f64, options: &RenderOptions, p: &Palette) -> String {
    let mut out = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" class="requirement-diagram" width="{width}" height="{height}" viewBox="0 0 {width} {height}" font-family="{}, system-ui, sans-serif">"#,
        escape(&options.font)
    );
    if !options.transparent {
        write!(out, r#"<rect width="100%" height="100%" fill="{}"/>"#, p.bg).unwrap();
    }
    out
}

fn risk_color(risk: Risk, p: &Palette) -> Result<String, String> {
    mix(&p.bg, risk.color(), 0.85)
}

fn render_card(
    out: &mut String,
    node: &NodeSpec,
    layout: &CardLayout,
    rect: &Rect,
    p: &Palette,
) -> Result<(), String> {
    let accent = series_color(layout.kind.accent_index(), &p.arrow, &p.bg)?;
    let fill = mix(&p.bg, &accent, 0.035)?;
    let stroke = mix(&p.bg, &p.text, 0.24)?;
    let (x, y, w, h) = (rect.x, rect.y, rect.width, rect.height);
    write!(
        out,
        r#"<g class="requirement-node" data-id="{}" data-kind="{}"><title>{} {}</title>"#,
        escape(&node.id),
        escape(layout.kind.keyword()),
        escape(layout.kind.keyword()),
        escape(&node.id)
    )
    .unwrap();
    write!(
        out,
        r#"<rect class="requirement-card" x="{x}" y="{y}" width="{w}" height="{h}" rx="7" ry="7" fill="{fill}" stroke="{stroke}" stroke-width="1.1"/>"#
    )
    .unwrap();
    write!(
        out,
        r#"<rect x="{}" y="{}" width="3" height="{}" rx="1.5" ry="1.5" fill="{accent}"/>"#,
        x + 4.0,
        y + 10.0,
        (h - 20.0).max(2.0)
    )
    .unwrap();

    let mut cursor = y + CARD_PAD_TOP;
    let stereo_center = cursor + STEREO_LINE / 2.0;
    out.push_str(&plain_text(
        layout.stereotype,
        x + w / 2.0,
        stereo_center,
        STEREO_SIZE,
        600,
        &p.text_muted,
        "middle",
    ));
    cursor += STEREO_LINE + 4.0;

    let title_height = layout.title_lines.len() as f64 * TITLE_LINE;
    out.push_str(&plain_text(
        &layout.title_lines.join("\n"),
        x + w / 2.0,
        cursor + title_height / 2.0,
        TITLE_SIZE,
        TITLE_WEIGHT,
        &p.text,
        "middle",
    ));
    cursor += title_height + 8.0;

    write!(
        out,
        r#"<line x1="{}" y1="{cursor}" x2="{}" y2="{cursor}" stroke="{}" stroke-width="1"/>"#,
        x + 10.0,
        x + w - 10.0,
        p.inner_stroke
    )
    .unwrap();
    cursor += 8.0;

    if !layout.fields.is_empty() {
        for (key, lines) in &layout.fields {
            out.push_str(&plain_text(
                key,
                x + CARD_PAD_X,
                cursor + FIELD_LABEL_LINE / 2.0,
                FIELD_LABEL_SIZE,
                600,
                &p.secondary,
                "start",
            ));
            cursor += FIELD_LABEL_LINE;
            let value_height = lines.len() as f64 * FIELD_VALUE_LINE;
            out.push_str(&plain_text(
                &lines.join("\n"),
                x + CARD_PAD_X,
                cursor + value_height / 2.0,
                FIELD_VALUE_SIZE,
                400,
                &p.text,
                "start",
            ));
            cursor += value_height + FIELD_GAP;
        }
    }
    if let Some(risk) = layout.risk {
        let dot = risk_color(risk, p)?;
        write!(
            out,
            r#"<circle class="requirement-risk" cx="{}" cy="{}" r="4.2" fill="{dot}" stroke="{}" stroke-width="1"/>"#,
            x + w - 14.0,
            y + 14.0,
            p.bg
        )
        .unwrap();
    }
    out.push_str("</g>");
    Ok(())
}

/// Parse and render a requirement diagram to static SVG.
pub fn render(source: &str, options: &RenderOptions) -> Result<String, String> {
    if !options.padding.is_finite() || !(0.0..=10_000.0).contains(&options.padding) {
        return Err("Spacing must be finite and between 0 and 10000 pixels".into());
    }
    let diagram = parse(source)?;
    let layouts: Vec<CardLayout> = diagram.nodes.iter().map(card_layout).collect();
    let lay = layout_diagram(&diagram, &layouts, options.padding)?;
    let p = theme::resolve(&options.colors)?;
    let mut out = root_svg(lay.width, lay.height, options, &p);
    write!(
        out,
        r#"<defs><marker id="req-arrow" markerWidth="10" markerHeight="8" refX="9" refY="4" orient="auto-start-reverse"><path d="M0,0 L10,4 L0,8 z" fill="{}"/></marker></defs>"#,
        p.arrow
    )
    .unwrap();

    for (index, rel) in diagram.relationships.iter().enumerate() {
        let points = &lay.routes[index];
        let path = rounded_polyline_path(points, 8.0);
        write!(
            out,
            r#"<path class="requirement-relationship" data-from="{}" data-to="{}" data-type="{}" d="{path}" fill="none" stroke="{}" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" marker-end="url(#req-arrow)"/>"#,
            escape(&rel.from),
            escape(&rel.to),
            escape(&rel.kind),
            p.arrow
        )
        .unwrap();
    }

    for ((node, layout), rect) in diagram.nodes.iter().zip(&layouts).zip(&lay.rects) {
        render_card(&mut out, node, layout, rect, &p)?;
    }

    for (index, rel) in diagram.relationships.iter().enumerate() {
        let mid = midpoint(&lay.routes[index]);
        let label = format!("<<{}>>", rel.kind);
        let width = measure_text_width(&label, PILL_SIZE, 600) + 14.0;
        let pill_fill = mix(&p.bg, &p.arrow, 0.06)?;
        write!(
            out,
            r#"<g class="requirement-relation-label"><rect x="{}" y="{}" width="{width}" height="{PILL_HEIGHT}" rx="{}" ry="{}" fill="{pill_fill}" stroke="{}" stroke-width="1"/>"#,
            mid.x - width / 2.0,
            mid.y - PILL_HEIGHT / 2.0,
            PILL_HEIGHT / 2.0,
            PILL_HEIGHT / 2.0,
            p.inner_stroke
        )
        .unwrap();
        out.push_str(&plain_text(
            &label,
            mid.x,
            mid.y,
            PILL_SIZE,
            600,
            &p.secondary,
            "middle",
        ));
        out.push_str("</g>");
    }

    out.push_str("</svg>");
    Ok(out)
}
