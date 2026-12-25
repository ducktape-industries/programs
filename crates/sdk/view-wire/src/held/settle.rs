//! The parts of a tree that patches touched, sanitized where they stand and filed again.

use super::edits::{Edit, Edits, NOWHERE};
use super::{Held, Moved, claims_active};
use crate::filed::{Filed, Filing, Names, Twice};
use crate::frame_sanitize::{Walk, keep_first_claims, sanitize_node, sanitize_own, takes_focus};
use crate::{ElementIdWire, Node, Refused, SanitizeReport, identity};

/// The walk down to what a frame's patches touched, and what it found moved.
pub(super) struct Settling<'a> {
    walk: Walk<'a>,
    sanitizes: bool,
    moved: Moved,
    twice: Vec<Twice>,
    frees_claims: bool,
}

/// What patches did to the own nodes of one name.
#[derive(Clone, Copy, Default)]
struct Touch {
    is_own: bool,
    renames: bool,
}

/// The names of one scope while its nodes are walked.
enum Scope<'a> {
    Standing(&'a mut Names),
    Refiled { stood: Names, names: &'a mut Names },
}

/// Where a node stood and stands, below the scope that holds it.
#[derive(Default)]
struct Steps {
    stood: Vec<u32>,
    stands: Vec<u32>,
}

impl<'a> Settling<'a> {
    pub(super) fn new(walk: Walk<'a>, sanitizes: bool) -> Self {
        Self {
            walk,
            sanitizes,
            moved: Moved::default(),
            twice: Vec::new(),
            frees_claims: false,
        }
    }

    pub(super) fn end(self) -> (Moved, SanitizeReport) {
        (self.moved, self.walk.cuts)
    }

    pub(super) fn stands_at(&self) -> Vec<u32> {
        self.walk.place.at.clone()
    }

    pub(super) fn settle(&mut self, held: &mut Held, mut top: Edits) -> Result<(), Refused> {
        let Some(edit) = top.below.remove(&0) else {
            return Ok(());
        };
        let (root, filed) = (&mut held.root, &mut held.filed);
        let name = root.identity().cloned();
        match (edit, name) {
            (Edit::Within(edits), None) => self.scope(root, edits, 0, filed)?,
            (Edit::Within(edits), Some(name)) => {
                if let Some(filed) = filed.names.get_mut(&name) {
                    self.walk.place.path.push(name);
                    self.scope(root, edits, 0, filed)?;
                    self.walk.place.path.pop();
                }
            }
            (Edit::Anew, _) => {
                self.moved.own.insert(Vec::new());
                let left = std::mem::take(&mut filed.names);
                self.moved
                    .anew
                    .extend(left.into_keys().map(|name| vec![name]));
                self.come(root, 0, None, &[], &mut filed.names)?;
            }
        }
        let twice = std::mem::take(&mut self.twice);
        match self.sanitizes {
            true => {
                self.walk.refuse_twice(twice)?;
                self.settle_sheet(held)?;
                self.settle_claims(held);
            }
            false => filed.forget(&twice),
        }
        Ok(())
    }

    fn settle_sheet(&mut self, held: &mut Held) -> Result<(), Refused> {
        let Some(sheet) = self.walk.sheet.take() else {
            return Ok(());
        };
        let stood = held.sheet.replace(sheet.path);
        let is_sheet = |path: &Vec<ElementIdWire>| {
            (held.find(path)).is_some_and(|node| matches!(node, Node::Sheet { .. }))
        };
        let other = (stood.filter(is_sheet))
            .and_then(|path| held.at(&path))
            .filter(|at| *at != sheet.at);
        let Some(other) = other else {
            return Ok(());
        };
        self.walk.place.at = other.max(sheet.at);
        Err("a second sheet in one frame".into())
    }

    fn settle_claims(&mut self, held: &mut Held) {
        let is_open = self.frees_claims | !self.walk.claims.is_empty();
        if !is_open {
            return;
        }
        let mut claims = std::mem::take(&mut self.walk.claims);
        for path in std::mem::take(&mut held.claims) {
            held.each_own(&path, &mut |place, node| {
                if claims_active(node) {
                    claims.push(place.clone());
                }
            });
        }
        let kept = keep_first_claims(&mut held.root, claims.clone());
        let lost = claims.into_iter().filter(|claim| !kept.contains(claim));
        self.moved.own.extend(lost.map(|claim| claim.path));
        held.claims = kept.into_iter().map(|claim| claim.path).collect();
    }

    fn scope(
        &mut self,
        node: &mut Node,
        mut edits: Edits,
        depth: usize,
        filed: &mut Filed,
    ) -> Result<(), Refused> {
        let is_outside_sheet = !self.walk.in_sheet;
        self.walk.in_sheet |= matches!(node, Node::Sheet { .. });
        let touch = self.own(node, &mut edits, depth)?;
        if touch.is_own | touch.renames {
            self.moved.own.insert(self.walk.place.path.clone());
        }
        let mut scope = match touch.renames {
            false => Scope::Standing(&mut filed.names),
            true => Scope::Refiled {
                stood: std::mem::take(&mut filed.names),
                names: &mut filed.names,
            },
        };
        self.children(node, edits, depth, &mut Steps::default(), &mut scope)?;
        if let Scope::Refiled { stood, .. } = scope {
            for name in stood.into_keys() {
                self.moves(name);
            }
        }
        if is_outside_sheet {
            self.walk.in_sheet = false;
        }
        Ok(())
    }

    fn own(&mut self, node: &mut Node, edits: &mut Edits, depth: usize) -> Result<Touch, Refused> {
        let mut touch = Touch {
            is_own: edits.own,
            renames: edits.renames_rows | edits.stood.is_some(),
        };
        let is_touched = touch.is_own | touch.renames;
        if is_touched & self.sanitizes {
            let children = node.children().len();
            sanitize_own(node, depth, &mut self.walk)?;
            self.frees_claims |= edits.took_focus & !takes_focus(node);
            let left = node.children().len();
            if left != children {
                edits.stood = Some(vec![NOWHERE; left]);
                touch.renames = true;
            }
        }
        for (index, stood) in edits.touched() {
            let row = identity::row(node, index);
            let child = &mut node.children_mut()[index];
            let is_named = identity::segment(child.identity().cloned(), row).is_some();
            match edits.below.get_mut(&stood) {
                Some(Edit::Anew) => touch.renames = true,
                Some(Edit::Within(below)) if !is_named => {
                    self.walk.place.at.push(index as u32);
                    let inner = self.own(child, below, depth + 1)?;
                    self.walk.place.at.pop();
                    touch.is_own |= inner.is_own;
                    touch.renames |= inner.renames;
                }
                _ => {}
            }
        }
        Ok(touch)
    }

    fn children(
        &mut self,
        node: &mut Node,
        mut edits: Edits,
        depth: usize,
        steps: &mut Steps,
        scope: &mut Scope<'_>,
    ) -> Result<(), Refused> {
        let children = match scope {
            Scope::Standing(_) => edits.touched(),
            Scope::Refiled { .. } => edits.placed(node.children().len()),
        };
        for (index, stood) in children {
            let row = identity::row(node, index);
            let edit = match stood {
                NOWHERE => Edit::Anew,
                stood => {
                    (edits.below.remove(&stood)).unwrap_or_else(|| Edit::Within(Edits::default()))
                }
            };
            steps.stood.push(stood);
            steps.stands.push(index as u32);
            self.walk.place.at.push(index as u32);
            let child = &mut node.children_mut()[index];
            self.child(child, row, edit, depth + 1, steps, scope)?;
            self.walk.place.at.pop();
            steps.stands.pop();
            steps.stood.pop();
        }
        Ok(())
    }

    fn child(
        &mut self,
        node: &mut Node,
        row: Option<usize>,
        edit: Edit,
        depth: usize,
        steps: &mut Steps,
        scope: &mut Scope<'_>,
    ) -> Result<(), Refused> {
        let name = identity::segment(node.identity().cloned(), row);
        let edits = match (edit, &name) {
            (Edit::Within(edits), None) => {
                return self.children(node, edits, depth, steps, scope);
            }
            (Edit::Within(edits), Some(_)) => Some(edits),
            (Edit::Anew, _) => None,
        };
        let names = match scope {
            Scope::Standing(names) => {
                let standing = name.zip(edits);
                if let Some((name, edits)) = standing {
                    return self.standing(node, name, edits, depth, names);
                }
                return Ok(());
            }
            Scope::Refiled { stood, names } => {
                let stands = |name: &ElementIdWire| {
                    let filed = stood.get(name);
                    filed.is_some_and(|filed| filed.at == steps.stood)
                };
                let standing = name.zip(edits).filter(|(name, _)| stands(name));
                if let Some((name, edits)) = standing {
                    let mut filed = stood.remove(&name).unwrap_or_default();
                    filed.at.clone_from(&steps.stands);
                    if !edits.is_empty() {
                        self.walk.place.path.push(name.clone());
                        self.scope(node, edits, depth, &mut filed)?;
                        self.walk.place.path.pop();
                    }
                    let mut filing = Filing {
                        place: &mut self.walk.place,
                        twice: &mut self.twice,
                    };
                    filing.put(names, name, filed);
                    return Ok(());
                }
                names
            }
        };
        self.come(node, depth, row, &steps.stands, names)
    }

    fn standing(
        &mut self,
        node: &mut Node,
        name: ElementIdWire,
        edits: Edits,
        depth: usize,
        names: &mut Names,
    ) -> Result<(), Refused> {
        let Some(filed) = names.get_mut(&name) else {
            self.moves(name);
            return Ok(());
        };
        self.walk.place.path.push(name);
        self.scope(node, edits, depth, filed)?;
        self.walk.place.path.pop();
        Ok(())
    }

    /// A node put in where it stands, or one that stands under another name.
    fn come(
        &mut self,
        node: &mut Node,
        depth: usize,
        row: Option<usize>,
        stands: &[u32],
        names: &mut Names,
    ) -> Result<(), Refused> {
        if self.sanitizes {
            sanitize_node(node, depth, &mut self.walk, row)?;
        }
        let mut came = Names::new();
        let mut filing = Filing {
            place: &mut self.walk.place,
            twice: &mut self.twice,
        };
        filing.node(node, row, &mut stands.to_vec(), &mut came);
        let at = filing.place.at.clone();
        let scope = at.len() - stands.len();
        for (name, filed) in came {
            filing.place.at.truncate(scope);
            filing.place.at.extend(&filed.at);
            filing.put(names, name.clone(), filed);
            let mut path = filing.place.path.clone();
            path.push(name);
            self.moved.anew.insert(path);
        }
        filing.place.at = at;
        Ok(())
    }

    fn moves(&mut self, name: ElementIdWire) {
        let mut path = self.walk.place.path.clone();
        path.push(name);
        self.moved.anew.insert(path);
    }
}
