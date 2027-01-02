//! The conditional inverse of a draw. Fields and placements still as the draw set them go back.
//! A later child of something being removed comes up to its place in the tree; the editor sets
//! its coordinates in its new parent from where it stood on the canvas.
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::sync::Arc;

use borsh::{BorshDeserialize, BorshSerialize};

use super::laid::{Became, Edit, beside, in_order};
use super::{Document, Links, Node, Pictures, SCENES, Scene, parents};
use crate::fields::{self, Change};
use crate::file;

/// What takes an edit back: what it touched, as it was and as it left it.
#[derive(Clone, Debug)]
pub struct Back {
    nodes: BTreeMap<String, Became<Node>>,
    scenes: BTreeMap<String, Became<Scene>>,
    /// The children of what the edit touched something under.
    tree: [Arc<Links>; 2],
    /// Those of the nodes as they were, which the canvas may have let go of since.
    pictures: Pictures,
}

pub struct Restored {
    pub document: Document,
    pub lifted: Vec<String>,
}

/// The nodes as they were and as they were left, each a canvas's file that has them side by side.
#[derive(BorshSerialize, BorshDeserialize)]
struct Filed {
    nodes: [Vec<u8>; 2],
    tree: [Links; 2],
}

impl Back {
    /// What takes back `edit`, which was made on `before`.
    pub fn of(before: &Document, edit: Edit) -> Back {
        let were = edit.nodes.values().filter_map(|[was, _]| was.as_ref());
        let named: BTreeSet<&str> = were.flat_map(|node| file::named(node.record())).collect();
        let pictures = before.pictures.iter();
        let pictures = pictures.filter(|(name, _)| named.contains(name.as_str()));
        Back {
            pictures: pictures
                .map(|(name, picture)| (name.clone(), picture.clone()))
                .collect(),
            nodes: edit.nodes,
            scenes: edit.scenes,
            tree: edit.tree,
        }
    }

    pub fn write(&self) -> io::Result<Vec<u8>> {
        let filed = Filed {
            nodes: [self.pile(0).write()?, self.pile(1).write()?],
            tree: self.touched(),
        };
        borsh::to_vec(&filed)
    }

    pub fn read(back: &[u8]) -> io::Result<Back> {
        let filed: Filed = borsh::from_slice(back)?;
        let read = |file: &Vec<u8>| {
            let mut document = Document::read(file, &Document::default())?;
            // The first scene only holds the loose nodes, whatever its id.
            if let Some(id) = document.scene_ids().first().cloned() {
                document.scenes.remove(&id);
            }
            Ok::<_, file::Unread>(document)
        };
        let [was, is] = filed.nodes.each_ref().map(read);
        let (was, is) = (
            was.map_err(io::Error::other)?,
            is.map_err(io::Error::other)?,
        );
        Ok(Back {
            nodes: both(was.nodes, is.nodes),
            scenes: both(was.scenes, is.scenes),
            tree: filed.tree.map(Arc::new),
            pictures: was.pictures,
        })
    }

    fn pile(&self, state: usize) -> Document {
        let nodes = self.nodes.iter();
        let nodes = nodes.filter_map(|(id, became)| Some((id.clone(), became[state].clone()?)));
        let nodes: BTreeMap<String, Node> = nodes.collect();
        let scenes = self.scenes.iter();
        let scenes = scenes.filter_map(|(id, became)| Some((id.clone(), became[state].clone()?)));
        let mut pile = Document {
            nodes,
            scenes: scenes.collect(),
            pictures: self.pictures.clone(),
            ..Document::default()
        };
        let id = pile.free_id("taken back".to_owned());
        let scenes = std::iter::once(id.clone()).chain(pile.scenes.keys().cloned());
        let tree = [
            (SCENES.to_owned(), scenes.collect()),
            (id.clone(), pile.nodes.keys().cloned().collect()),
        ];
        pile.scenes.insert(id, Scene::default());
        pile.relink(tree.map(|(parent, children)| (parent, Some(children))));
        pile
    }

    /// Both trees without the parents that hold the same, and nothing the edit touched.
    fn touched(&self) -> [Links; 2] {
        let holds_touched = |children: &&Vec<String>| {
            let mut children = children.iter();
            children.any(|child| self.nodes.contains_key(child))
        };
        let [was, is] = &self.tree;
        let mut touched = [Links::new(), Links::new()];
        for (parent, both) in beside(was, is) {
            let is_another = both[0] != both[1];
            for (tree, children) in touched.iter_mut().zip(both) {
                let children = children.filter(|children| is_another || holds_touched(children));
                tree.extend(children.map(|children| (parent.clone(), children.clone())));
            }
        }
        touched
    }

    /// What the edit put somewhere, and somebody put elsewhere since.
    fn put_elsewhere(&self, now: &Document) -> BTreeSet<&str> {
        let [was, is] = &self.tree;
        let (stood, left, stands) = (parents(was), parents(is), parents(now.links()));
        let nodes = self.nodes.iter().filter_map(|(id, became)| {
            let [Some(was), Some(is)] = became else {
                return None;
            };
            let id = id.as_str();
            let place = fields::place(is.record());
            let is_put = stood.get(id) != left.get(id) || fields::place(was.record()) != place;
            let is_there = left.get(id) == stands.get(id)
                && (now.nodes.get(id)).is_some_and(|now| fields::place(now.record()) == place);
            (is_put && !is_there).then_some(id)
        });
        nodes.collect()
    }

    pub fn over(&self, now: &Document) -> Result<Restored, String> {
        let elsewhere = self.put_elsewhere(now);
        let mut document = now.clone();
        // The same name may point at a newer picture. Undo the layer edit, not that change.
        for (name, picture) in &self.pictures {
            document
                .pictures
                .entry(name.clone())
                .or_insert_with(|| picture.clone());
        }
        let mut goes = BTreeSet::new();
        let mut restored = BTreeSet::new();
        for (id, became) in &self.nodes {
            match (became, now.nodes.get(id)) {
                ([None, Some(_)], Some(_)) => {
                    goes.insert(id.as_str());
                    document.nodes.remove(id);
                }
                ([Some(was), None], None) => {
                    restored.insert(id.as_str());
                    document.nodes.insert(id.clone(), was.clone());
                }
                ([Some(was), Some(is)], Some(now)) => {
                    let mut was = was.clone();
                    if elsewhere.contains(id.as_str()) {
                        let mut record = was.record().clone();
                        fields::put(&mut record, fields::place(is.record()));
                        was = Node::of(record, was.name.clone(), was.is_locked);
                    }
                    let node = Node::changed(Change::TakenBack, now, is, &was);
                    document.nodes.insert(id.clone(), node);
                }
                _ => {}
            }
        }
        for (id, became) in &self.scenes {
            if let ([Some(was), Some(is)], Some(now)) = (became, document.scenes.get_mut(id)) {
                *now = Scene::changed(Change::TakenBack, now, is, was);
            }
        }
        let [was, is] = self.tree.each_ref().map(Arc::as_ref);
        let links = now.links();
        let (here, left) = (parents(links), parents(is));
        let mut returns = BTreeMap::new();
        for (id, parent) in parents(was) {
            let is_moved = left.get(id).is_some_and(|left| *left != parent);
            let returns_here = restored.contains(id) || (is_moved && !elsewhere.contains(id));
            if !returns_here {
                continue;
            }
            let stands =
                document.nodes.contains_key(parent) || document.scenes.contains_key(parent);
            if !stands {
                return Err(format!("{id} cannot go back: {parent} was removed since"));
            }
            returns.insert(id, parent);
        }
        let mut lifted = Vec::new();
        let mut result = Links::new();
        let all: BTreeSet<_> = links.keys().chain(was.keys()).collect();
        for parent in all
            .into_iter()
            .filter(|parent| !goes.contains(parent.as_str()))
        {
            let before = was.get(parent).map_or(&[][..], Vec::as_slice);
            let after = is.get(parent).map_or(&[][..], Vec::as_slice);
            let mut stack: Vec<_> = links.get(parent).into_iter().flatten().rev().collect();
            let mut children = Vec::new();
            while let Some(id) = stack.pop() {
                if goes.contains(id.as_str()) {
                    stack.extend(links.get(id).into_iter().flatten().rev());
                } else if !returns.contains_key(id.as_str()) {
                    if here.get(id.as_str()).copied() != Some(parent.as_str()) {
                        lifted.push(id.clone());
                    }
                    children.push(id.clone());
                }
            }
            if !before.is_empty() {
                restore_order(&mut children, before, after, &elsewhere);
                let added = before
                    .iter()
                    .filter(|id| returns.get(id.as_str()).copied() == Some(parent.as_str()));
                let held = children.iter().chain(added).map(String::as_str).collect();
                children = in_order(&held, &children, before);
            }
            if !children.is_empty() {
                result.insert(parent.clone(), children);
            }
        }
        let up = parents(&result);
        for id in returns.keys() {
            let mut ancestors =
                std::iter::successors(up.get(id).copied(), |parent| up.get(parent).copied());
            if ancestors.nth(up.len()).is_some() {
                return Err(format!("{id} cannot go back inside itself"));
            }
        }
        if *links != result {
            document.tree = Arc::new(result);
        }
        Ok(Restored { document, lifted })
    }
}

/// Two maps of the same as one.
fn both<T: Clone>(
    was: BTreeMap<String, T>,
    is: BTreeMap<String, T>,
) -> BTreeMap<String, Became<T>> {
    let ids: BTreeSet<&String> = was.keys().chain(is.keys()).collect();
    let both = ids
        .into_iter()
        .map(|id| (id.clone(), [was.get(id).cloned(), is.get(id).cloned()]));
    both.collect()
}

fn restore_order(
    now: &mut [String],
    before: &[String],
    after: &[String],
    changed: &BTreeSet<&str>,
) {
    let slots: BTreeMap<_, _> = now
        .iter()
        .enumerate()
        .map(|(n, id)| (id.clone(), n))
        .collect();
    let kept = |id: &&String| slots.contains_key(*id) && !changed.contains(id.as_str());
    let kept: BTreeSet<_> = before.iter().filter(kept).collect();
    let after: Vec<_> = after.iter().filter(|id| kept.contains(*id)).collect();
    let rank: BTreeMap<_, _> = after.iter().copied().zip(0..).collect();
    let before: Vec<_> = before.iter().filter(|id| rank.contains_key(*id)).collect();
    if before == after {
        return;
    }
    let (mut first, mut last) = (0, 0);
    for (index, &id) in before.iter().enumerate() {
        last = last.max(rank[id]);
        if index < last {
            continue;
        }
        let group = &after[first..=last];
        let positions = group.iter().map(|id| slots[*id]);
        let untouched = positions.clone().is_sorted();
        if untouched {
            for (slot, original) in positions.zip(&before[first..=last]) {
                now[slot].clone_from(original);
            }
        }
        first = last + 1;
    }
}
