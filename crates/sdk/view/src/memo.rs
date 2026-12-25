//! Subtrees lowered once and kept while what they read stays the same: [`memo`] for any element, and
//! every child entity that did not notify.
use std::any::Any;
use std::collections::HashMap;

use crate::element::{AnyElement, Element, IntoElement, Lowering};
use crate::kept_rows::SentRows;
use crate::measured::Read;
use crate::{App, Window, slots, wire};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum MemoId {
    Named(wire::ElementIdWire),
    Entity(u64),
}

pub(crate) type Build = Box<dyn FnOnce(&mut Window, &mut App) -> AnyElement>;

// A subtree lowered once and kept: built and lowered again only when its
// deps differ from the ones it was last lowered with, when an answer it
// measured moved, or when something every subtree may read changed (the
// theme, the text size, the device, a resync). Made by [`memo`] and [`Context::memo`](crate::Context::memo).
pub struct Memo {
    pub(crate) id: MemoId,
    pub(crate) deps: Box<dyn Any>,
    pub(crate) same: fn(&dyn Any, &dyn Any) -> bool,
    pub(crate) by_deps: Vec<u64>,
    pub(crate) build: Build,
}

impl Memo {
    /// Its deps hold what `build` takes of `entity`, so `entity` notifying for something else leaves
    /// it: a row that shows one file of the many an entity holds. What else `build` reads counts.
    pub fn by_deps_of<T>(mut self, entity: &crate::Entity<T>) -> Self {
        self.by_deps.push(entity.id);
        self
    }
}

/// Why a frame lowered a subtree anew.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Why {
    New,
    Deps,
    Moved(&'static str),
    Rows,
    Routes,
}

impl std::fmt::Display for Why {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::New => f.write_str("new"),
            Self::Deps => f.write_str("its deps moved"),
            Self::Moved(entity) => write!(f, "{entity} moved"),
            Self::Rows => f.write_str("its list's rows moved"),
            Self::Routes => f.write_str("its routes are gone"),
        }
    }
}

// `build`'s element, kept under `id` among its siblings while `deps`
// compare equal: `memo(format!("row-{seq}"), (row.clone(), hovered), move |_, _| row_card(..))`.
// The element must lower to a node whose id is `id`, and `deps` must hold
// everything `build` reads; in a debug build every reuse lowers `build`
// again and fails, naming the memo, when the two differ.
pub fn memo<D: PartialEq + 'static, E: IntoElement>(
    id: impl Into<gpui::ElementId>,
    deps: D,
    build: impl FnOnce(&mut Window, &mut App) -> E + 'static,
) -> Memo {
    Memo {
        id: MemoId::Named(crate::element::wire_id(id.into())),
        deps: Box::new(deps),
        same: same::<D>,
        by_deps: Vec::new(),
        build: Box::new(move |window, app| build(window, app).into_any_element()),
    }
}

pub(crate) fn same<D: PartialEq + 'static>(kept: &dyn Any, deps: &dyn Any) -> bool {
    kept.downcast_ref::<D>()
        .zip(deps.downcast_ref::<D>())
        .is_some_and(|(kept, deps)| kept == deps)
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

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Key {
    pub path: Vec<wire::ElementIdWire>,
    pub row: Option<usize>,
    pub id: MemoId,
}

pub(crate) struct Entry {
    pub deps: Box<dyn Any>,
    pub shell: wire::Node,
    pub journal: slots::Journal,
    pub dense: Vec<Vec<wire::ElementIdWire>>,
    pub lists: Vec<(crate::ListState, Vec<wire::ElementIdWire>)>,
    pub seen: u64,
    // the memos lowered or kept inside it, which stand while it is kept
    pub within: Vec<Key>,
    pub reads: Vec<Read>,
}

pub(crate) struct Lowered {
    pub render: u64,
    pub seen: u64,
}

pub(crate) struct Hit {
    pub path: Vec<wire::ElementIdWire>,
    pub id: MemoId,
    pub check: Option<wire::Node>,
}

#[derive(Default)]
pub(crate) struct Cache {
    pub entries: HashMap<Key, Entry>,
    pub frame: u64,
    // Each entity's count of its own notifies, what a subtree that read it
    // is kept by.
    pub notifies: HashMap<u64, u64>,
    // The same with those of every entity drawn inside it, and the entity
    // each was last drawn inside: what a child entity is kept by.
    pub versions: HashMap<u64, u64>,
    pub parents: HashMap<u64, u64>,
    // The render each subtree on screen was last lowered in, and the last
    // frame that drew it, kept while `entries` are forgotten.
    pub lowered: HashMap<Key, Lowered>,
    // The memos the frame lowered anew, in the order it reached them.
    pub anew: Vec<(MemoId, Why)>,
    // The memos the frame kept, standing in its tree as their shells.
    pub hits: Vec<Hit>,
    // The memos the frame kept, in the order it reached them, after its hits are placed.
    pub kept: Vec<MemoId>,
}

impl Cache {
    pub fn begin_frame(&mut self) {
        self.frame += 1;
        self.anew.clear();
        self.hits.clear();
        self.kept.clear();
    }

    // Drops every subtree the frame did not draw, as the routes it took
    // are freed.
    pub fn end_frame(&mut self) {
        let frame = self.frame;
        self.entries.retain(|_, entry| entry.seen == frame);
        self.lowered.retain(|_, lowered| lowered.seen == frame);
    }

    // The render `key`'s subtree was last lowered in, where it stood on
    // screen in every frame since.
    pub fn lowers(&mut self, key: Key, render: u64) -> Option<u64> {
        let seen = self.frame;
        let last = self.lowered.insert(key, Lowered { render, seen })?;
        (last.seen + 1 >= seen).then_some(last.render)
    }

    // The frame draws what it kept under `key`, and what lies in it.
    pub fn keeps(&mut self, key: &Key, within: &[Key]) {
        let frame = self.frame;
        for key in within {
            if let Some(entry) = self.entries.get_mut(key) {
                entry.seen = frame;
            }
        }
        for key in within.iter().chain([key]) {
            if let Some(lowered) = self.lowered.get_mut(key) {
                lowered.seen = frame;
            }
        }
    }

    // Something any subtree may read changed: every one lowers again.
    pub fn forget(&mut self) {
        self.entries.clear();
    }

    pub fn resized(&mut self, size: gpui::Size<gpui::Pixels>) {
        self.entries
            .retain(|_, entry| entry.reads.iter().all(|read| read.stands_at(size)));
    }

    pub fn notified(&mut self, entity: u64) {
        *self.notifies.entry(entity).or_default() += 1;
        let mut at = Some(entity);
        let mut walked = 0;
        while let Some(entity) = at {
            *self.versions.entry(entity).or_default() += 1;
            at = self.parents.get(&entity).copied();
            walked += 1;
            if walked > self.parents.len() {
                break;
            }
        }
    }

    pub fn release(&mut self, gone: &[u64]) {
        self.notifies.retain(|entity, _| !gone.contains(entity));
        self.versions.retain(|entity, _| !gone.contains(entity));
        self.parents
            .retain(|child, parent| !gone.contains(child) && !gone.contains(parent));
    }

    pub fn notifies(&self, entity: u64) -> u64 {
        self.notifies.get(&entity).copied().unwrap_or_default()
    }

    pub fn version(&self, entity: u64) -> u64 {
        self.versions.get(&entity).copied().unwrap_or_default()
    }
}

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

fn find(
    root: &wire::Node,
    targets: &HashMap<&[wire::ElementIdWire], usize>,
) -> HashMap<Vec<u32>, usize> {
    found(root, targets, false).at
}

pub(crate) fn find_all(
    root: &wire::Node,
    targets: &HashMap<&[wire::ElementIdWire], usize>,
) -> Found {
    found(root, targets, true)
}

fn found(
    root: &wire::Node,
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
    walk(root, None, &ahead, &mut Vec::new(), inside, &mut found);
    found
}

// A quiet field draws nothing for what is typed in it: the host holds those words already, so a
// kept field that shows an older revision of the same document is no part drawn too late.
fn take_what_was_typed(kept: &mut wire::Node, now: &wire::Node) {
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

fn check(hit: &Hit, kept: &wire::Node) {
    if let Some(now) = &hit.check {
        let name = format!("memo {} at {:?}", hit.id, hit.path);
        is_drawn_as(kept, now, &name, "its deps leave out something it reads");
    }
}

fn is_drawn_as(kept: &wire::Node, now: &wire::Node, name: &str, why: &str) {
    let (mut was, mut now) = (kept.clone(), now.clone());
    take_what_was_typed(&mut was, &now);
    let patches = wire::diff(&mut was, &mut now);
    assert!(
        patches.is_empty(),
        "{name} was kept, but lowering it again draws something else ({} patches, \
         the first {:?}): {why}",
        patches.len(),
        patches.first()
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

pub(crate) fn keeping(
    last: &mut wire::Node,
    new: &mut wire::Node,
    hits: &[Hit],
    lists: &[SentRows],
    checks: bool,
) -> Option<Vec<wire::Patch>> {
    let targets: HashMap<&[wire::ElementIdWire], usize> = hits
        .iter()
        .enumerate()
        .map(|(index, hit)| (hit.path.as_slice(), index))
        .collect();
    let standing = find(new, &targets);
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
        check(&hits[hit], old);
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
    let behind = find(last, &rest);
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
        check(&hits[hit], &node);
        let Some(shell) = placed(new, &mut patches, &at) else {
            assert!(!checks, "memo {} stands nowhere in its frame", hits[hit].id);
            return None;
        };
        *shell = node;
    }
    Some(patches)
}
