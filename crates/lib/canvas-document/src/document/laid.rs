//! What was done to a canvas, laid over what others made of it since. An edit has each node it
//! touched as it was and as it is, and the tree before and after, so what it changed of them is told
//! by comparing, and only that goes over what stands.
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::iter::{from_fn, successors};
use std::sync::Arc;

use super::{Document, Links, Node, Pictures, SCENES, Scene, parents};
use crate::fields::Change;

/// Something as it was and as it is, none where there is none.
pub type Became<T> = [Option<T>; 2];

#[derive(Clone, Debug, Default)]
pub struct Edit {
    /// The nodes that are others now, or stand in others.
    pub nodes: BTreeMap<String, Became<Node>>,
    pub(super) scenes: BTreeMap<String, Became<Scene>>,
    /// Shared with the documents it is of.
    pub(super) tree: [Arc<Links>; 2],
    /// Those that came with it.
    pictures: Pictures,
}

/// The part of an edit that costs only what it touched to tell and to make: each thing as it was and
/// as it is, with none of the tree but the children that are others.
#[derive(Debug, Default)]
pub struct Did {
    /// The nodes that are others now, or stand in others.
    pub nodes: BTreeMap<String, Became<Node>>,
    pub(crate) scenes: BTreeMap<String, Became<Scene>>,
    /// The children of each node or scene that has others now, or has them in another order.
    pub links: BTreeMap<String, Became<Vec<String>>>,
    /// Those that came with it.
    pub(crate) pictures: Pictures,
}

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

impl Did {
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty() && self.scenes.is_empty() && self.links.is_empty()
    }
}

impl Edit {
    /// What was done, with the whole trees it was done between.
    pub(crate) fn of(did: Did, tree: [Arc<Links>; 2]) -> Edit {
        Edit {
            nodes: did.nodes,
            scenes: did.scenes,
            tree,
            pictures: did.pictures,
        }
    }

    pub fn is_empty(&self) -> bool {
        let [was, is] = &self.tree;
        self.nodes.is_empty() && self.scenes.is_empty() && was == is
    }
}

/// What either map has, side by side: both are gone through once, and nothing is looked up.
pub(crate) fn beside<'m, T>(
    was: &'m BTreeMap<String, T>,
    is: &'m BTreeMap<String, T>,
) -> impl Iterator<Item = (&'m String, [Option<&'m T>; 2])> {
    let (mut was, mut is) = (was.iter().peekable(), is.iter().peekable());
    from_fn(move || {
        let order = match (was.peek(), is.peek()) {
            (Some((one, _)), Some((other, _))) => one.cmp(other),
            (_, None) => Ordering::Less,
            (None, _) => Ordering::Greater,
        };
        let was = if order.is_le() { was.next() } else { None };
        let is = if order.is_ge() { is.next() } else { None };
        let (id, _) = was.or(is)?;
        Some((id, [was, is].map(|one| one.map(|(_, one)| one))))
    })
}

/// What is not the same in both, or counted among `also`.
fn between<T: Clone + PartialEq>(
    was: &BTreeMap<String, T>,
    is: &BTreeMap<String, T>,
    also: &BTreeSet<&str>,
) -> BTreeMap<String, Became<T>> {
    let differs = beside(was, is).filter(|(id, [was, is])| was != is || also.contains(id.as_str()));
    differs
        .map(|(id, became)| (id.clone(), became.map(Option::<&T>::cloned)))
        .collect()
}

/// Those that stand in a parent now that did not hold them before.
pub(crate) fn come<'t>(was: &[String], is: &'t [String]) -> impl Iterator<Item = &'t String> {
    let was: BTreeSet<&String> = was.iter().collect();
    is.iter().filter(move |id| !was.contains(id))
}

/// `edit`'s changes made to what stands. What others took out since stays out.
fn made<T: Clone>(
    stands: &mut BTreeMap<String, T>,
    edit: &BTreeMap<String, Became<T>>,
    changed: impl Fn(&T, &T, &T) -> T,
) {
    for (id, became) in edit {
        match became {
            [_, None] => {
                stands.remove(id);
            }
            [None, Some(is)] => {
                stands.insert(id.clone(), is.clone());
            }
            [Some(was), Some(is)] => {
                if let Some(now) = stands.get_mut(id) {
                    *now = changed(now, was, is);
                }
            }
        }
    }
}

impl Document {
    /// The nodes that are others in `after`, and those, the scenes among them, in which others stand
    /// there or in another order.
    pub fn unlike<'d>(&'d self, after: &'d Document) -> BTreeSet<&'d str> {
        let nodes = beside(&self.nodes, &after.nodes);
        let nodes = nodes.filter(|(_, [was, is])| was != is).map(|(id, _)| id);
        let is_one_tree = Arc::ptr_eq(&self.tree, &after.tree);
        let links = (!is_one_tree).then(|| beside(&self.tree, &after.tree));
        let links = links.into_iter().flatten();
        let links = links.filter(|(_, [was, is])| was != is).map(|(id, _)| id);
        nodes.chain(links).map(String::as_str).collect()
    }

    /// What takes this one to `after`.
    pub fn edit_to(&self, after: &Document) -> Edit {
        let mut moved = BTreeSet::new();
        if !Arc::ptr_eq(&self.tree, &after.tree) {
            let differ = beside(&self.tree, &after.tree).filter(|(_, [was, is])| was != is);
            let children =
                differ.map(|(_, both)| both.map(|ids| ids.map_or(&[][..], Vec::as_slice)));
            let come = children.flat_map(|[was, is]| come(was, is));
            moved.extend(come.map(String::as_str));
        }
        let pictures = after.pictures.iter();
        let pictures = pictures.filter(|(name, _)| !self.pictures.contains_key(*name));
        Edit {
            nodes: between(&self.nodes, &after.nodes, &moved),
            scenes: between(&self.scenes, &after.scenes, &BTreeSet::new()),
            tree: [Arc::clone(&self.tree), Arc::clone(&after.tree)],
            pictures: pictures
                .map(|(name, picture)| (name.clone(), picture.clone()))
                .collect(),
        }
    }

    /// The document as it stands with `edit` made in it, which may have been made on an older one.
    pub fn laid(&self, edit: &Edit) -> Document {
        let mut laid = self.clone();
        made(&mut laid.nodes, &edit.nodes, |now, was, is| {
            Node::changed(Change::Made, now, was, is)
        });
        made(&mut laid.scenes, &edit.scenes, |now, was, is| {
            Scene::changed(Change::Made, now, was, is)
        });
        laid.pictures.extend(edit.pictures.clone());
        let [base, edited] = &edit.tree;
        if base == edited || self.tree == *edited {
            return laid;
        }
        if self.tree == *base {
            laid.tree = Arc::clone(edited);
            return laid;
        }
        let stands = |id: &str| laid.nodes.contains_key(id) || laid.scenes.contains_key(id);
        let tree = joined(&self.tree, base, edited, stands);
        let seated = parents(&tree);
        laid.nodes.retain(|id, _| seated.contains_key(id.as_str()));
        laid.tree = Arc::new(tree);
        laid
    }

    /// Has it be what `did` made of it.
    pub fn does(&mut self, did: &Did) {
        fn set<T: Clone>(all: &mut BTreeMap<String, T>, became: &BTreeMap<String, Became<T>>) {
            for (id, [_, is]) in became {
                match is {
                    Some(is) => all.insert(id.clone(), is.clone()),
                    None => all.remove(id),
                };
            }
        }
        set(&mut self.nodes, &did.nodes);
        set(&mut self.scenes, &did.scenes);
        let links = did.links.iter();
        self.relink(links.map(|(parent, [_, is])| (parent.clone(), is.clone())));
        self.pictures.extend(did.pictures.clone());
    }

    /// Whether `edit` would change nothing more.
    pub fn holds(&self, edit: &Edit) -> bool {
        self.laid(edit) == *self
    }
}

fn under<'t>(tree: &'t Links, parent: &str) -> &'t [String] {
    tree.get(parent).map_or(&[], Vec::as_slice)
}

fn seats(tree: &Links) -> Seats<'_> {
    let mut seats = Seats::new();
    for (parent, ids) in tree {
        let mut before = None;
        for id in ids {
            seats.insert(id.as_str(), (parent.as_str(), before));
            before = Some(id.as_str());
        }
    }
    seats
}

/// The tree as it stands, with what took `base` to `edited` done to it.
fn joined(now: &Links, base: &Links, edited: &Links, stands: impl Fn(&str) -> bool) -> Links {
    let scenes = under(now, SCENES).iter().chain(under(edited, SCENES));
    let first_scene = scenes.map(String::as_str).find(|id| stands(id));
    let seating = Seating {
        now: seats(now),
        base: seats(base),
        edited: seats(edited),
        first_scene,
        stands,
    };
    let mut held: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for (id, place) in seating.placed() {
        held.entry(place.parent).or_default().insert(id);
    }
    let children = held.into_iter().map(|(parent, held)| {
        let is_reordered = under(edited, parent) != under(base, parent);
        let (first, then) = match is_reordered {
            true => (edited, now),
            false => (now, edited),
        };
        let ids = in_order(&held, under(first, parent), under(then, parent));
        (parent.to_owned(), ids)
    });
    children.collect()
}

fn parent_in<'t>(seats: &Seats<'t>, id: &str) -> Option<&'t str> {
    seats.get(id).map(|(parent, _)| *parent)
}

pub(super) fn in_order(held: &BTreeSet<&str>, first: &[String], then: &[String]) -> Vec<String> {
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
