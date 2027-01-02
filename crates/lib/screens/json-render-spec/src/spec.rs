//! A spec as json-render 0.24.0 writes it (`root`, flat `elements`, `state`), with `queries` of our
//! own, hydrated from a whole or cut-off JSON text, from SpecStream JSONL patches as they stream, or
//! from the nested tree a model may write instead.
use std::collections::BTreeMap;
use std::rc::Rc;

use serde_json::{Map, Value, json};

use crate::flow::Withheld;
use crate::queries::Questions;
use crate::{flow, partial, pointer, queries};

/// A spec: the root element's key, its elements by key, its initial state, what it asks as its
/// reader and what of the screen that keeps in, whether its text has been read whole, and how many
/// bytes that text is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spec {
    pub root: Option<String>,
    pub elements: BTreeMap<String, Element>,
    pub state: Value,
    pub queries: Questions,
    pub withheld: Withheld,
    pub complete: bool,
    pub bytes: usize,
}

/// One element: its catalog type, props, children's keys, and its `visible`, `on`, `repeat` and
/// `watch` fields.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Element {
    pub kind: String,
    pub props: Map<String, Value>,
    pub children: Vec<String>,
    pub visible: Option<Value>,
    pub on: BTreeMap<String, Vec<Value>>,
    pub repeat: Option<Repeat>,
    pub watch: BTreeMap<String, Vec<Value>>,
}

/// A repeat: the state array whose items each draw the children, and the item field keying them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Repeat {
    pub state_path: Value,
    pub key: Option<String>,
}

impl Repeat {
    /// The state path of the repeated array: its own, or a field of the row at `base`.
    pub fn path(&self, base: Option<&str>) -> Option<String> {
        match &self.state_path {
            Value::String(path) => Some(path.clone()),
            path => Some(pointer::within(base?, pointer::row_field(path)?)),
        }
    }
}

const ELEMENT_FIELDS: [&str; 4] = ["visible", "on", "repeat", "watch"];

fn bindings(value: Option<&Value>) -> BTreeMap<String, Vec<Value>> {
    let Some(Value::Object(map)) = value else {
        return BTreeMap::new();
    };
    map.iter()
        .map(|(event, binding)| {
            let list = match binding {
                Value::Array(list) => list.clone(),
                one => vec![one.clone()],
            };
            (event.clone(), list)
        })
        .collect()
}

impl Element {
    pub fn read(value: &Value) -> Option<Self> {
        let map = value.as_object()?;
        let kind = map.get("type")?.as_str()?.to_owned();
        let mut props = map
            .get("props")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let mut fields: Map<String, Value> = Map::new();
        for name in ELEMENT_FIELDS {
            let moved_out_of_props = props.remove(name);
            if let Some(value) = map.get(name).cloned().or(moved_out_of_props) {
                fields.insert(name.to_owned(), value);
            }
        }
        let children = map
            .get("children")
            .and_then(Value::as_array)
            .map(|children| {
                children
                    .iter()
                    .filter_map(|child| child.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        let repeat = fields.get("repeat").and_then(|repeat| {
            Some(Repeat {
                state_path: repeat.get("statePath")?.clone(),
                key: repeat.get("key").and_then(Value::as_str).map(str::to_owned),
            })
        });
        Some(Self {
            kind,
            props,
            children,
            visible: fields.get("visible").cloned(),
            on: bindings(fields.get("on")),
            repeat,
            watch: bindings(fields.get("watch")),
        })
    }
}

fn nested_to_flat(node: &Value, elements: &mut Map<String, Value>) -> String {
    let key = format!("el-{}", elements.len());
    elements.insert(key.clone(), Value::Null);
    let mut flat = node.as_object().cloned().unwrap_or_default();
    let children = match flat.remove("children") {
        Some(Value::Array(children)) => children
            .iter()
            .map(|child| match child {
                Value::String(key) => key.clone(),
                nested => nested_to_flat(nested, elements),
            })
            .map(Value::String)
            .collect(),
        _ => Vec::new(),
    };
    flat.insert("children".to_owned(), Value::Array(children));
    elements.insert(key.clone(), Value::Object(flat));
    key
}

impl Spec {
    pub fn read(value: &Value) -> Self {
        let nested_root = value.get("root").filter(|root| root.is_object());
        let is_nested_tree = value.get("type").is_some();
        let (root, elements) = match (nested_root, is_nested_tree) {
            (Some(tree), _) => {
                let mut elements = Map::new();
                let root = nested_to_flat(tree, &mut elements);
                (Some(root), Value::Object(elements))
            }
            (None, true) => {
                let mut elements = Map::new();
                let root = nested_to_flat(value, &mut elements);
                (Some(root), Value::Object(elements))
            }
            (None, false) => (
                value.get("root").and_then(Value::as_str).map(str::to_owned),
                value.get("elements").cloned().unwrap_or(Value::Null),
            ),
        };
        let elements: BTreeMap<String, Element> = elements
            .as_object()
            .map(|elements| {
                elements
                    .iter()
                    .filter_map(|(key, element)| Some((key.clone(), Element::read(element)?)))
                    .collect()
            })
            .unwrap_or_default();
        let state = value.get("state").cloned().unwrap_or(Value::Null);
        let queries = queries::read(value.get("queries"), &state);
        let asked = queries.iter().filter(|(_, question)| question.is_ok());
        let withheld = flow::withheld(&elements, asked.map(|(path, _)| path));
        Self {
            root,
            elements,
            state,
            queries,
            withheld,
            complete: false,
            bytes: 0,
        }
    }
}

fn starts_as_patches(source: &str) -> bool {
    let first = source.lines().map(str::trim).find(|line| !line.is_empty());
    first.is_some_and(|line| line.starts_with("{\"op\""))
}

fn patch_of(line: &str) -> Option<Value> {
    serde_json::from_str::<Value>(line.trim())
        .ok()
        .filter(pointer::is_patch)
}

fn empty_document() -> Value {
    json!({ "root": null, "elements": {} })
}

fn whole_json(body: &str) -> Result<Value, String> {
    serde_json::from_str(body).map_err(|error| format!("the JSON is not whole: {error}"))
}

fn patched_whole(body: &str) -> Result<Value, String> {
    let mut document = empty_document();
    for (index, line) in body.lines().enumerate() {
        let line_number = index + 1;
        let is_blank = line.trim().is_empty();
        if is_blank {
            continue;
        }
        let Some(patch) = patch_of(line) else {
            return Err(format!("line {line_number} is not a JSON patch"));
        };
        pointer::apply(&mut document, &patch, body.len())
            .map_err(|why| format!("line {line_number}: {why}"))?;
    }
    Ok(document)
}

pub fn read_whole(source: &str) -> Result<Spec, String> {
    let body = source.trim();
    let document = match starts_as_patches(body) {
        true => patched_whole(body),
        false => whole_json(body),
    }?;
    let mut spec = Spec::read(&document);
    spec.complete = true;
    spec.bytes = body.len();
    Ok(spec)
}

/// What a source has built so far: fed the source again each time it grows, it applies only the
/// SpecStream lines it has not applied yet.
#[derive(Clone, Debug, Default)]
pub struct Hydrator {
    source: String,
    consumed: usize,
    patches: bool,
    document: Value,
    spec: Rc<Spec>,
}

impl Hydrator {
    pub fn feed(&mut self, source: &str) -> Rc<Spec> {
        if self.source == source {
            return self.spec.clone();
        }
        let applied = &self.source[..self.consumed];
        let grows = self.patches & source.starts_with(applied);
        if !grows {
            *self = Self {
                patches: starts_as_patches(source),
                document: empty_document(),
                ..Self::default()
            };
        }
        self.source = source.to_owned();
        let spec = match self.patches {
            true => self.patched(),
            false => Self::whole(source),
        };
        self.spec = Rc::new(Spec {
            bytes: source.trim().len(),
            ..spec
        });
        self.spec.clone()
    }

    fn patched(&mut self) -> Spec {
        let rest = &self.source[self.consumed..];
        let mut used = 0;
        for line in rest.split_inclusive('\n') {
            if !line.ends_with('\n') {
                break;
            }
            if let Some(patch) = patch_of(line) {
                let _ = pointer::apply(&mut self.document, &patch, self.source.len());
            }
            used += line.len();
        }
        self.consumed += used;
        let tail = &self.source[self.consumed..];
        let mut spec = match patch_of(tail) {
            Some(patch) => {
                let mut document = self.document.clone();
                let _ = pointer::apply(&mut document, &patch, self.source.len());
                Spec::read(&document)
            }
            None => Spec::read(&self.document),
        };
        spec.complete = true;
        spec
    }

    fn whole(source: &str) -> Spec {
        let body = source.trim();
        let Some(value) = partial::complete(body) else {
            return Spec::default();
        };
        let mut spec = Spec::read(&value);
        spec.complete = serde_json::from_str::<Value>(body).is_ok();
        spec
    }
}
