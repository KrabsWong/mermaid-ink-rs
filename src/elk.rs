//! Minimal JSON adapter for the bundled ELK layered layout engine.
//!
//! This mirrors the import/layout/transfer pipeline of `elk-layout` for the
//! graph JSON produced by [`crate::layout`], [`crate::class`], and
//! [`crate::er`], without pulling in the unused ELK algorithms or JSON importer.

use std::any::Any;
use std::collections::HashMap;
use std::panic::{self, AssertUnwindSafe};
use std::rc::Rc;
use std::sync::OnceLock;

use org_eclipse_elk_alg_layered::org::eclipse::elk::alg::layered::elk_layered::ElkLayered;
use org_eclipse_elk_alg_layered::org::eclipse::elk::alg::layered::plain_java_initialization::initialize_plain_java_layout;
use org_eclipse_elk_core::org::eclipse::elk::core::data::LayoutMetaDataService;
use org_eclipse_elk_core::org::eclipse::elk::core::graph_layout_engine::IGraphLayoutEngine;
use org_eclipse_elk_core::org::eclipse::elk::core::options::{CoreOptions, Direction};
use org_eclipse_elk_core::org::eclipse::elk::core::recursive_graph_layout_engine::RecursiveGraphLayoutEngine;
use org_eclipse_elk_core::org::eclipse::elk::core::util::BasicProgressMonitor;
use org_eclipse_elk_graph::org::eclipse::elk::graph::properties::MapPropertyHolder;
use org_eclipse_elk_graph::org::eclipse::elk::graph::util::ElkGraphUtil;
use org_eclipse_elk_graph::org::eclipse::elk::graph::{
    ElkConnectableShapeRef, ElkEdge, ElkEdgeRef, ElkEdgeSection, ElkEdgeSectionRef,
    ElkGraphElementRef, ElkLabelRef, ElkNodeRef, ElkPortRef, ElkShape,
};
use serde_json::{Map, Number, Value};

fn ensure_initialized() {
    static INIT: OnceLock<()> = OnceLock::new();
    INIT.get_or_init(|| {
        initialize_plain_java_layout();
        let _ = LayoutMetaDataService::get_instance();
    });
}

fn panic_payload_to_string(payload: &(dyn Any + Send)) -> String {
    if let Some(message) = payload.downcast_ref::<&str>() {
        return (*message).to_string();
    }
    if let Some(message) = payload.downcast_ref::<String>() {
        return message.clone();
    }
    "unknown panic payload".to_string()
}

/// Lay out an ELK graph JSON value with the layered algorithm.
pub(crate) fn layout_value(input: Value) -> Result<Value, String> {
    ensure_initialized();
    let result = panic::catch_unwind(AssertUnwindSafe(|| {
        let mut output = input;
        let root_obj = output
            .as_object()
            .ok_or_else(|| "Top-level element of the graph must be a json object.".to_string())?;
        let mut importer = Importer::default();
        let root = importer.transform_node(root_obj, "", None)?;
        importer.transform_edges(root_obj, "")?;

        ElkLayered::reset_trace_step_counter();
        let mut engine = RecursiveGraphLayoutEngine::new();
        let mut monitor = BasicProgressMonitor::new();
        engine.layout(&root, &mut monitor);

        importer.transfer(&mut output)?;
        Ok(output)
    }));
    match result {
        Ok(inner) => inner,
        Err(payload) => {
            let msg = panic_payload_to_string(&*payload);
            if msg.contains("org.eclipse.elk.core.") {
                Err(msg)
            } else {
                Err(format!(
                    "org.eclipse.elk.core.UnsupportedConfigurationException: {msg}"
                ))
            }
        }
    }
}

fn node_key(node: &ElkNodeRef) -> usize {
    Rc::as_ptr(node) as usize
}

fn port_key(port: &ElkPortRef) -> usize {
    Rc::as_ptr(port) as usize
}

fn section_key(section: &ElkEdgeSectionRef) -> usize {
    Rc::as_ptr(section) as usize
}

fn get_id(obj: &Map<String, Value>) -> Result<String, String> {
    let value = obj
        .get("id")
        .ok_or_else(|| "Every element must have an id.".to_string())?;
    as_id(value)
}

fn as_id(value: &Value) -> Result<String, String> {
    match value {
        Value::String(text) => Ok(text.clone()),
        Value::Number(number) => {
            if let Some(id) = number.as_i64() {
                return Ok(id.to_string());
            }
            if let Some(id) = number.as_u64() {
                return Ok(id.to_string());
            }
            if let Some(id) = number.as_f64()
                && id.is_finite()
                && id.fract() == 0.0
            {
                return Ok((id as i64).to_string());
            }
            Err(format!("Id must be a string or an integer: '{value}'."))
        }
        _ => Err(format!("Id must be a string or an integer: '{value}'.")),
    }
}

fn string_val(value: &Value) -> Result<String, String> {
    match value {
        Value::String(text) => Ok(text.clone()),
        Value::Number(number) => Ok(number.to_string()),
        Value::Bool(flag) => Ok(flag.to_string()),
        Value::Null => Ok("null".to_string()),
        _ => Err("Expected a primitive JSON value.".to_string()),
    }
}

fn opt_string(obj: &Map<String, Value>, key: &str) -> Result<Option<String>, String> {
    obj.get(key).map(string_val).transpose()
}

fn opt_double(obj: &Map<String, Value>, key: &str) -> Result<Option<f64>, String> {
    match obj.get(key) {
        Some(Value::Number(number)) => number
            .as_f64()
            .map(Some)
            .ok_or_else(|| "Invalid number value.".to_string()),
        Some(Value::String(text)) => text
            .parse::<f64>()
            .map(Some)
            .map_err(|_| "Invalid number value.".to_string()),
        Some(Value::Null) | None => Ok(None),
        Some(_) => Err("Invalid number value.".to_string()),
    }
}

fn finite(value: Option<f64>) -> f64 {
    match value {
        Some(value) if value.is_finite() => value,
        _ => 0.0,
    }
}

fn opt_array<'a>(obj: &'a Map<String, Value>, key: &str) -> Option<&'a Vec<Value>> {
    obj.get(key)?.as_array()
}

fn opt_object<'a>(obj: &'a Map<String, Value>, key: &str) -> Option<&'a Map<String, Value>> {
    obj.get(key)?.as_object()
}

fn escape_pointer_segment(value: &str) -> String {
    value.replace('~', "~0").replace('/', "~1")
}

fn pointer_key(parent: &str, key: &str) -> String {
    if parent.is_empty() {
        format!("/{}", escape_pointer_segment(key))
    } else {
        format!("{}/{}", parent, escape_pointer_segment(key))
    }
}

fn pointer_index(parent: String, index: usize) -> String {
    format!("{}/{}", parent, index)
}

fn json_object_mut<'a>(
    root: &'a mut Value,
    pointer: &str,
) -> Result<&'a mut Map<String, Value>, String> {
    let value = if pointer.is_empty() {
        root
    } else {
        root.pointer_mut(pointer)
            .ok_or_else(|| "JSON pointer did not resolve.".to_string())?
    };
    value
        .as_object_mut()
        .ok_or_else(|| "Expected JSON object.".to_string())
}

fn json_object_clone(root: &Value, pointer: &str) -> Option<Map<String, Value>> {
    let value = if pointer.is_empty() {
        root
    } else {
        root.pointer(pointer)?
    };
    value.as_object().cloned()
}

fn f64_to_number(value: f64) -> Number {
    if value.is_finite() {
        let rounded = value.round();
        if (value - rounded).abs() <= 1e-6 {
            if rounded >= 0.0 && rounded <= u64::MAX as f64 {
                return Number::from(rounded as u64);
            }
            if rounded >= i64::MIN as f64 && rounded <= i64::MAX as f64 {
                return Number::from(rounded as i64);
            }
        }
    }
    Number::from_f64(value).unwrap_or_else(|| Number::from(0))
}

fn point_object(x: f64, y: f64) -> Value {
    let mut obj = Map::new();
    obj.insert("x".to_string(), Value::Number(f64_to_number(x)));
    obj.insert("y".to_string(), Value::Number(f64_to_number(y)));
    Value::Object(obj)
}

fn parse_direction_option(value: &str) -> Option<Direction> {
    let trimmed = value.trim();
    if let Ok(index) = trimmed.parse::<usize>() {
        return match index {
            0 => Some(Direction::Undefined),
            1 => Some(Direction::Right),
            2 => Some(Direction::Left),
            3 => Some(Direction::Down),
            4 => Some(Direction::Up),
            _ => None,
        };
    }
    match trimmed.to_ascii_uppercase().as_str() {
        "UNDEFINED" => Some(Direction::Undefined),
        "RIGHT" => Some(Direction::Right),
        "LEFT" => Some(Direction::Left),
        "DOWN" => Some(Direction::Down),
        "UP" => Some(Direction::Up),
        _ => None,
    }
}

fn apply_shape_layout(obj: &Map<String, Value>, shape: &mut ElkShape) -> Result<(), String> {
    if let Some(x) = opt_double(obj, "x")? {
        shape.set_x(finite(Some(x)));
    }
    if let Some(y) = opt_double(obj, "y")? {
        shape.set_y(finite(Some(y)));
    }
    if let Some(width) = opt_double(obj, "width")? {
        shape.set_width(finite(Some(width)));
    }
    if let Some(height) = opt_double(obj, "height")? {
        shape.set_height(finite(Some(height)));
    }
    Ok(())
}

#[derive(Default)]
struct Importer {
    node_by_id: HashMap<String, ElkNodeRef>,
    port_by_id: HashMap<String, ElkPortRef>,
    node_ids_by_key: HashMap<usize, String>,
    port_ids_by_key: HashMap<usize, String>,
    section_ids_by_key: HashMap<usize, String>,
    section_ptrs: HashMap<usize, String>,
    nodes: Vec<(ElkNodeRef, String)>,
    ports: Vec<(ElkPortRef, String)>,
    edges: Vec<(ElkEdgeRef, String, String)>,
    labels: Vec<(ElkLabelRef, String)>,
}

impl Importer {
    fn set_option(&self, properties: &mut MapPropertyHolder, id: &str, value: &str) {
        if id == CoreOptions::DIRECTION.id()
            && let Some(direction) = parse_direction_option(value)
        {
            properties.set_property(CoreOptions::DIRECTION, Some(direction));
            return;
        }
        if let Some(option_data) =
            LayoutMetaDataService::get_instance().get_option_data_by_suffix(id)
            && let Some(parsed) = option_data.parse_value(value)
        {
            properties.set_property_any(option_data.id(), Some(parsed));
        }
    }

    fn transform_properties(
        &self,
        obj: &Map<String, Value>,
        properties: &mut MapPropertyHolder,
    ) -> Result<(), String> {
        let layout_options =
            opt_object(obj, "layoutOptions").or_else(|| opt_object(obj, "properties"));
        if let Some(options) = layout_options {
            for (key, value) in options {
                self.set_option(properties, key, &string_val(value)?);
            }
        }
        Ok(())
    }

    fn transform_node(
        &mut self,
        obj: &Map<String, Value>,
        pointer: &str,
        parent: Option<ElkNodeRef>,
    ) -> Result<ElkNodeRef, String> {
        let node = ElkGraphUtil::create_node(parent);
        let id = get_id(obj)?;
        self.node_by_id.insert(id.clone(), node.clone());
        self.node_ids_by_key.insert(node_key(&node), id);
        self.nodes.push((node.clone(), pointer.to_string()));
        if let Some(identifier) = opt_string(obj, "id")? {
            node.borrow_mut()
                .connectable()
                .shape()
                .graph_element()
                .set_identifier(Some(identifier));
        }
        {
            let mut node_mut = node.borrow_mut();
            self.transform_properties(
                obj,
                node_mut
                    .connectable()
                    .shape()
                    .graph_element()
                    .properties_mut(),
            )?;
            apply_shape_layout(obj, node_mut.connectable().shape())?;
        }
        self.transform_ports(obj, &node, pointer)?;
        self.transform_labels(obj, ElkGraphElementRef::Node(node.clone()), pointer)?;
        if let Some(children) = opt_array(obj, "children") {
            for (index, child) in children.iter().enumerate() {
                if let Some(child_obj) = child.as_object() {
                    let child_ptr = pointer_index(pointer_key(pointer, "children"), index);
                    self.transform_node(child_obj, &child_ptr, Some(node.clone()))?;
                }
            }
        }
        Ok(node)
    }

    fn transform_ports(
        &mut self,
        obj: &Map<String, Value>,
        parent: &ElkNodeRef,
        pointer: &str,
    ) -> Result<(), String> {
        if let Some(ports) = opt_array(obj, "ports") {
            for (index, port) in ports.iter().enumerate() {
                if let Some(port_obj) = port.as_object() {
                    let port_ptr = pointer_index(pointer_key(pointer, "ports"), index);
                    let port = ElkGraphUtil::create_port(Some(parent.clone()));
                    let id = get_id(port_obj)?;
                    self.port_by_id.insert(id.clone(), port.clone());
                    self.port_ids_by_key.insert(port_key(&port), id);
                    self.ports.push((port.clone(), port_ptr.clone()));
                    if let Some(identifier) = opt_string(port_obj, "id")? {
                        port.borrow_mut()
                            .connectable()
                            .shape()
                            .graph_element()
                            .set_identifier(Some(identifier));
                    }
                    {
                        let mut port_mut = port.borrow_mut();
                        self.transform_properties(
                            port_obj,
                            port_mut
                                .connectable()
                                .shape()
                                .graph_element()
                                .properties_mut(),
                        )?;
                        apply_shape_layout(port_obj, port_mut.connectable().shape())?;
                    }
                    self.transform_labels(
                        port_obj,
                        ElkGraphElementRef::Port(port.clone()),
                        &port_ptr,
                    )?;
                }
            }
        }
        Ok(())
    }

    fn transform_labels(
        &mut self,
        obj: &Map<String, Value>,
        parent: ElkGraphElementRef,
        pointer: &str,
    ) -> Result<(), String> {
        if let Some(labels) = opt_array(obj, "labels") {
            for (index, label) in labels.iter().enumerate() {
                if let Some(label_obj) = label.as_object() {
                    let label_ptr = pointer_index(pointer_key(pointer, "labels"), index);
                    let text = opt_string(label_obj, "text")?.unwrap_or_default();
                    let label = ElkGraphUtil::create_label_with_text(text, Some(parent.clone()));
                    if label_obj.contains_key("id")
                        && let Some(identifier) = opt_string(label_obj, "id")?
                    {
                        label
                            .borrow_mut()
                            .shape()
                            .graph_element()
                            .set_identifier(Some(identifier));
                    }
                    self.labels.push((label.clone(), label_ptr));
                    {
                        let mut label_mut = label.borrow_mut();
                        self.transform_properties(
                            label_obj,
                            label_mut.shape().graph_element().properties_mut(),
                        )?;
                        apply_shape_layout(label_obj, label_mut.shape())?;
                    }
                }
            }
        }
        Ok(())
    }

    fn shape_by_id(&self, id: &str) -> Result<ElkConnectableShapeRef, String> {
        if let Some(node) = self.node_by_id.get(id) {
            return Ok(ElkConnectableShapeRef::Node(node.clone()));
        }
        if let Some(port) = self.port_by_id.get(id) {
            return Ok(ElkConnectableShapeRef::Port(port.clone()));
        }
        Err(format!("Referenced shape does not exist: {id}"))
    }

    fn transform_edges(&mut self, obj: &Map<String, Value>, pointer: &str) -> Result<(), String> {
        let node_id = get_id(obj)?;
        let node = self
            .node_by_id
            .get(&node_id)
            .cloned()
            .ok_or_else(|| "Unable to find elk node for json object.".to_string())?;
        if let Some(edges) = opt_array(obj, "edges") {
            for (index, edge) in edges.iter().enumerate() {
                if let Some(edge_obj) = edge.as_object() {
                    let edge_ptr = pointer_index(pointer_key(pointer, "edges"), index);
                    let edge_ref = self.transform_edge(edge_obj, &node, &edge_ptr)?;
                    ElkGraphUtil::update_containment(&edge_ref);
                }
            }
        }
        if let Some(children) = opt_array(obj, "children") {
            for (index, child) in children.iter().enumerate() {
                if let Some(child_obj) = child.as_object() {
                    let child_ptr = pointer_index(pointer_key(pointer, "children"), index);
                    self.transform_edges(child_obj, &child_ptr)?;
                }
            }
        }
        Ok(())
    }

    fn transform_edge(
        &mut self,
        obj: &Map<String, Value>,
        parent: &ElkNodeRef,
        pointer: &str,
    ) -> Result<ElkEdgeRef, String> {
        let edge = ElkGraphUtil::create_edge(Some(parent.clone()));
        let id = get_id(obj)?;
        self.edges.push((edge.clone(), pointer.to_string(), id));
        if let Some(identifier) = opt_string(obj, "id")? {
            edge.borrow_mut().element().set_identifier(Some(identifier));
        }
        if let Some(sources) = opt_array(obj, "sources") {
            for source in sources {
                let shape = self.shape_by_id(&as_id(source)?)?;
                ElkEdge::add_source(&edge, shape);
            }
        }
        if let Some(targets) = opt_array(obj, "targets") {
            for target in targets {
                let shape = self.shape_by_id(&as_id(target)?)?;
                ElkEdge::add_target(&edge, shape);
            }
        }
        if edge.borrow().sources_ro().is_empty() || edge.borrow().targets_ro().is_empty() {
            return Err("An edge must have at least one source and one target.".to_string());
        }
        {
            let mut edge_mut = edge.borrow_mut();
            self.transform_properties(obj, edge_mut.element().properties_mut())?;
        }
        self.transform_edge_sections(obj, &edge, pointer)?;
        self.transform_labels(obj, ElkGraphElementRef::Edge(edge.clone()), pointer)?;
        Ok(edge)
    }

    fn transform_edge_sections(
        &mut self,
        obj: &Map<String, Value>,
        edge: &ElkEdgeRef,
        pointer: &str,
    ) -> Result<(), String> {
        let mut section_by_id: HashMap<String, ElkEdgeSectionRef> = HashMap::new();
        if let Some(sections) = opt_array(obj, "sections") {
            for (index, section) in sections.iter().enumerate() {
                if let Some(section_obj) = section.as_object() {
                    let section_ptr = pointer_index(pointer_key(pointer, "sections"), index);
                    let section_ref = ElkEdgeSection::new();
                    ElkEdgeSection::set_parent(&section_ref, Some(edge.clone()));
                    let id = get_id(section_obj)?;
                    self.section_ids_by_key
                        .insert(section_key(&section_ref), id.clone());
                    self.section_ptrs
                        .insert(section_key(&section_ref), section_ptr);
                    section_by_id.insert(id, section_ref.clone());
                    if let Some(identifier) = opt_string(section_obj, "id")? {
                        section_ref.borrow_mut().set_identifier(Some(identifier));
                    }
                    self.fill_edge_section_coordinates(section_obj, &section_ref)?;
                    if let Some(shape_id) = opt_string(section_obj, "incomingShape")? {
                        let shape = self.shape_by_id(&shape_id)?;
                        section_ref.borrow_mut().set_incoming_shape(Some(shape));
                    }
                    if let Some(shape_id) = opt_string(section_obj, "outgoingShape")? {
                        let shape = self.shape_by_id(&shape_id)?;
                        section_ref.borrow_mut().set_outgoing_shape(Some(shape));
                    }
                    if let Some(ids) = opt_array(section_obj, "incomingSections") {
                        let mut resolved = vec![];
                        for id in ids {
                            let id = as_id(id)?;
                            resolved.push(section_by_id.get(&id).cloned().ok_or_else(|| {
                                "Referenced edge section does not exist.".to_string()
                            })?);
                        }
                        section_ref.borrow_mut().set_incoming_sections(resolved);
                    }
                    if let Some(ids) = opt_array(section_obj, "outgoingSections") {
                        let mut resolved = vec![];
                        for id in ids {
                            let id = as_id(id)?;
                            resolved.push(section_by_id.get(&id).cloned().ok_or_else(|| {
                                "Referenced edge section does not exist.".to_string()
                            })?);
                        }
                        section_ref.borrow_mut().set_outgoing_sections(resolved);
                    }
                    let mut section_mut = section_ref.borrow_mut();
                    self.transform_properties(section_obj, section_mut.properties_mut())?;
                }
            }
        }
        let (connected, hyperedge, single_section) = {
            let mut edge_mut = edge.borrow_mut();
            let single = if edge_mut.sections().len() == 1 {
                edge_mut.sections().get(0)
            } else {
                None
            };
            (edge_mut.is_connected(), edge_mut.is_hyperedge(), single)
        };
        if connected
            && !hyperedge
            && let Some(section) = single_section
        {
            let needs_shapes = {
                let section_ref = section.borrow();
                section_ref.incoming_shape().is_none() && section_ref.outgoing_shape().is_none()
            };
            if needs_shapes {
                let edge_ref = edge.borrow();
                let source = edge_ref.sources_ro().get(0).unwrap();
                let target = edge_ref.targets_ro().get(0).unwrap();
                let mut section_mut = section.borrow_mut();
                section_mut.set_incoming_shape(Some(source));
                section_mut.set_outgoing_shape(Some(target));
            }
        }
        Ok(())
    }

    fn fill_edge_section_coordinates(
        &mut self,
        obj: &Map<String, Value>,
        section: &ElkEdgeSectionRef,
    ) -> Result<(), String> {
        let start = opt_object(obj, "startPoint")
            .ok_or_else(|| "All edge sections need a start point.".to_string())?;
        let end = opt_object(obj, "endPoint")
            .ok_or_else(|| "All edge sections need an end point.".to_string())?;
        let mut section_mut = section.borrow_mut();
        if let Some(x) = opt_double(start, "x")? {
            section_mut.set_start_x(finite(Some(x)));
        }
        if let Some(y) = opt_double(start, "y")? {
            section_mut.set_start_y(finite(Some(y)));
        }
        if let Some(x) = opt_double(end, "x")? {
            section_mut.set_end_x(finite(Some(x)));
        }
        if let Some(y) = opt_double(end, "y")? {
            section_mut.set_end_y(finite(Some(y)));
        }
        if let Some(bends) = opt_array(obj, "bendPoints") {
            for bend in bends {
                if let Some(bend_obj) = bend.as_object() {
                    let x = finite(opt_double(bend_obj, "x")?);
                    let y = finite(opt_double(bend_obj, "y")?);
                    let point =
                        org_eclipse_elk_graph::org::eclipse::elk::graph::ElkBendPoint::new();
                    point.borrow_mut().set_x(x);
                    point.borrow_mut().set_y(y);
                    section_mut.bend_points().push(point);
                }
            }
        }
        Ok(())
    }

    fn transfer(&self, json: &mut Value) -> Result<(), String> {
        for (node, pointer) in &self.nodes {
            let (x, y, width, height) = {
                let mut node_mut = node.borrow_mut();
                let shape = node_mut.connectable().shape();
                (shape.x(), shape.y(), shape.width(), shape.height())
            };
            transfer_xywh(json, pointer, x, y, width, height)?;
        }
        for (port, pointer) in &self.ports {
            let (x, y, width, height) = {
                let mut port_mut = port.borrow_mut();
                let shape = port_mut.connectable().shape();
                (shape.x(), shape.y(), shape.width(), shape.height())
            };
            transfer_xywh(json, pointer, x, y, width, height)?;
        }
        for (label, pointer) in &self.labels {
            let (x, y, width, height) = {
                let mut label_mut = label.borrow_mut();
                let shape = label_mut.shape();
                (shape.x(), shape.y(), shape.width(), shape.height())
            };
            transfer_xywh(json, pointer, x, y, width, height)?;
        }
        for (edge, pointer, id) in &self.edges {
            self.transfer_edge(edge, pointer, id, json)?;
        }
        Ok(())
    }

    fn shape_id(&self, shape: &ElkConnectableShapeRef) -> Option<String> {
        match shape {
            ElkConnectableShapeRef::Node(node) => {
                self.node_ids_by_key.get(&node_key(node)).cloned()
            }
            ElkConnectableShapeRef::Port(port) => {
                self.port_ids_by_key.get(&port_key(port)).cloned()
            }
        }
    }

    fn section_id(&self, section: &ElkEdgeSectionRef) -> Option<String> {
        self.section_ids_by_key.get(&section_key(section)).cloned()
    }

    fn transfer_edge(
        &self,
        edge: &ElkEdgeRef,
        pointer: &str,
        edge_id: &str,
        json: &mut Value,
    ) -> Result<(), String> {
        struct SectionData {
            existing: Option<Map<String, Value>>,
            fallback_id: String,
            start: (f64, f64),
            end: (f64, f64),
            bends: Vec<(f64, f64)>,
            incoming_shape: Option<String>,
            outgoing_shape: Option<String>,
            incoming_sections: Vec<String>,
            outgoing_sections: Vec<String>,
        }

        let sections: Vec<ElkEdgeSectionRef> = {
            let mut edge_mut = edge.borrow_mut();
            let list = edge_mut.sections();
            (0..list.len()).filter_map(|i| list.get(i)).collect()
        };
        let mut data = Vec::new();
        for (index, section) in sections.iter().enumerate() {
            let existing = self
                .section_ptrs
                .get(&section_key(section))
                .and_then(|ptr| json_object_clone(json, ptr));
            let fallback_id = section
                .borrow()
                .identifier()
                .map(str::to_owned)
                .unwrap_or_else(|| format!("{edge_id}_s{index}"));
            let (
                start,
                end,
                bends,
                incoming_shape,
                outgoing_shape,
                incoming_sections,
                outgoing_sections,
            ) = {
                let mut sr = section.borrow_mut();
                let start = (sr.start_x(), sr.start_y());
                let end = (sr.end_x(), sr.end_y());
                let bends = sr
                    .bend_points()
                    .iter()
                    .map(|bend| {
                        let bend = bend.borrow();
                        (bend.x(), bend.y())
                    })
                    .collect();
                let incoming_shape = sr.incoming_shape().and_then(|s| self.shape_id(&s));
                let outgoing_shape = sr.outgoing_shape().and_then(|s| self.shape_id(&s));
                let incoming_sections = sr
                    .incoming_sections()
                    .iter()
                    .filter_map(|s| self.section_id(s))
                    .collect();
                let outgoing_sections = sr
                    .outgoing_sections()
                    .iter()
                    .filter_map(|s| self.section_id(s))
                    .collect();
                (
                    start,
                    end,
                    bends,
                    incoming_shape,
                    outgoing_shape,
                    incoming_sections,
                    outgoing_sections,
                )
            };
            data.push(SectionData {
                existing,
                fallback_id,
                start,
                end,
                bends,
                incoming_shape,
                outgoing_shape,
                incoming_sections,
                outgoing_sections,
            });
        }

        let junction_points = {
            let mut edge_mut = edge.borrow_mut();
            let props = edge_mut.element().properties();
            if props.has_property(CoreOptions::JUNCTION_POINTS) {
                props
                    .get_property(CoreOptions::JUNCTION_POINTS)
                    .map(|chain| chain.to_array())
            } else {
                None
            }
        };
        let containing = edge.borrow().containing_node();
        let container_id = containing.and_then(|node| {
            let mut node_mut = node.borrow_mut();
            node_mut
                .connectable()
                .shape()
                .graph_element()
                .identifier()
                .map(str::to_owned)
        });

        let mut json_sections = Vec::new();
        for section in data {
            let mut obj = section.existing.unwrap_or_else(|| {
                let mut obj = Map::new();
                obj.insert("id".to_string(), Value::String(section.fallback_id));
                obj
            });
            obj.insert(
                "startPoint".to_string(),
                point_object(section.start.0, section.start.1),
            );
            obj.insert(
                "endPoint".to_string(),
                point_object(section.end.0, section.end.1),
            );
            if !section.bends.is_empty() {
                obj.insert(
                    "bendPoints".to_string(),
                    Value::Array(
                        section
                            .bends
                            .into_iter()
                            .map(|(x, y)| point_object(x, y))
                            .collect(),
                    ),
                );
            }
            if let Some(id) = section.incoming_shape {
                obj.insert("incomingShape".to_string(), Value::String(id));
            }
            if let Some(id) = section.outgoing_shape {
                obj.insert("outgoingShape".to_string(), Value::String(id));
            }
            if !section.incoming_sections.is_empty() {
                obj.insert(
                    "incomingSections".to_string(),
                    Value::Array(
                        section
                            .incoming_sections
                            .into_iter()
                            .map(Value::String)
                            .collect(),
                    ),
                );
            }
            if !section.outgoing_sections.is_empty() {
                obj.insert(
                    "outgoingSections".to_string(),
                    Value::Array(
                        section
                            .outgoing_sections
                            .into_iter()
                            .map(Value::String)
                            .collect(),
                    ),
                );
            }
            json_sections.push(Value::Object(obj));
        }

        let json_obj = json_object_mut(json, pointer)?;
        if !json_sections.is_empty() {
            json_obj.remove("sections");
            json_obj.insert("sections".to_string(), Value::Array(json_sections));
        }
        if let Some(points) = junction_points
            && !points.is_empty()
        {
            let json_points = points.into_iter().map(|p| point_object(p.x, p.y)).collect();
            json_obj.insert("junctionPoints".to_string(), Value::Array(json_points));
        }
        if let Some(container_id) = container_id {
            json_obj.insert("container".to_string(), Value::String(container_id));
        }
        Ok(())
    }
}

fn transfer_xywh(
    json: &mut Value,
    pointer: &str,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<(), String> {
    let obj = json_object_mut(json, pointer)?;
    obj.insert("x".to_string(), Value::Number(f64_to_number(x)));
    obj.insert("y".to_string(), Value::Number(f64_to_number(y)));
    obj.insert("width".to_string(), Value::Number(f64_to_number(width)));
    obj.insert("height".to_string(), Value::Number(f64_to_number(height)));
    Ok(())
}
