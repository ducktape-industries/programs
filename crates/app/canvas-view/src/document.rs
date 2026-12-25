//! A Grida document as its sync layer holds it, kept whole in one file: its nodes by id, each as
//! its compact JSON text shared by every copy and by the document read next, its scene order and the
//! clock of its last diff; Grida's diffs applied to it, between two of them, and laid over others'.
mod laid;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::de::Error as _;
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::value::{RawValue, to_raw_value};
use serde_json::{Map, Value};

pub use laid::Drawn;

/// A room's document.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Document {
    pub clock: u64,
    pub nodes: BTreeMap<String, Node>,
    pub scenes: Vec<String>,
}

/// A document's file, each node still the text it was written as.
#[derive(Deserialize)]
struct Filed<'f> {
    clock: u64,
    #[serde(borrow)]
    nodes: BTreeMap<String, &'f RawValue>,
    scenes: Vec<String>,
}

/// One node as compact JSON text with its keys in order, shared by every document holding it.
#[derive(Clone, Debug)]
pub struct Node(Arc<RawValue>);

/// Grida's `DocumentDiff`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DocumentDiff {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub nodes: BTreeMap<String, NodeOp>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scenes: Vec<SceneOp>,
}

/// What a diff does to one node.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum NodeOp {
    /// The node, whole.
    Put { node: Node },
    /// Some of its fields, if it is there.
    Patch { fields: BTreeMap<String, FieldOp> },
    /// Gone.
    Remove,
}

/// What a patch does to one field.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum FieldOp {
    /// Its value.
    Put { value: Value },
    /// Gone.
    Delete,
}

/// What a diff does to the scene order, in turn.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum SceneOp {
    /// Appended unless there.
    Add { id: String },
    /// Taken out.
    Remove { id: String },
    /// The whole order.
    Reorder { ids: Vec<String> },
}

impl Node {
    pub fn of(value: &Value) -> Result<Node, serde_json::Error> {
        Ok(Node(Arc::from(to_raw_value(value)?)))
    }

    pub fn text(&self) -> &str {
        self.0.get()
    }

    fn read<T: for<'de> Deserialize<'de> + Default>(&self) -> T {
        serde_json::from_str(self.text()).unwrap_or_default()
    }
}

impl PartialEq for Node {
    fn eq(&self, other: &Node) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || self.text() == other.text()
    }
}

impl Serialize for Node {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Node {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Node, D::Error> {
        let value = Value::deserialize(deserializer)?;
        Node::of(&value).map_err(D::Error::custom)
    }
}

impl DocumentDiff {
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty() && self.scenes.is_empty()
    }
}

impl Document {
    pub fn read(file: &[u8], known: &Document) -> Result<Document, serde_json::Error> {
        let file: Filed = serde_json::from_slice(file)?;
        let nodes = file.nodes.into_iter().map(|(id, filed)| {
            let known = known.nodes.get(&id);
            let node = match known.filter(|node| node.text() == filed.get()) {
                Some(node) => node.clone(),
                None => serde_json::from_str(filed.get())?,
            };
            Ok((id, node))
        });
        Ok(Document {
            clock: file.clock,
            nodes: nodes.collect::<Result<_, serde_json::Error>>()?,
            scenes: file.scenes,
        })
    }

    pub fn applied(&self, diff: &DocumentDiff) -> Document {
        let mut nodes = self.nodes.clone();
        for (id, op) in &diff.nodes {
            match op {
                NodeOp::Put { node } => {
                    nodes.insert(id.clone(), node.clone());
                }
                NodeOp::Patch { fields } => {
                    let patched = nodes.get(id).and_then(|node| patched(node, fields));
                    if let Some(node) = patched {
                        nodes.insert(id.clone(), node);
                    }
                }
                NodeOp::Remove => {
                    nodes.remove(id);
                }
            }
        }
        Document {
            clock: self.clock,
            nodes,
            scenes: scenes_after(&self.scenes, &diff.scenes),
        }
    }

    pub fn holds(&self, diff: &DocumentDiff) -> bool {
        let nodes_held = (diff.nodes.iter()).all(|(id, op)| self.holds_node(id, op));
        nodes_held && scenes_after(&self.scenes, &diff.scenes) == self.scenes
    }

    fn holds_node(&self, id: &str, op: &NodeOp) -> bool {
        let held = self.nodes.get(id);
        match op {
            NodeOp::Put { node } => held == Some(node),
            NodeOp::Patch { fields } => (held.and_then(|node| patched(node, fields)))
                .is_none_or(|patched| held == Some(&patched)),
            NodeOp::Remove => held.is_none(),
        }
    }

    pub fn diff_to(&self, after: &Document) -> DocumentDiff {
        let mut nodes = BTreeMap::new();
        for id in self.nodes.keys() {
            if !after.nodes.contains_key(id) {
                nodes.insert(id.clone(), NodeOp::Remove);
            }
        }
        for (id, node) in &after.nodes {
            let op = match self.nodes.get(id) {
                None => Some(NodeOp::Put { node: node.clone() }),
                Some(before) => node_patch(before, node),
            };
            if let Some(op) = op {
                nodes.insert(id.clone(), op);
            }
        }
        let scenes = match self.scenes == after.scenes {
            true => Vec::new(),
            false => vec![SceneOp::Reorder {
                ids: after.scenes.clone(),
            }],
        };
        DocumentDiff { nodes, scenes }
    }
}

pub const GRIDA_SCHEMA: &str = "0.91.0-beta+20260311";
const META: &str = "__doc_meta__";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    pub id: String,
    pub name: String,
    pub scene: String,
}

/// The links the document's meta node keeps: each node's children by id.
#[derive(Default, Deserialize)]
struct Meta {
    #[serde(default)]
    links: Map<String, Value>,
}

/// A node's name, if it has one.
#[derive(Default, Deserialize)]
struct Named {
    #[serde(default)]
    name: Value,
}

/// A node's size, as Grida lays it out.
#[derive(Default, Deserialize)]
struct LaidOut {
    #[serde(default)]
    layout_target_width: Option<f32>,
    #[serde(default)]
    layout_target_height: Option<f32>,
}

/// What a node writes on the canvas: only a text has words, and one that is off shows none.
#[derive(Default, Deserialize)]
struct Lettered {
    #[serde(default)]
    active: Option<bool>,
    #[serde(default)]
    text: Value,
}

/// The document as a Grida file, written from its nodes' texts.
#[derive(Debug, PartialEq)]
pub struct Grida1<'a>(&'a Document);

/// The file's `document`: the meta node's fields, the nodes and the scene order.
struct Grida1Document<'a>(&'a Document);

/// The file's nodes: every node but the meta node.
struct Grida1Nodes<'a>(&'a Document);

impl Document {
    fn links(&self) -> Map<String, Value> {
        (self.nodes.get(META)).map_or_else(Map::new, |meta| meta.read::<Meta>().links)
    }

    pub fn words_on(&self, frame: &str) -> Vec<String> {
        let links = self.links();
        let mut words = Vec::new();
        let mut read = BTreeSet::new();
        let mut unread = vec![frame.to_owned()];
        while let Some(id) = unread.pop() {
            let Some(node) = self.nodes.get(&id) else {
                continue;
            };
            let node: Lettered = node.read();
            let is_off = node.active == Some(false);
            if is_off | !read.insert(id.clone()) {
                continue;
            }
            words.extend(node.text.as_str().map(str::to_owned));
            let children = links.get(&id).and_then(Value::as_array);
            let children = children.into_iter().flatten().filter_map(Value::as_str);
            unread.extend(children.rev().map(str::to_owned));
        }
        words
    }

    pub fn frames(&self) -> Vec<Frame> {
        let links = self.links();
        let mut frames = Vec::new();
        for scene in &self.scenes {
            let children = links.get(scene).and_then(Value::as_array);
            for id in children.into_iter().flatten().filter_map(Value::as_str) {
                let named: Named = self.nodes.get(id).map(Node::read).unwrap_or_default();
                frames.push(Frame {
                    id: id.to_owned(),
                    name: named.name.as_str().unwrap_or(id).to_owned(),
                    scene: scene.clone(),
                });
            }
        }
        frames
    }

    pub fn frame_ratio(&self, id: &str) -> Option<f32> {
        let laid: LaidOut = self.nodes.get(id)?.read();
        let ratio = laid.layout_target_width? / laid.layout_target_height?;
        (ratio.is_finite() & (ratio > 0.)).then_some(ratio)
    }

    pub fn grida1(&self) -> Grida1<'_> {
        Grida1(self)
    }
}

impl Serialize for Grida1<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut file = serializer.serialize_map(Some(2))?;
        file.serialize_entry("version", GRIDA_SCHEMA)?;
        file.serialize_entry("document", &Grida1Document(self.0))?;
        file.end()
    }
}

impl Serialize for Grida1Document<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let meta: Map<String, Value> = self.0.nodes.get(META).map(Node::read).unwrap_or_default();
        let mut document = serializer.serialize_map(None)?;
        for (key, value) in &meta {
            let written_below = matches!(key.as_str(), "type" | "id" | "nodes" | "scenes_ref");
            if !written_below {
                document.serialize_entry(key, value)?;
            }
        }
        for repository in ["images", "bitmaps"] {
            if !meta.contains_key(repository) {
                document.serialize_entry(repository, &Map::new())?;
            }
        }
        document.serialize_entry("nodes", &Grida1Nodes(self.0))?;
        document.serialize_entry("scenes_ref", &self.0.scenes)?;
        document.end()
    }
}

impl Serialize for Grida1Nodes<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let nodes = self.0.nodes.iter().filter(|(id, _)| id.as_str() != META);
        serializer.collect_map(nodes)
    }
}

fn scenes_after(scenes: &[String], ops: &[SceneOp]) -> Vec<String> {
    let mut scenes = scenes.to_vec();
    for op in ops {
        match op {
            SceneOp::Add { id } => {
                if !scenes.contains(id) {
                    scenes.push(id.clone());
                }
            }
            SceneOp::Remove { id } => scenes.retain(|scene| scene != id),
            SceneOp::Reorder { ids } => scenes.clone_from(ids),
        }
    }
    scenes
}

fn patched(node: &Node, fields: &BTreeMap<String, FieldOp>) -> Option<Node> {
    let Value::Object(mut object) = serde_json::from_str(node.text()).ok()? else {
        return None;
    };
    for (key, field) in fields {
        match field {
            FieldOp::Put { value } => {
                object.insert(key.clone(), value.clone());
            }
            FieldOp::Delete => {
                object.remove(key);
            }
        }
    }
    Node::of(&Value::Object(object)).ok()
}

fn node_patch(before: &Node, after: &Node) -> Option<NodeOp> {
    if before == after {
        return None;
    }
    let whole = Some(NodeOp::Put {
        node: after.clone(),
    });
    let was: Value = serde_json::from_str(before.text()).ok()?;
    let is: Value = serde_json::from_str(after.text()).ok()?;
    let (Value::Object(was), Value::Object(is)) = (was, is) else {
        return whole;
    };
    let retyped = was.get("type") != is.get("type");
    if retyped {
        return whole;
    }
    let mut fields = BTreeMap::new();
    for (key, value) in &is {
        let changed = was.get(key) != Some(value);
        if changed {
            let value = value.clone();
            fields.insert(key.clone(), FieldOp::Put { value });
        }
    }
    for key in was.keys() {
        if !is.contains_key(key) {
            fields.insert(key.clone(), FieldOp::Delete);
        }
    }
    Some(NodeOp::Patch { fields })
}

#[cfg(test)]
mod tests;
