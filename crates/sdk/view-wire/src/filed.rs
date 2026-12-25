//! The names of a tree by the rule of [`crate::identity`]: each named node, where it stands and
//! the names it holds.

use crate::identity::{self, DuplicateIdentity};
use crate::{ElementIdWire, Node};
use std::collections::HashMap;
use std::collections::hash_map::Entry;

/// Where a node stands: the name it is filed under, or the nearest above it that has one, and
/// its child index at every level from the root down.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Place {
    pub path: Vec<ElementIdWire>,
    pub at: Vec<u32>,
}

/// The names one scope holds.
pub(crate) type Names = HashMap<ElementIdWire, Filed>;

/// A named node: where it stands below the scope that holds it, and the names it holds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Filed {
    pub(crate) at: Vec<u32>,
    pub(crate) names: Names,
}

/// A name filed twice, and where the second node to claim it stands.
#[derive(Debug)]
pub(crate) struct Twice {
    pub(crate) at: Vec<u32>,
    pub(crate) duplicate: DuplicateIdentity,
}

/// A walk that files the names it meets, at the place it stands.
pub(crate) struct Filing<'a> {
    pub(crate) place: &'a mut Place,
    pub(crate) twice: &'a mut Vec<Twice>,
}

impl Filing<'_> {
    pub(crate) fn node(
        &mut self,
        node: &Node,
        row: Option<usize>,
        here: &mut Vec<u32>,
        names: &mut Names,
    ) {
        let Some(name) = identity::segment(node.identity().cloned(), row) else {
            return self.children(node, here, names);
        };
        let mut filed = Filed {
            at: here.clone(),
            names: Names::new(),
        };
        self.place.path.push(name.clone());
        self.children(node, &mut Vec::new(), &mut filed.names);
        self.place.path.pop();
        self.put(names, name, filed);
    }

    fn children(&mut self, node: &Node, here: &mut Vec<u32>, names: &mut Names) {
        for (index, child) in node.children().iter().enumerate() {
            here.push(index as u32);
            self.place.at.push(index as u32);
            self.node(child, identity::row(node, index), here, names);
            self.place.at.pop();
            here.pop();
        }
    }

    pub(crate) fn put(&mut self, names: &mut Names, name: ElementIdWire, filed: Filed) {
        match names.entry(name) {
            Entry::Vacant(unclaimed) => {
                unclaimed.insert(filed);
            }
            Entry::Occupied(claimed) => self.twice.push(Twice {
                at: self.place.at.clone(),
                duplicate: DuplicateIdentity {
                    id: claimed.key().clone(),
                    scope: self.place.path.clone(),
                },
            }),
        }
    }
}

impl Filed {
    pub(crate) fn tree(root: &Node) -> (Self, Vec<Twice>) {
        let mut twice = Vec::new();
        let mut filed = Self::default();
        let mut filing = Filing {
            place: &mut Place::default(),
            twice: &mut twice,
        };
        filing.node(root, None, &mut Vec::new(), &mut filed.names);
        (filed, twice)
    }

    pub(crate) fn scope(&self, path: &[ElementIdWire]) -> Option<&Self> {
        path.iter()
            .try_fold(self, |filed, name| filed.names.get(name))
    }

    pub(crate) fn at(&self, path: &[ElementIdWire]) -> Option<Vec<u32>> {
        let mut at = Vec::new();
        path.iter().try_fold(self, |filed, name| {
            let filed = filed.names.get(name)?;
            at.extend(&filed.at);
            Some(filed)
        })?;
        Some(at)
    }

    /// Leaves a name two nodes claim to neither.
    pub(crate) fn forget(&mut self, twice: &[Twice]) {
        for DuplicateIdentity { id, scope } in twice.iter().map(|twice| &twice.duplicate) {
            let holder = scope
                .iter()
                .try_fold(&mut *self, |filed, name| filed.names.get_mut(name));
            if let Some(holder) = holder {
                holder.names.remove(id);
            }
        }
    }
}
