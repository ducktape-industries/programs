use crate::filed::{Filed, Twice};
use crate::*;
use std::collections::HashSet;

/// A tree deeper than this is cut off: a view cannot make the host's
/// layout recurse without bound.
pub const MAX_DEPTH: usize = 64;

/// The frame's style entries go into `styles`, the table the host holds
/// beside the tree: each is read and bounded once, here, and the frame is
/// left without them. A whole tree's entries replace the table. A node that
/// names a style the table does not hold refuses the frame, and a refused
/// frame leaves the table as it was: it is still the table of the tree the
/// host holds.
///
/// A frame that arrived as bytes has passed [`decode`] first, which refuses
/// one nested deeper than this walk goes. A frame that carries `patches`
/// instead of a tree is bounded by [`Held::apply`], since every bound is on
/// the tree the patches make and only the host holds it; its pictures alone
/// are judged here, by themselves, so a host may take their bytes first.
pub fn sanitize(frame: &mut Frame, styles: &mut Styles) -> Result<SanitizeReport, Refused> {
    let entries = std::mem::take(&mut frame.styles);
    if frame.root.is_some() {
        let mut table = Styles::default();
        table.extend(entries)?;
        let report = sanitize_against(frame, &table)?;
        *styles = table;
        return Ok(report);
    }
    let held = styles.len();
    let taken = styles
        .extend(entries)
        .map_err(Refused::from)
        .and_then(|()| sanitize_against(frame, styles));
    if taken.is_err() {
        styles.truncate(held);
    }
    taken
}

fn sanitize_against(frame: &mut Frame, styles: &Styles) -> Result<SanitizeReport, Refused> {
    let mut walk = Walk::new(styles);
    if let Some(root) = &mut frame.root {
        sanitize_tree_with(root, &mut walk)?;
    }
    let patched = frame.patches.iter_mut().filter_map(Patch::node_mut);
    patched.for_each(|node| {
        node.for_each_mut(&mut |node| {
            if let Node::Image { data, .. } = node {
                ImageData::sanitize(data);
            }
        });
    });
    walk.in_tooltip = true;
    for response in &mut frame.tooltip_responses {
        if let Some(content) = &mut response.content {
            sanitize_whole(content, 1, &mut walk)?;
        }
    }
    Ok(walk.cuts)
}

pub fn sanitize_tree(root: &mut Node, styles: &Styles) -> Result<SanitizeReport, Refused> {
    let mut walk = Walk::new(styles);
    sanitize_tree_with(root, &mut walk)?;
    Ok(walk.cuts)
}

fn sanitize_tree_with(root: &mut Node, walk: &mut Walk) -> Result<(), Refused> {
    sanitize_whole(root, 0, walk).map_err(|refused| {
        let at = std::mem::take(&mut walk.place.at);
        Refused::found_at(root, at, refused)
    })
}

fn sanitize_whole(root: &mut Node, depth: usize, walk: &mut Walk) -> Result<(), Refused> {
    sanitize_node(root, depth, walk, None)?;
    keep_first_claims(root, std::mem::take(&mut walk.claims));
    let (_, twice) = Filed::tree(root);
    walk.refuse_twice(twice)
}

/// Of the nodes that claim the active descendant of one node, the first in the tree.
pub(crate) fn keep_first_claims(root: &mut Node, mut claims: Vec<Place>) -> Vec<Place> {
    claims.sort_by(|a, b| a.at.cmp(&b.at));
    claims.dedup();
    let mut claimed = HashSet::new();
    claims.retain(|claim| {
        let is_first = claimed.insert(focus_above(root, &claim.at));
        let node = (claim.at.iter())
            .try_fold(&mut *root, |node, at| {
                node.children_mut().get_mut(*at as usize)
            })
            .and_then(Node::interactivity_mut);
        if let Some(interactivity) = node {
            interactivity.aria.active_descendant = is_first;
        }
        is_first
    });
    claims
}

fn focus_above(root: &Node, at: &[u32]) -> Option<Vec<u32>> {
    let mut node = root;
    let mut above = None;
    for (depth, index) in at.iter().enumerate() {
        if takes_focus(node) {
            above = Some(at[..depth].to_vec());
        }
        node = node.children().get(*index as usize)?;
    }
    above
}

/// Whether a claim of the active descendant below this node is made to it.
pub(crate) fn takes_focus(node: &Node) -> bool {
    node.interactivity().is_some_and(|interactivity| {
        let is_focusable = interactivity.focusable | interactivity.focus_handle.is_some();
        is_focusable & interactivity.role.is_some()
    })
}

/// Why the host refuses a frame or a patch: a bound or a shape it breaks,
/// or one typed id claimed twice, with the site that claimed it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    Invalid(&'static str),
    Duplicate(identity::DuplicateIdentity),
    /// What a tree's walk refused, at the node it refused: its kind, its
    /// key, and its child indices from the top of the tree (`[]` is the
    /// top itself, as a [`Patch`] path counts).
    At {
        kind: &'static str,
        key: Option<String>,
        at: Vec<u32>,
        refused: Box<Refused>,
    },
}

impl Refused {
    /// `refused`, at the node of `root` it fell on.
    pub(crate) fn found_at(root: &Node, at: Vec<u32>, refused: Refused) -> Self {
        let node = (at.iter()).try_fold(root, |node, &child| node.children().get(child as usize));
        Self::At {
            kind: node.map_or("?", <&str>::from),
            key: node.and_then(Node::key).map(str::to_owned),
            at,
            refused: Box::new(refused),
        }
    }

    /// The refusal itself, wherever it fell.
    pub fn reason(&self) -> &Refused {
        match self {
            Self::At { refused, .. } => refused.reason(),
            reason => reason,
        }
    }
}

impl From<&'static str> for Refused {
    fn from(reason: &'static str) -> Self {
        Self::Invalid(reason)
    }
}

impl From<identity::DuplicateIdentity> for Refused {
    fn from(duplicate: identity::DuplicateIdentity) -> Self {
        Self::Duplicate(duplicate)
    }
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(reason) => f.write_str(reason),
            Self::Duplicate(duplicate) => duplicate.fmt(f),
            Self::At {
                kind,
                key: Some(key),
                at,
                refused,
            } => write!(f, "{kind} `{key}` at {at:?}: {refused}"),
            Self::At {
                kind, at, refused, ..
            } => write!(f, "{kind} at {at:?}: {refused}"),
        }
    }
}

impl std::error::Error for Refused {}

pub(crate) struct Walk<'a> {
    styles: &'a Styles,
    pub(crate) in_sheet: bool,
    pub(crate) sheet: Option<Place>,
    pub(crate) in_tooltip: bool,
    pub(crate) claims: Vec<Place>,
    pub(crate) place: Place,
    pub(crate) cuts: SanitizeReport,
}

impl<'a> Walk<'a> {
    pub(crate) fn new(styles: &'a Styles) -> Self {
        Self {
            styles,
            in_sheet: false,
            sheet: None,
            in_tooltip: false,
            claims: Vec::new(),
            place: Place::default(),
            cuts: SanitizeReport::default(),
        }
    }

    pub(crate) fn refuse_twice(&mut self, twice: Vec<Twice>) -> Result<(), Refused> {
        let Some(first) = twice.into_iter().min_by(|a, b| a.at.cmp(&b.at)) else {
            return Ok(());
        };
        self.place.at = first.at;
        Err(first.duplicate.into())
    }

    pub(crate) fn style(&self, id: StyleId) -> Result<(), &'static str> {
        match (id.0 as usize) < self.styles.len() {
            true => Ok(()),
            false => Err("a node names a style its table does not hold"),
        }
    }

    pub(crate) fn sets_display(&self, id: StyleId) -> bool {
        let style = self.styles.get(id);
        style.is_some_and(|style| style.display.is_some())
    }

    pub(crate) fn cut(&mut self, kind: fn(&mut SanitizeReport) -> &mut usize, count: usize) {
        if count == 0 {
            return;
        }
        *kind(&mut self.cuts) += count;
        if self.cuts.first.is_none() {
            self.cuts.first = Some(self.place.at.clone());
        }
    }
}

mod node;
pub(crate) use node::{sanitize_node, sanitize_own};

mod numbers;
pub(crate) use numbers::{bounded, finite};

mod interactivity;
use interactivity::sanitize_interactivity;
