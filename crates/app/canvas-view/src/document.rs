//! A Grida document as its sync layer holds it, kept whole in one file: its nodes by id, its scene
//! order and the clock of the last diff written into it; Grida's diffs applied to it and taken
//! between two of them.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// A room's document.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Document {
    pub clock: u64,
    pub nodes: Map<String, Value>,
    pub scenes: Vec<String>,
}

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
    Put { node: Value },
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

impl DocumentDiff {
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty() && self.scenes.is_empty()
    }
}

impl Document {
    pub fn applied(&self, diff: &DocumentDiff) -> Document {
        let mut nodes = self.nodes.clone();
        for (id, op) in &diff.nodes {
            match op {
                NodeOp::Put { node } => {
                    nodes.insert(id.clone(), node.clone());
                }
                NodeOp::Patch { fields } => {
                    if let Some(Value::Object(node)) = nodes.get_mut(id) {
                        patched(node, fields);
                    }
                }
                NodeOp::Remove => {
                    nodes.remove(id);
                }
            }
        }
        let mut scenes = self.scenes.clone();
        for op in &diff.scenes {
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
        Document {
            clock: self.clock,
            nodes,
            scenes,
        }
    }

    pub fn holds(&self, diff: &DocumentDiff) -> bool {
        let applied = self.applied(diff);
        applied.nodes == self.nodes && applied.scenes == self.scenes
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

fn patched(node: &mut Map<String, Value>, fields: &BTreeMap<String, FieldOp>) {
    for (key, field) in fields {
        match field {
            FieldOp::Put { value } => {
                node.insert(key.clone(), value.clone());
            }
            FieldOp::Delete => {
                node.remove(key);
            }
        }
    }
}

fn node_patch(before: &Value, after: &Value) -> Option<NodeOp> {
    if before == after {
        return None;
    }
    let whole = Some(NodeOp::Put {
        node: after.clone(),
    });
    let (Value::Object(was), Value::Object(is)) = (before, after) else {
        return whole;
    };
    let retyped = was.get("type") != is.get("type");
    if retyped {
        return whole;
    }
    let mut fields = BTreeMap::new();
    for (key, value) in is {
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
