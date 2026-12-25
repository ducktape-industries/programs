//! What a frame moved of the tree a host holds, said by the names of its nodes.

use super::settle::Settling;
use super::{Held, Walk};
use crate::filed::Place;
use crate::{ElementIdWire, Node, Styles, diff};
use std::collections::HashSet;

/// The names that came, left or were put anew, with all below them, and the names that stand
/// whose own nodes changed: the named node and the ones below it no other name holds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Moved {
    pub(super) own: HashSet<Vec<ElementIdWire>>,
    pub(super) anew: HashSet<Vec<ElementIdWire>>,
}

impl Moved {
    /// What tells `now` from `before`, for a tree that arrives whole.
    pub fn between(before: &Held, now: &Held) -> Self {
        let mut held = before.clone();
        let patches = diff(&mut held.root, &mut now.root.clone());
        let edits = held
            .put(patches)
            .expect("the patches between two trees fit the first");
        let styles = Styles::default();
        let mut settling = Settling::new(Walk::new(&styles), false);
        settling
            .settle(&mut held, edits)
            .expect("nothing is refused where nothing is sanitized");
        settling.end().0
    }

    pub fn is_empty(&self) -> bool {
        self.own.is_empty() & self.anew.is_empty()
    }

    /// Whether the node filed under `path`, or one below it no other name holds, changed.
    pub fn touches(&self, path: &[ElementIdWire]) -> bool {
        self.own.contains(path) || self.is_anew(path)
    }

    /// Whether `path` or a name above it came, left or was put anew.
    pub fn is_anew(&self, path: &[ElementIdWire]) -> bool {
        let names = !self.anew.is_empty();
        names && (0..=path.len()).any(|end| self.anew.contains(&path[..end]))
    }

    /// The names that stand whose own nodes changed.
    pub fn own(&self) -> impl Iterator<Item = &Vec<ElementIdWire>> {
        self.own.iter().filter(move |path| !self.is_anew(path))
    }

    /// The uppermost names that came, left or were put anew.
    pub fn anew(&self) -> impl Iterator<Item = &Vec<ElementIdWire>> {
        let is_uppermost = move |path: &&Vec<ElementIdWire>| {
            path.split_last()
                .is_none_or(|(_, above)| !self.is_anew(above))
        };
        self.anew.iter().filter(is_uppermost)
    }

    /// Visits each node of `tree`, the one before or the one after, that changed or stands beside
    /// a change under one name.
    pub fn each_in(&self, tree: &Held, visit: &mut dyn FnMut(&Place, &Node)) {
        for path in self.own() {
            tree.each_own(path, visit);
        }
        for path in self.anew() {
            tree.each_below(path, visit);
        }
    }

    /// Adds what a later frame moved.
    pub fn merge(&mut self, later: Self) {
        self.own.extend(later.own);
        self.anew.extend(later.anew);
    }
}
