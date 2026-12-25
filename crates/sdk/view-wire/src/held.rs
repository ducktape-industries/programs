//! The tree a host holds of a view, each named node filed under its path, and the patches of a
//! frame taken in place: what a frame costs is what it moved, never what the tree holds.

use crate::filed::{Filed, Place};
use crate::frame_sanitize::Walk;
use crate::{ElementIdWire, Node, Patch, Refused, SanitizeReport, Styles, identity};
use std::collections::HashSet;

mod edits;
mod moved;
mod settle;

use edits::Edits;
pub use moved::Moved;
use settle::Settling;

/// A tree and its names. Its claims of an active descendant and its sheet are where they were
/// last seen, since a frame may take them out.
#[derive(Clone, Debug)]
pub struct Held {
    root: Node,
    filed: Filed,
    claims: HashSet<Vec<ElementIdWire>>,
    sheet: Option<Vec<ElementIdWire>>,
}

impl PartialEq for Held {
    fn eq(&self, other: &Self) -> bool {
        let is_filed_alike = self.filed == other.filed;
        is_filed_alike & (self.root == other.root)
    }
}

impl Held {
    /// `root`, filed. A name two nodes claim names neither.
    pub fn new(root: Node) -> Self {
        let (mut filed, twice) = Filed::tree(&root);
        filed.forget(&twice);
        let mut held = Self {
            root,
            filed,
            claims: HashSet::new(),
            sheet: None,
        };
        let (mut claims, mut sheet) = (HashSet::new(), None);
        held.each(&mut |place, node| {
            if claims_active(node) {
                claims.insert(place.path.clone());
            }
            if matches!(node, Node::Sheet { .. }) {
                sheet = Some(place.path.clone());
            }
        });
        (held.claims, held.sheet) = (claims, sheet);
        held
    }

    pub fn root(&self) -> &Node {
        &self.root
    }

    pub fn into_root(self) -> Node {
        self.root
    }

    /// The node filed under `path`: the root for an empty one.
    pub fn find(&self, path: &[ElementIdWire]) -> Option<&Node> {
        let at = self.at(path)?;
        self.node_at(&at)
    }

    /// The child index at every level from the root to the node filed under `path`. Two of them
    /// compare as their nodes stand in the document.
    pub fn at(&self, path: &[ElementIdWire]) -> Option<Vec<u32>> {
        self.filed.at(path)
    }

    pub fn node_at(&self, at: &[u32]) -> Option<&Node> {
        at.iter()
            .try_fold(&self.root, |node, at| node.children().get(*at as usize))
    }

    /// The index the node filed under `path` has as a row of the list it is a row of.
    pub fn row(&self, path: &[ElementIdWire]) -> Option<usize> {
        let (_, above) = path.split_last()?;
        let [child] = self.filed.scope(path)?.at[..] else {
            return None;
        };
        identity::row(self.find(above)?, child as usize)
    }

    /// Visits every node, in the order of the document.
    pub fn each(&self, visit: &mut dyn FnMut(&Place, &Node)) {
        let mut place = Place::default();
        walk(&self.root, None, &mut place, true, visit);
    }

    /// Visits the node filed under `path` and every node below it.
    pub fn each_below(&self, path: &[ElementIdWire], visit: &mut dyn FnMut(&Place, &Node)) {
        self.walk_from(path, true, visit);
    }

    /// Visits the node filed under `path` and the nodes below it that no other name holds.
    pub fn each_own(&self, path: &[ElementIdWire], visit: &mut dyn FnMut(&Place, &Node)) {
        self.walk_from(path, false, visit);
    }

    fn walk_from(
        &self,
        path: &[ElementIdWire],
        is_whole: bool,
        visit: &mut dyn FnMut(&Place, &Node),
    ) {
        let Some(at) = self.at(path) else {
            return;
        };
        let Some(node) = self.node_at(&at) else {
            return;
        };
        let is_other_name = path.is_empty() & node.identity().is_some();
        if is_other_name & !is_whole {
            return;
        }
        let mut place = Place {
            path: path.to_vec(),
            at,
        };
        if is_other_name {
            return walk(node, None, &mut place, is_whole, visit);
        }
        visit(&place, node);
        walk_children(node, &mut place, is_whole, visit);
    }

    /// Takes the patches of a frame, or refuses them and the tree they were put into with them.
    /// The tree is what [`crate::sanitize_tree`] leaves of the patched one.
    pub fn apply(
        mut self,
        patches: Vec<Patch>,
        styles: &Styles,
    ) -> Result<(Self, Moved, SanitizeReport), Refused> {
        let edits = self.put(patches)?;
        let mut settling = Settling::new(Walk::new(styles), true);
        let settled = settling.settle(&mut self, edits);
        if let Err(refused) = settled {
            let at = settling.stands_at();
            return Err(Refused::found_at(&self.root, at, refused));
        }
        let (moved, cuts) = settling.end();
        Ok((self, moved, cuts))
    }

    fn put(&mut self, patches: Vec<Patch>) -> Result<Edits, &'static str> {
        let mut edits = Edits::default();
        for patch in patches {
            edits::put(&mut self.root, &mut edits, patch)?;
        }
        Ok(edits)
    }
}

fn claims_active(node: &Node) -> bool {
    (node.interactivity()).is_some_and(|interactivity| interactivity.aria.active_descendant)
}

fn walk(
    node: &Node,
    row: Option<usize>,
    place: &mut Place,
    is_whole: bool,
    visit: &mut dyn FnMut(&Place, &Node),
) {
    let name = identity::segment(node.identity().cloned(), row);
    let is_named = name.is_some();
    if is_named & !is_whole {
        return;
    }
    place.path.extend(name);
    visit(place, node);
    walk_children(node, place, is_whole, visit);
    if is_named {
        place.path.pop();
    }
}

fn walk_children(
    node: &Node,
    place: &mut Place,
    is_whole: bool,
    visit: &mut dyn FnMut(&Place, &Node),
) {
    for (index, child) in node.children().iter().enumerate() {
        place.at.push(index as u32);
        walk(child, identity::row(node, index), place, is_whole, visit);
        place.at.pop();
    }
}
