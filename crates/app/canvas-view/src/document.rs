//! A Grida document kept whole in one file: its nodes by id, each as its original JSON text shared by
//! every copy and by the document read next, its scene order and the clock of its last save; edits of
//! it applied, told between two documents, and laid over others'.
mod laid;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::value::{RawValue, to_raw_value};
use serde_json::{Map, Value};

pub use laid::Drawn;

use crate::stage::Area;

/// What a canvas's file holds.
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

/// A node keeps the file's spelling. It equals one made by `Node::of` with the same JSON value,
/// whatever the whitespace and object key order. Only a comparison of different texts needs both values.
#[derive(Clone, Debug)]
pub struct Node(Arc<RawValue>);

/// What an edit does to a document, in Grida's own words for it.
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
    pub fn of(value: &impl Serialize) -> Result<Node, serde_json::Error> {
        Ok(Node(Arc::from(to_raw_value(value)?)))
    }

    pub fn text(&self) -> &str {
        self.0.get()
    }

    fn difference(&self, other: &Node) -> serde_json::Result<Option<(Value, Value)>> {
        if Arc::ptr_eq(&self.0, &other.0) {
            return Ok(None);
        }
        if self.text() == other.text() {
            return Ok(None);
        }
        let was = serde_json::from_str(self.text())?;
        let is = serde_json::from_str(other.text())?;
        Ok((was != is).then_some((was, is)))
    }

    pub fn locked(&self) -> bool {
        self.read::<Lock>().locked
    }

    pub fn fields(&self) -> Map<String, Value> {
        self.read()
    }

    fn read<T: for<'de> Deserialize<'de> + Default>(&self) -> T {
        serde_json::from_str(self.text()).unwrap_or_default()
    }
}

impl PartialEq for Node {
    fn eq(&self, other: &Node) -> bool {
        matches!(self.difference(other), Ok(None))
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
                None => Node(Arc::from(filed.to_owned())),
            };
            (id, node)
        });
        Ok(Document {
            clock: file.clock,
            nodes: nodes.collect(),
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

    /// Whether both show the same, whenever each was saved.
    pub fn shows(&self, other: &Document) -> bool {
        self.nodes == other.nodes && self.scenes == other.scenes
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

const META: &str = "__doc_meta__";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    pub id: String,
    pub name: String,
    pub scene: String,
}

/// Each node's children by id, in the order they are drawn.
pub type Links = BTreeMap<String, Vec<String>>;

/// The links the document's meta node keeps.
#[derive(Default, Deserialize)]
struct Meta {
    #[serde(default)]
    links: Map<String, Value>,
}

/// The pictures the document's meta node keeps, by the name its nodes call them by.
#[derive(Default, Deserialize)]
struct Pictures {
    #[serde(default)]
    images: Map<String, Value>,
}

#[derive(Default, Deserialize)]
struct Lock {
    #[serde(default)]
    locked: bool,
}

/// A node's name, if it has one.
#[derive(Default, Deserialize)]
struct Named {
    #[serde(default)]
    name: Value,
}

/// A node's place and size, as Grida lays it out.
#[derive(Default, Deserialize)]
struct LaidOut {
    #[serde(default)]
    layout_inset_left: Option<f32>,
    #[serde(default)]
    layout_inset_top: Option<f32>,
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

impl Document {
    pub fn links(&self) -> Links {
        let kept: Meta = self.nodes.get(META).map(Node::read).unwrap_or_default();
        let ids = |children: Value| match children {
            Value::Array(children) => (children.iter())
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
            _ => Vec::new(),
        };
        (kept.links.into_iter())
            .map(|(parent, children)| (parent, ids(children)))
            .collect()
    }

    /// Gives some nodes other children, or takes away what is kept of those with none to keep.
    pub fn relink(&mut self, changed: impl IntoIterator<Item = (String, Option<Vec<String>>)>) {
        let Some(meta) = self.nodes.get(META) else {
            return;
        };
        let Ok(Meta { mut links }) = serde_json::from_str(meta.text()) else {
            return;
        };
        for (parent, children) in changed {
            match children {
                Some(children) => links.insert(parent, Value::from(children)),
                None => links.remove(&parent),
            };
        }
        let links = FieldOp::Put {
            value: Value::Object(links),
        };
        let fields = BTreeMap::from([("links".to_owned(), links)]);
        if let Some(meta) = patched(meta, &fields) {
            self.nodes.insert(META.to_owned(), meta);
        }
    }

    pub fn meta(&self) -> Option<&Node> {
        self.nodes.get(META)
    }

    /// The pictures a meta node keeps.
    pub fn images_in(meta: &Node) -> Map<String, Value> {
        meta.read::<Pictures>().images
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
            unread.extend(links.get(&id).into_iter().flatten().rev().cloned());
        }
        words
    }

    pub fn frames(&self) -> Vec<Frame> {
        let links = self.links();
        let mut frames = Vec::new();
        for scene in &self.scenes {
            for id in links.get(scene).into_iter().flatten() {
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

    /// Where a frame stands on the canvas.
    pub fn frame_area(&self, id: &str) -> Option<Area> {
        let laid: LaidOut = self.nodes.get(id)?.read();
        Some(Area {
            at: [
                laid.layout_inset_left.unwrap_or_default(),
                laid.layout_inset_top.unwrap_or_default(),
            ],
            size: [laid.layout_target_width?, laid.layout_target_height?],
        })
    }

    pub fn frame_ratio(&self, id: &str) -> Option<f32> {
        let laid: LaidOut = self.nodes.get(id)?.read();
        let ratio = laid.layout_target_width? / laid.layout_target_height?;
        (ratio.is_finite() & (ratio > 0.)).then_some(ratio)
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
    let mut object: BTreeMap<String, Box<RawValue>> = serde_json::from_str(node.text()).ok()?;
    for (key, field) in fields {
        match field {
            FieldOp::Put { value } => {
                object.insert(key.clone(), to_raw_value(value).ok()?);
            }
            FieldOp::Delete => {
                object.remove(key);
            }
        }
    }
    Node::of(&object).ok()
}

fn node_patch(before: &Node, after: &Node) -> Option<NodeOp> {
    let whole = || {
        Some(NodeOp::Put {
            node: after.clone(),
        })
    };
    let (was, is) = match before.difference(after) {
        Ok(None) => return None,
        Ok(Some((Value::Object(was), Value::Object(is)))) => (was, is),
        Ok(Some(_)) | Err(_) => return whole(),
    };
    let retyped = was.get("type") != is.get("type");
    if retyped {
        return whole();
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
