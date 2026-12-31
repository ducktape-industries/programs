//! An edit laid over what others made of the document since it was made. An edit holds the tree (the
//! meta node's `links`, the scene order) and each of the document's own maps whole, so what it
//! changed of them is told from what it was made on, and only that goes over what stands.
use std::collections::{BTreeMap, BTreeSet};
use std::iter::successors;

use serde_json::{Map, Value, json};

use super::{Document, DocumentDiff, META, Node, NodeOp, SceneOp};
use super::{node_patch, patched, scenes_after};

const LINKS: &str = "links";
const SCENES: &str = "";

/// What an edit was made on, of the parts of a document it holds whole.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawn {
    meta: Option<Node>,
    scenes: Vec<String>,
}

/// Those parts read: the tree, and the meta node's other fields.
#[derive(PartialEq)]
struct Whole {
    fields: Map<String, Value>,
    tree: Tree,
}

/// Each node's children in order, the scenes under `SCENES`.
#[derive(PartialEq)]
struct Tree(BTreeMap<String, Vec<String>>);

/// Each node's parent and the child before it.
type Seats<'t> = BTreeMap<&'t str, (&'t str, Option<&'t str>)>;

/// Where each node lies once the edit is laid.
type Placed<'t> = BTreeMap<&'t str, Place<'t>>;

struct Place<'t> {
    parent: &'t str,
    is_the_edits: bool,
}

/// Where nodes lie now, in what the edit was made on and in what it made of that, and which stand.
struct Seating<'t, F> {
    now: Seats<'t>,
    base: Seats<'t>,
    edited: Seats<'t>,
    first_scene: Option<&'t str>,
    stands: F,
}

impl Drawn {
    pub fn after(&self, diff: &DocumentDiff) -> Drawn {
        let meta = match diff.nodes.get(META) {
            None => self.meta.clone(),
            Some(NodeOp::Put { node }) => Some(node.clone()),
            Some(NodeOp::Patch { fields }) => {
                (self.meta.as_ref()).and_then(|meta| patched(meta, fields))
            }
            Some(NodeOp::Remove) => None,
        };
        Drawn {
            meta,
            scenes: scenes_after(&self.scenes, &diff.scenes),
        }
    }

    fn whole(&self) -> Whole {
        let mut fields: Map<String, Value> = self.meta.as_ref().map(Node::read).unwrap_or_default();
        let links = fields.remove(LINKS);
        Whole {
            fields,
            tree: Tree::of(links.as_ref(), &self.scenes),
        }
    }
}

impl Document {
    pub fn drawn(&self) -> Drawn {
        Drawn {
            meta: self.nodes.get(META).cloned(),
            scenes: self.scenes.clone(),
        }
    }

    /// What `diff`, made on `seen`, is over the document as it stands now.
    pub fn laid(&self, diff: &DocumentDiff, seen: &Drawn) -> DocumentDiff {
        let drawn = self.drawn();
        let holds_wholes = diff.nodes.contains_key(META) | !diff.scenes.is_empty();
        if !holds_wholes | (*seen == drawn) {
            return diff.clone();
        }
        let (base, edited) = (seen.whole(), seen.after(diff).whole());
        let mut laid = diff.clone();
        laid.nodes.remove(META);
        laid.scenes.clear();
        if base == edited {
            return laid;
        }
        let now = drawn.whole();
        if base == now {
            return diff.clone();
        }
        let stands = |id: &str| match diff.nodes.get(id) {
            Some(NodeOp::Put { .. }) => true,
            Some(NodeOp::Remove) => false,
            Some(NodeOp::Patch { .. }) | None => self.nodes.contains_key(id),
        };
        let Tree(mut links) = now.tree.laid(&base.tree, &edited.tree, stands);
        let scenes = links.remove(SCENES).unwrap_or_default();
        if scenes != self.scenes {
            laid.scenes.push(SceneOp::Reorder { ids: scenes });
        }
        let mut fields = by_key(&now.fields, &base.fields, &edited.fields, changed_within);
        fields.insert(LINKS.to_owned(), json!(links));
        let meta = Node::of(&Value::Object(fields)).ok();
        let op = meta.and_then(|meta| match &drawn.meta {
            Some(now) => node_patch(now, &meta),
            None => (diff.nodes.get(META)).map(|_| NodeOp::Put { node: meta }),
        });
        laid.nodes.extend(op.map(|op| (META.to_owned(), op)));
        laid
    }
}

type Fields = Map<String, Value>;

fn keys<'f>(fields: &'f Fields, others: &'f Fields) -> BTreeSet<&'f String> {
    fields.keys().chain(others.keys()).collect()
}

type Pick = fn(Option<&Value>, Option<&Value>, Option<&Value>) -> Option<Value>;

fn by_key(now: &Fields, base: &Fields, edited: &Fields, pick: Pick) -> Fields {
    let picked = keys(now, edited).into_iter().filter_map(|key| {
        let value = pick(now.get(key), base.get(key), edited.get(key))?;
        Some((key.clone(), value))
    });
    picked.collect()
}

fn changed(now: Option<&Value>, base: Option<&Value>, edited: Option<&Value>) -> Option<Value> {
    match edited == base {
        true => now.cloned(),
        false => edited.cloned(),
    }
}

fn changed_within(
    now: Option<&Value>,
    base: Option<&Value>,
    edited: Option<&Value>,
) -> Option<Value> {
    let (Some(Value::Object(now)), Some(Value::Object(edited))) = (now, edited) else {
        return changed(now, base, edited);
    };
    let none = Fields::new();
    let base = base.and_then(Value::as_object).unwrap_or(&none);
    Some(Value::Object(by_key(now, base, edited, changed)))
}

fn parent_in<'t>(seats: &Seats<'t>, id: &str) -> Option<&'t str> {
    seats.get(id).map(|(parent, _)| *parent)
}

impl Tree {
    fn of(links: Option<&Value>, scenes: &[String]) -> Tree {
        let links = links.and_then(Value::as_object).into_iter().flatten();
        let children = links.filter_map(|(parent, ids)| {
            let ids = ids.as_array()?.iter().filter_map(Value::as_str);
            Some((parent.clone(), ids.map(str::to_owned).collect()))
        });
        let scenes = (SCENES.to_owned(), scenes.to_vec());
        Tree(children.chain([scenes]).collect())
    }

    fn under(&self, parent: &str) -> &[String] {
        self.0.get(parent).map_or(&[], Vec::as_slice)
    }

    fn seats(&self) -> Seats<'_> {
        let mut seats = Seats::new();
        for (parent, ids) in &self.0 {
            let mut before = None;
            for id in ids {
                seats.insert(id.as_str(), (parent.as_str(), before));
                before = Some(id.as_str());
            }
        }
        seats
    }

    fn laid(&self, base: &Tree, edited: &Tree, stands: impl Fn(&str) -> bool) -> Tree {
        let scenes = self.under(SCENES).iter().chain(edited.under(SCENES));
        let first_scene = scenes.map(String::as_str).find(|id| stands(id));
        let seating = Seating {
            now: self.seats(),
            base: base.seats(),
            edited: edited.seats(),
            first_scene,
            stands,
        };
        let mut held: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        for (id, place) in seating.placed() {
            held.entry(place.parent).or_default().insert(id);
        }
        let parents = (self.0.keys().chain(edited.0.keys())).map(String::as_str);
        let parents: BTreeSet<&str> = parents
            .filter(|id| (*id == SCENES) | (seating.stands)(id))
            .chain(held.keys().copied())
            .collect();
        let children = parents.into_iter().map(|parent| {
            let held = held.remove(parent).unwrap_or_default();
            let is_reordered = edited.under(parent) != base.under(parent);
            let (first, then) = match is_reordered {
                true => (edited, self),
                false => (self, edited),
            };
            let ids = in_order(&held, first.under(parent), then.under(parent));
            (parent.to_owned(), ids)
        });
        Tree(children.collect())
    }
}

fn in_order(held: &BTreeSet<&str>, first: &[String], then: &[String]) -> Vec<String> {
    let is_held = |id: &&str| held.contains(id);
    let first: Vec<&str> = (first.iter().map(String::as_str)).filter(is_held).collect();
    let mut placed: BTreeSet<&str> = first.iter().copied().collect();
    let mut newcomers: BTreeMap<Option<&str>, Vec<&str>> = BTreeMap::new();
    let mut before = None;
    for id in then.iter().map(String::as_str).filter(is_held) {
        match placed.insert(id) {
            true => newcomers.entry(before).or_default().push(id),
            false => before = Some(id),
        }
    }
    let mut order = newcomers.remove(&None).unwrap_or_default();
    for id in first {
        order.push(id);
        order.extend(newcomers.remove(&Some(id)).unwrap_or_default());
    }
    order.extend(held.difference(&placed));
    order.into_iter().map(str::to_owned).collect()
}

impl<'t, F: Fn(&str) -> bool> Seating<'t, F> {
    fn place(&self, id: &str, is_the_edits: bool) -> Option<Place<'t>> {
        let seats = match is_the_edits {
            true => &self.edited,
            false => &self.now,
        };
        let own = parent_in(seats, id)?;
        let standing = successors(Some(own), |up| parent_in(seats, up))
            .take(seats.len())
            .find(|up| (*up == SCENES) | (self.stands)(up));
        let parent = match standing {
            Some(parent) if (parent != SCENES) | (own == SCENES) => parent,
            _ => self.first_scene?,
        };
        Some(Place {
            parent,
            is_the_edits,
        })
    }

    fn placed(&self) -> Placed<'t> {
        let ids = self.now.keys().chain(self.edited.keys()).copied();
        let seated = ids.filter(|id| (self.stands)(id)).filter_map(|id| {
            let own = parent_in(&self.edited, id);
            let is_moved = own.is_some() & (own != parent_in(&self.base, id));
            let place = self.place(id, is_moved | !self.now.contains_key(id))?;
            Some((id, place))
        });
        let mut placed: Placed<'t> = seated.collect();
        while let Some(ring) = ring(&placed) {
            let is_turned = |id: &&str| {
                let is_now = placed.get(*id).is_some_and(|place| !place.is_the_edits);
                is_now & self.edited.contains_key(*id)
            };
            let turned: Vec<&'t str> = ring.into_iter().filter(is_turned).collect();
            if turned.is_empty() {
                break;
            }
            for id in turned {
                placed.extend(self.place(id, true).map(|place| (id, place)));
            }
        }
        placed
    }
}

fn ring<'t>(placed: &Placed<'t>) -> Option<Vec<&'t str>> {
    let mut clear: BTreeSet<&'t str> = BTreeSet::new();
    for start in placed.keys().copied() {
        let mut path: Vec<&'t str> = Vec::new();
        let mut at = Some(start);
        while let Some(id) = at.filter(|id| !clear.contains(*id)) {
            if let Some(from) = path.iter().position(|passed| *passed == id) {
                return Some(path.split_off(from));
            }
            path.push(id);
            at = placed.get(id).map(|place| place.parent);
        }
        clear.extend(path);
    }
    None
}
