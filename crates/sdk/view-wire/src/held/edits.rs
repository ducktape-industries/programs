//! Patches put into a tree in place, kept as what they touched of the nodes that stand.

use crate::frame_sanitize::takes_focus;
use crate::{Node, Patch};
use std::collections::BTreeMap;

/// Where a child that was put in stood before.
pub(super) const NOWHERE: u32 = u32::MAX;

/// What became of a child that stood: another node in its place, or edits of it and below it.
#[derive(Debug)]
pub(super) enum Edit {
    Anew,
    Within(Edits),
}

/// What patches touched of a node that stands, its children told by where they stood.
#[derive(Debug, Default)]
pub(super) struct Edits {
    pub(super) own: bool,
    pub(super) renames_rows: bool,
    pub(super) took_focus: bool,
    pub(super) stood: Option<Vec<u32>>,
    pub(super) below: BTreeMap<u32, Edit>,
}

impl Edits {
    pub(super) fn is_empty(&self) -> bool {
        let touched = self.own | self.stood.is_some();
        !touched & self.below.is_empty()
    }

    /// Each child touched below, by its index now and where it stood.
    pub(super) fn touched(&self) -> Vec<(usize, u32)> {
        let Some(stood) = &self.stood else {
            return self.below.keys().map(|at| (*at as usize, *at)).collect();
        };
        let placed = stood.iter().copied().enumerate();
        placed
            .filter(|(_, stood)| self.below.contains_key(stood))
            .collect()
    }

    /// Each of `count` children, by its index now and where it stood.
    pub(super) fn placed(&self, count: usize) -> Vec<(usize, u32)> {
        match &self.stood {
            Some(stood) => stood.iter().copied().enumerate().collect(),
            None => (0..count).map(|index| (index, index as u32)).collect(),
        }
    }

    fn stood_at(&self, index: u32) -> u32 {
        match &self.stood {
            Some(stood) => stood[index as usize],
            None => index,
        }
    }

    fn within(&mut self, index: u32) -> Option<&mut Edits> {
        let stood = self.stood_at(index);
        if stood == NOWHERE {
            return None;
        }
        let edit = self.below.entry(stood);
        match edit.or_insert_with(|| Edit::Within(Self::default())) {
            Edit::Within(edits) => Some(edits),
            Edit::Anew => None,
        }
    }

    fn put_anew(&mut self, index: u32) {
        let stood = self.stood_at(index);
        if stood != NOWHERE {
            self.below.insert(stood, Edit::Anew);
        }
    }

    fn put_own(&mut self, index: u32, before: &Node, now: &Node) {
        let is_kind = std::mem::discriminant(before) == std::mem::discriminant(now);
        let is_named_alike = before.identity() == now.identity();
        if !(is_kind & is_named_alike) {
            return self.put_anew(index);
        }
        if let Some(edits) = self.within(index) {
            edits.own = true;
            edits.renames_rows |= names_rows_otherwise(before, now);
            edits.took_focus |= takes_focus(before);
        }
    }

    fn places(&mut self, count: usize) -> &mut Vec<u32> {
        self.stood
            .get_or_insert_with(|| (0..count as u32).collect())
    }
}

fn names_rows_otherwise(before: &Node, now: &Node) -> bool {
    match (before, now) {
        (Node::List { range_start: a, .. }, Node::List { range_start: b, .. }) => a != b,
        (Node::UniformList { indices: a, .. }, Node::UniformList { indices: b, .. }) => a != b,
        _ => false,
    }
}

/// Puts one patch into `root`, the only child of `top`.
pub(super) fn put(root: &mut Node, top: &mut Edits, patch: Patch) -> Result<(), &'static str> {
    let (path, change) = match patch {
        Patch::Replace { path, node } => (path, Change::Replace(node)),
        Patch::Props { path, node } => (path, Change::Props(node)),
        Patch::Insert { path, index, node } => {
            (path, Change::Rows(Rows::Insert(index, Box::new(node))))
        }
        Patch::Remove { path, index } => (path, Change::Rows(Rows::Remove(index))),
        Patch::Move { path, from, to } => (path, Change::Rows(Rows::Move(from, to))),
    };
    let mut target = root;
    let mut holder = Some(top);
    let mut at = 0;
    for index in path {
        if matches!(target, Node::Unknown { .. }) {
            return Ok(());
        }
        target = target
            .children_mut()
            .get_mut(index as usize)
            .ok_or("a path to no node")?;
        holder = holder.and_then(|holder| holder.within(at));
        at = index;
    }
    let is_unknown = matches!(target, Node::Unknown { .. });
    match change {
        Change::Replace(node) => {
            *target = node;
            if let Some(holder) = holder {
                holder.put_anew(at);
            }
        }
        _ if is_unknown => {}
        Change::Props(mut node) => {
            let children = target.detach();
            node.attach(children).ok_or("props of another arity")?;
            let before = std::mem::replace(target, node);
            if let Some(holder) = holder {
                holder.put_own(at, &before, target);
            }
        }
        Change::Rows(rows) => {
            let list = target.child_list_mut().ok_or("a list edit on no list")?;
            if !rows.fits(list.len()) {
                return Err("an index past the list");
            }
            if let Some(edits) = holder.and_then(|holder| holder.within(at)) {
                rows.follow(edits.places(list.len()));
            }
            rows.put(list);
        }
    }
    Ok(())
}

/// What a patch does to the node at its path.
enum Change {
    Replace(Node),
    Props(Node),
    Rows(Rows),
}

/// What a patch does to the children of the node at its path.
enum Rows {
    Insert(u32, Box<Node>),
    Remove(u32),
    Move(u32, u32),
}

impl Rows {
    fn fits(&self, count: usize) -> bool {
        match self {
            Self::Insert(index, _) => *index as usize <= count,
            Self::Remove(index) => (*index as usize) < count,
            Self::Move(from, to) => (*from.max(to) as usize) < count,
        }
    }

    fn follow(&self, stood: &mut Vec<u32>) {
        match self {
            Self::Insert(index, _) => stood.insert(*index as usize, NOWHERE),
            Self::Remove(index) => {
                stood.remove(*index as usize);
            }
            Self::Move(from, to) => {
                let at = stood.remove(*from as usize);
                stood.insert(*to as usize, at);
            }
        }
    }

    fn put(self, list: &mut Vec<Node>) {
        match self {
            Self::Insert(index, node) => list.insert(index as usize, *node),
            Self::Remove(index) => {
                list.remove(index as usize);
            }
            Self::Move(from, to) => {
                let node = list.remove(from as usize);
                list.insert(to as usize, node);
            }
        }
    }
}
