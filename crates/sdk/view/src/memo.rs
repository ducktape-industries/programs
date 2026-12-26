//! Subtrees lowered once and kept while what they read stays the same: [`memo`] for any element, and
//! every child entity that did not notify. How long one stands is [`scopes`](crate::scopes)'s; here
//! is the element, and how the nodes a frame kept go from the last tree into its own.
use std::any::Any;
use std::collections::HashMap;
use std::rc::Rc;

use crate::element::{Element, IntoElement, Lowering};
use crate::kept_rows::SentRows;
use crate::scopes::{Hit, Recipe};
use crate::{App, Window, wire};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum MemoId {
    Named(wire::ElementIdWire),
    Entity(u64),
}

/// A subtree lowered once and kept: built and lowered again only when its deps differ from the ones
/// it was last lowered with, when an entity it read notifies or an answer it measured moves, or when
/// something every subtree may read changed (the theme, the text size, the device, a resync). Where
/// an entity it read is all that moved, it is built again as it stands and nothing around it is.
/// Made by [`memo`] and [`Context::memo`](crate::Context::memo).
pub struct Memo {
    pub(crate) id: MemoId,
    pub(crate) recipe: Recipe,
    /// The entity it draws, alive till it is lowered.
    pub(crate) drawn: Option<Rc<dyn Any>>,
}

impl Memo {
    /// Its deps hold what `build` takes of `entity`, so `entity` notifying for something else leaves
    /// it: a row that shows one file of the many an entity holds. What else `build` reads counts.
    pub fn by_deps_of<T>(mut self, entity: &crate::Entity<T>) -> Self {
        self.recipe.by_deps.push(entity.id);
        self
    }
}

// `build`'s element, kept under `id`, unique under the nearest element around it with an id, while
// `deps` compare equal: `memo(format!("row-{seq}"), (row.clone(), hovered), move |_, _| row_card(..))`.
// The element must lower to a node whose id is `id`, and `deps` must hold
// everything `build` reads but the entities it reads; in a debug build every
// one a frame keeps is built and lowered again, and fails, naming the memo,
// when the two differ. `build` runs each time it is lowered.
pub fn memo<D: PartialEq + 'static, E: IntoElement>(
    id: impl Into<gpui::ElementId>,
    deps: D,
    build: impl Fn(&mut Window, &mut App) -> E + 'static,
) -> Memo {
    Memo {
        id: MemoId::Named(crate::element::wire_id(id.into())),
        recipe: Recipe {
            deps: Box::new(deps),
            same: same::<D>,
            outlasts: never,
            by_deps: Vec::new(),
            draws: None,
            build: Box::new(move |window, app| build(window, app).into_any_element()),
        },
        drawn: None,
    }
}

pub(crate) fn same<D: PartialEq + 'static>(kept: &dyn Any, deps: &dyn Any) -> bool {
    kept.downcast_ref::<D>()
        .zip(deps.downcast_ref::<D>())
        .is_some_and(|(kept, deps)| kept == deps)
}

pub(crate) fn never(_: &dyn Any, _: &dyn Any) -> bool {
    false
}

impl std::fmt::Display for MemoId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Named(id) => match id.name() {
                Some(name) => f.write_str(name),
                None => write!(f, "{id:?}"),
            },
            Self::Entity(entity) => write!(f, "entity {entity}"),
        }
    }
}

impl Element for Memo {
    fn defers(&self) -> bool {
        true
    }

    fn lower(self: Box<Self>, lowering: &mut Lowering<'_>) -> wire::Node {
        lowering.memo(*self)
    }
}

impl IntoElement for Memo {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl gpui::prelude::FluentBuilder for Memo {}

// What crosses to the host once is not kept: a picture's bytes, and what a list was told to do.
fn without_sent(node: &mut wire::Node) {
    match node {
        wire::Node::Svg {
            source: wire::SvgSource::Data { bytes, .. },
            ..
        } => *bytes = None,
        wire::Node::Image { data, .. } => *data = None,
        wire::Node::List { commands, .. } => commands.clear(),
        wire::Node::UniformList { scroll_request, .. } => *scroll_request = None,
        _ => {}
    }
}

pub(crate) fn sent_whole(node: &mut wire::Node) {
    node.for_each_mut(&mut without_sent);
}

pub(crate) fn sent(kept: &mut wire::Node, sent: &mut [wire::Patch]) {
    for patch in sent {
        match patch {
            wire::Patch::Replace { node, .. } | wire::Patch::Insert { node, .. } => {
                sent_whole(node)
            }
            wire::Patch::Props { path, .. } => {
                without_sent(at_mut(kept, path).expect("a node just sent"))
            }
            wire::Patch::Remove { .. } | wire::Patch::Move { .. } => {}
        }
    }
}

pub(crate) fn shell(node: &mut wire::Node) -> wire::Node {
    let mut shell = match node.child_list_mut() {
        Some(list) => {
            let children = std::mem::take(list);
            let shell = node.clone();
            *node.child_list_mut().expect("a list") = children;
            shell
        }
        None => {
            let parts = node.children_mut();
            let children: Vec<wire::Node> = parts
                .iter_mut()
                .map(|slot| std::mem::replace(slot, wire::Node::empty()))
                .collect();
            let shell = node.clone();
            for (slot, child) in node.children_mut().iter_mut().zip(children) {
                *slot = child;
            }
            shell
        }
    };
    sent_whole(&mut shell);
    shell
}

#[derive(Default)]
struct Ahead<'a> {
    here: Option<usize>,
    under: HashMap<&'a wire::ElementIdWire, Ahead<'a>>,
}

impl<'a> Ahead<'a> {
    fn of(targets: &HashMap<&'a [wire::ElementIdWire], usize>) -> Self {
        let mut ahead = Self::default();
        for (path, &target) in targets {
            let mut at = &mut ahead;
            for id in *path {
                at = at.under.entry(id).or_default();
            }
            at.here = Some(target);
        }
        ahead
    }
}

#[derive(Default)]
pub(crate) struct Found {
    pub at: HashMap<Vec<u32>, usize>,
    pub looked: u64,
}

pub(crate) fn find(
    root: &wire::Node,
    row: Option<usize>,
    targets: &HashMap<&[wire::ElementIdWire], usize>,
) -> HashMap<Vec<u32>, usize> {
    found(root, row, targets, false).at
}

pub(crate) fn find_all(
    root: &wire::Node,
    targets: &HashMap<&[wire::ElementIdWire], usize>,
) -> Found {
    found(root, None, targets, true)
}

fn found(
    root: &wire::Node,
    row: Option<usize>,
    targets: &HashMap<&[wire::ElementIdWire], usize>,
    inside: bool,
) -> Found {
    fn walk(
        node: &wire::Node,
        row: Option<usize>,
        ahead: &Ahead<'_>,
        at: &mut Vec<u32>,
        inside: bool,
        found: &mut Found,
    ) {
        found.looked += 1;
        let mut ahead = ahead;
        if let Some(id) = wire::identity::segment(node.identity().cloned(), row) {
            let Some(entered) = ahead.under.get(&id) else {
                return;
            };
            if let Some(target) = entered.here {
                found.at.insert(at.clone(), target);
                if !inside {
                    return;
                }
            }
            ahead = entered;
        }
        if ahead.under.is_empty() {
            return;
        }
        for (index, child) in node.children().iter().enumerate() {
            at.push(index as u32);
            let row = wire::identity::row(node, index);
            walk(child, row, ahead, at, inside, found);
            at.pop();
        }
    }
    let mut found = Found::default();
    let ahead = Ahead::of(targets);
    walk(root, row, &ahead, &mut Vec::new(), inside, &mut found);
    found
}

// A quiet field draws nothing for what is typed in it: the host holds those words already, so a
// kept field that shows an older revision of the same document is no part drawn too late.
pub(crate) fn take_what_was_typed(kept: &mut wire::Node, now: &wire::Node) {
    if let (
        wire::Node::Field {
            value,
            cursor,
            generation,
            revision,
            tokens,
            marks,
            conceal,
            ..
        },
        wire::Node::Field {
            value: typed,
            cursor: typed_cursor,
            generation: typed_in,
            revision: typed_at,
            tokens: typed_tokens,
            marks: typed_marks,
            conceal: typed_conceal,
            ..
        },
    ) = (&mut *kept, now)
        && generation == typed_in
        && *revision < *typed_at
    {
        value.clone_from(typed);
        *cursor = *typed_cursor;
        *revision = *typed_at;
        tokens.clone_from(typed_tokens);
        marks.clone_from(typed_marks);
        conceal.clone_from(typed_conceal);
    }
    for (kept, now) in kept.children_mut().iter_mut().zip(now.children()) {
        take_what_was_typed(kept, now);
    }
}

pub(crate) fn is_drawn_as(kept: &wire::Node, now: &wire::Node, name: &str, why: &str) {
    let (mut was, mut now) = (kept.clone(), now.clone());
    take_what_was_typed(&mut was, &now);
    let patches = wire::diff(&mut was, &mut now);
    draws_the_same(kept, &patches, name, why);
}

pub(crate) fn draws_the_same(kept: &wire::Node, patches: &[wire::Patch], name: &str, why: &str) {
    let Some(first) = patches.first() else {
        return;
    };
    let first = match first {
        wire::Patch::Props { path, node } => {
            let mut was = at(kept, path).clone();
            let told = [format!("{:?}", shell(&mut was)), format!("{node:?}")];
            let [was, now] = told.each_ref().map(|told| told.split(", "));
            let apart = was.zip(now).filter(|(was, now)| was != now);
            format!(
                "{:?} at {path:?}: {:?}",
                node.key(),
                apart.collect::<Vec<_>>()
            )
        }
        _ => format!("{first:?}"),
    };
    let count = patches.len();
    panic!(
        "{name} was kept, but lowering it again draws something else ({count} patches, \
         the first {first}): {why}"
    );
}

fn rows_of<'a>(
    node: &'a mut wire::Node,
    of: &[wire::ElementIdWire],
) -> Option<&'a mut Vec<wire::Node>> {
    if is_list(node, of) {
        return node.child_list_mut();
    }
    (node.children_mut().iter_mut()).find_map(|child| rows_of(child, of))
}

fn is_list(node: &wire::Node, of: &[wire::ElementIdWire]) -> bool {
    matches!(node, wire::Node::List { path, .. } if path == of)
}

fn drawn_rows_of<'a>(
    new: &'a mut wire::Node,
    patches: &'a mut [wire::Patch],
    of: &[wire::ElementIdWire],
) -> Option<&'a mut Vec<wire::Node>> {
    let carried = patches.iter_mut().find_map(|patch| match patch {
        wire::Patch::Replace { node, .. } | wire::Patch::Insert { node, .. } => rows_of(node, of),
        _ => None,
    });
    match carried {
        Some(rows) => Some(rows),
        None => rows_of(new, of),
    }
}

pub(crate) fn at<'a>(root: &'a wire::Node, at: &[u32]) -> &'a wire::Node {
    (at.iter()).fold(root, |node, index| &node.children()[*index as usize])
}

pub(crate) fn at_mut<'a>(mut node: &'a mut wire::Node, at: &[u32]) -> Option<&'a mut wire::Node> {
    for index in at {
        node = node.children_mut().get_mut(*index as usize)?;
    }
    Some(node)
}

fn placed<'a>(
    new: &'a mut wire::Node,
    patches: &'a mut [wire::Patch],
    at: &[u32],
) -> Option<&'a mut wire::Node> {
    for patch in patches.iter_mut() {
        let (base, node) = match patch {
            wire::Patch::Replace { path, node } => (path.clone(), node),
            wire::Patch::Insert { path, index, node } => {
                let mut base = path.clone();
                base.push(*index);
                (base, node)
            }
            _ => continue,
        };
        if let Some(rest) = at.strip_prefix(base.as_slice()) {
            return at_mut(node, rest);
        }
    }
    at_mut(new, at)
}

/// The patches that turn `last`, a tree or the part of one a scope alone drew, into `new`, where
/// `hits` stand as their shells and `lists` carry the rows that moved alone. `new` is left whole but
/// for what the patches took. A hit's path is told from the node's own on, and `row` is the row that
/// node is. None where something kept stands nowhere in `last`.
pub(crate) fn keeping(
    last: &mut wire::Node,
    new: &mut wire::Node,
    row: Option<usize>,
    hits: &[Hit],
    lists: &[SentRows],
    checks: bool,
) -> Option<Vec<wire::Patch>> {
    if hits.is_empty() & lists.is_empty() {
        return Some(wire::diff_taking(last, new));
    }
    let targets: HashMap<&[wire::ElementIdWire], usize> = hits
        .iter()
        .enumerate()
        .map(|(index, hit)| (hit.path.as_slice(), index))
        .collect();
    let standing = find(new, row, &targets);
    let mut kept = vec![false; hits.len()];
    let mut met = vec![false; lists.len()];
    let mut keep = |at: &[u32], old: &wire::Node, shell: &wire::Node| {
        if let Some(list) = lists.iter().position(|list| is_list(shell, &list.path)) {
            met[list] = is_list(old, &lists[list].path);
            return match met[list] {
                true => wire::Kept::Rows(lists[list].rows.clone()),
                false => wire::Kept::Carry,
            };
        }
        let Some(&hit) = standing.get(at) else {
            return wire::Kept::Diff;
        };
        let same = old.identity() == shell.identity()
            && std::mem::discriminant(old) == std::mem::discriminant(shell);
        if !same {
            return wire::Kept::Carry;
        }
        kept[hit] = true;
        wire::Kept::Keep
    };
    let mut patches = wire::diff_keeping(last, new, &mut keep);
    for (list, _) in lists.iter().zip(met).filter(|(_, met)| !met) {
        let held = rows_of(last, &list.path).map(std::mem::take);
        let carried = drawn_rows_of(new, &mut patches, &list.path);
        let (Some(mut held), Some(rows)) = (held, carried) else {
            assert!(
                !checks,
                "rows of {:?} stand, but the last tree has no such list",
                list.path
            );
            return None;
        };
        let carried = std::mem::take(rows);
        list.rows.settle(&mut held, carried, |_, _, _| {});
        *rows = held;
    }
    for list in lists.iter().filter(|list| !list.looked_again.is_empty()) {
        let rows = drawn_rows_of(new, &mut patches, &list.path).expect("a list just drawn");
        for (at, now) in &list.looked_again {
            let name = format!("row {at} of the rows held in {:?}", list.path);
            let why = "`rows_read` leaves out something it reads, or did not name it as moved";
            is_drawn_as(&rows[*at], now, &name, why);
        }
    }
    let rest: HashMap<&[wire::ElementIdWire], usize> =
        targets.into_iter().filter(|(_, hit)| !kept[*hit]).collect();
    if rest.is_empty() {
        return Some(patches);
    }
    let behind = find(last, row, &rest);
    let mut from: HashMap<usize, Vec<u32>> =
        behind.into_iter().map(|(at, hit)| (hit, at)).collect();
    for (at, hit) in standing {
        if kept[hit] {
            continue;
        }
        let node = from
            .remove(&hit)
            .and_then(|from| at_mut(last, &from))
            .map(|node| std::mem::replace(node, wire::Node::empty()));
        let Some(node) = node else {
            assert!(
                !checks,
                "memo {} at {:?} was kept, but the last tree has no node at its place",
                hits[hit].id, hits[hit].path
            );
            return None;
        };
        let Some(shell) = placed(new, &mut patches, &at) else {
            assert!(!checks, "memo {} stands nowhere in its frame", hits[hit].id);
            return None;
        };
        *shell = node;
    }
    Some(patches)
}
