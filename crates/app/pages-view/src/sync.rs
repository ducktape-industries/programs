//! The open page against the pages program: its blocks as last heard, the one edit in flight, the
//! edits that turn what was heard into what the page shows, and each change heard from others
//! carried over what this view has not yet seen land.
use std::collections::{BTreeMap, BTreeSet};

use borsh::{BorshDeserialize, BorshSerialize};
use pages_contract::text::{self, transform};
use pages_contract::{
    BlockEdit, BlockId, Change, Event, KEPT_FOR_THE_FRAME_ANCHOR_WINDOW, Kind, Marked, PageBlock,
    PageId, Splice, Style, TITLE, order,
};

#[derive(Clone, Debug, PartialEq, BorshSerialize, BorshDeserialize)]
pub(crate) struct Node {
    pub(crate) parent: Option<BlockId>,
    pub(crate) pos: Vec<u8>,
    pub(crate) kind: Kind,
    pub(crate) text: String,
    pub(crate) marks: Vec<Marked>,
    pub(crate) checked: bool,
    pub(crate) rev: u64,
    pub(crate) by: Option<pages_contract::AccountNumber>,
}

/// A block as the page shows it, in reading order: its parent and the sibling before it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Want {
    pub(crate) id: BlockId,
    pub(crate) parent: Option<BlockId>,
    pub(crate) after: Option<BlockId>,
    pub(crate) kind: Kind,
    pub(crate) text: String,
    pub(crate) marks: Vec<Marked>,
    pub(crate) checked: bool,
}

/// A page's blocks by id.
#[derive(Clone, Debug, Default, PartialEq, BorshSerialize, BorshDeserialize)]
pub(crate) struct Tree {
    pub(crate) nodes: BTreeMap<BlockId, Node>,
}

/// A heard change that does not follow what was heard before it: the page is read again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Gap;

impl Tree {
    pub(crate) fn of(blocks: Vec<PageBlock>) -> Self {
        let nodes = blocks
            .into_iter()
            .map(|block| (block.id, node(block)))
            .collect();
        Tree { nodes }
    }

    pub(crate) fn shown(wanted: &[Want]) -> Self {
        let mut last: BTreeMap<Option<BlockId>, Vec<u8>> = BTreeMap::new();
        let mut nodes = BTreeMap::new();
        for want in wanted {
            let above = last.entry(want.parent).or_default();
            let pos = order::between(Some(above.as_slice()).filter(|pos| !pos.is_empty()), None);
            above.clone_from(&pos);
            let node = Node {
                parent: want.parent,
                pos,
                kind: want.kind.clone(),
                text: want.text.clone(),
                marks: want.marks.clone(),
                checked: want.checked,
                rev: 0,
                by: None,
            };
            nodes.insert(want.id, node);
        }
        Tree { nodes }
    }

    pub(crate) fn children(&self, parent: Option<BlockId>) -> Vec<BlockId> {
        let mut children: Vec<(&Vec<u8>, BlockId)> = self
            .nodes
            .iter()
            .filter(|(id, node)| (node.parent == parent) & (**id != TITLE))
            .map(|(id, node)| (&node.pos, *id))
            .collect();
        children.sort();
        children.into_iter().map(|(_, id)| id).collect()
    }

    pub(crate) fn links_to(&self, url: &str) -> bool {
        let mut marks = self.nodes.values().flat_map(|node| &node.marks);
        marks.any(|mark| matches!(&mark.style, Style::Link(to) if to == url))
    }

    fn place(
        &self,
        parent: Option<BlockId>,
        after: Option<BlockId>,
        moving: Option<BlockId>,
    ) -> Option<Vec<u8>> {
        let siblings: Vec<BlockId> = self
            .children(parent)
            .into_iter()
            .filter(|id| Some(*id) != moving)
            .collect();
        let at = match after {
            None => 0,
            Some(after) => siblings.iter().position(|id| *id == after)? + 1,
        };
        let pos = |id: Option<&BlockId>| id.and_then(|id| self.nodes.get(id)).map(|n| &n.pos);
        let low = at.checked_sub(1).and_then(|at| pos(siblings.get(at)));
        let high = pos(siblings.get(at));
        Some(order::between(
            low.map(Vec::as_slice),
            high.map(Vec::as_slice),
        ))
    }

    fn inside(&self, block: BlockId, parent: Option<BlockId>) -> bool {
        let mut above = parent;
        while let Some(id) = above {
            if id == block {
                return true;
            }
            above = self.nodes.get(&id).and_then(|node| node.parent);
        }
        false
    }

    fn remove(&mut self, block: BlockId) {
        let mut gone = vec![block];
        while let Some(id) = gone.pop() {
            self.nodes.remove(&id);
            gone.extend(self.children(Some(id)));
        }
    }

    pub(crate) fn hear(&mut self, change: &Change) -> Result<bool, Gap> {
        match change {
            Change::Inserted(block) => {
                let new = !self.nodes.contains_key(&block.id);
                if new {
                    self.nodes.insert(block.id, node(block.clone()));
                }
                return Ok(new);
            }
            Change::Removed { block } => {
                let stands = self.nodes.contains_key(block);
                self.remove(*block);
                return Ok(stands);
            }
            Change::Text { block, rev, edits } => {
                let Some(node) = self.fresh(*block, *rev)? else {
                    return Ok(false);
                };
                text::apply(&mut node.text, edits).map_err(|_| Gap)?;
                text::carry_marks(&mut node.marks, edits);
                node.rev = *rev;
            }
            Change::Marked {
                block,
                rev,
                start,
                end,
                style,
                on,
            } => {
                let Some(node) = self.fresh(*block, *rev)? else {
                    return Ok(false);
                };
                if start < end {
                    text::set_style(&mut node.marks, *start, *end, style, *on);
                }
                node.rev = *rev;
            }
            Change::Moved {
                block,
                rev,
                parent,
                pos,
            } => {
                let Some(node) = self.fresh(*block, *rev)? else {
                    return Ok(false);
                };
                node.parent = *parent;
                node.pos = pos.clone();
                node.rev = *rev;
            }
            Change::Kind { block, rev, kind } => {
                let Some(node) = self.fresh(*block, *rev)? else {
                    return Ok(false);
                };
                node.kind = kind.clone();
                node.rev = *rev;
            }
            Change::Checked {
                block,
                rev,
                checked,
            } => {
                let Some(node) = self.fresh(*block, *rev)? else {
                    return Ok(false);
                };
                node.checked = *checked;
                node.rev = *rev;
            }
        }
        Ok(true)
    }

    fn fresh(&mut self, block: BlockId, rev: u64) -> Result<Option<&mut Node>, Gap> {
        let Some(node) = self.nodes.get_mut(&block) else {
            return Err(Gap);
        };
        if node.rev >= rev {
            return Ok(None);
        }
        match node.rev + 1 == rev {
            true => Ok(Some(node)),
            false => Err(Gap),
        }
    }

    pub(crate) fn edit(&mut self, edit: &BlockEdit) -> bool {
        match edit {
            BlockEdit::Insert {
                block,
                parent,
                after,
                kind,
                text,
                marks,
            } => {
                let parent_stands = parent.is_none_or(|parent| self.nodes.contains_key(&parent));
                let taken = self.nodes.contains_key(block);
                if taken | !parent_stands {
                    return false;
                }
                let Some(pos) = self.place(*parent, *after, None) else {
                    return false;
                };
                let node = Node {
                    parent: *parent,
                    pos,
                    kind: kind.clone(),
                    text: text.clone(),
                    marks: marks.clone(),
                    checked: false,
                    rev: 0,
                    by: None,
                };
                self.nodes.insert(*block, node);
                true
            }
            BlockEdit::EditText { block, edits, .. } => self.revised(*block, |node| {
                let fits = text::apply(&mut node.text, edits).is_ok();
                text::carry_marks(&mut node.marks, edits);
                fits
            }),
            BlockEdit::Mark {
                block,
                start,
                end,
                style,
                on,
                ..
            } => self.revised(*block, |node| {
                if start < end {
                    text::set_style(&mut node.marks, *start, *end, style, *on);
                }
                true
            }),
            BlockEdit::Move {
                block,
                parent,
                after,
            } => {
                if *after == Some(*block) {
                    return self.nodes.contains_key(block);
                }
                let parent_stands = parent.is_none_or(|parent| self.nodes.contains_key(&parent));
                let under_itself = self.inside(*block, *parent);
                if !parent_stands | under_itself {
                    return false;
                }
                let Some(pos) = self.place(*parent, *after, Some(*block)) else {
                    return false;
                };
                self.revised(*block, |node| {
                    node.parent = *parent;
                    node.pos = pos;
                    true
                })
            }
            BlockEdit::Remove { block } => {
                let stands = self.nodes.contains_key(block);
                self.remove(*block);
                stands
            }
            BlockEdit::SetKind { block, kind } => self.revised(*block, |node| {
                node.kind = kind.clone();
                true
            }),
            BlockEdit::SetChecked { block, checked } => self.revised(*block, |node| {
                let is_a_todo = matches!(node.kind, Kind::Todo { .. });
                node.checked = *checked;
                is_a_todo
            }),
        }
    }

    fn revised(&mut self, block: BlockId, change: impl FnOnce(&mut Node) -> bool) -> bool {
        let Some(node) = self.nodes.get_mut(&block) else {
            return false;
        };
        node.rev += 1;
        change(node)
    }
}

fn block_of(change: &Change) -> BlockId {
    match change {
        Change::Inserted(block) => block.id,
        Change::Removed { block }
        | Change::Text { block, .. }
        | Change::Marked { block, .. }
        | Change::Moved { block, .. }
        | Change::Kind { block, .. }
        | Change::Checked { block, .. } => *block,
    }
}

fn node(block: PageBlock) -> Node {
    Node {
        parent: block.parent,
        pos: block.pos,
        kind: block.kind,
        text: block.text,
        marks: block.marks,
        checked: block.checked,
        rev: block.rev,
        by: Some(block.by),
    }
}

pub(crate) fn splice_between(old: &str, new: &str) -> Option<Splice> {
    if old == new {
        return None;
    }
    let mut start = old
        .bytes()
        .zip(new.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    while !(old.is_char_boundary(start) & new.is_char_boundary(start)) {
        start -= 1;
    }
    let room = old.len().min(new.len()) - start;
    let mut end = old
        .bytes()
        .rev()
        .zip(new.bytes().rev())
        .take(room)
        .take_while(|(a, b)| a == b)
        .count();
    while !(old.is_char_boundary(old.len() - end) & new.is_char_boundary(new.len() - end)) {
        end -= 1;
    }
    Some(Splice {
        at: start as u32,
        delete: (old.len() - end - start) as u32,
        insert: new[start..new.len() - end].to_owned(),
    })
}

pub(crate) fn tidy(marks: &[Marked]) -> Vec<Marked> {
    let mut tidy = Vec::new();
    for mark in marks {
        text::set_style(&mut tidy, mark.start, mark.end, &mark.style, true);
    }
    tidy
}

fn marks_between<'a>(
    had: &'a [Marked],
    has: &'a [Marked],
) -> impl Iterator<Item = (&'a Marked, bool)> {
    let cut = had
        .iter()
        .filter(|mark| !has.contains(mark))
        .map(|mark| (mark, false));
    let set = has
        .iter()
        .filter(|mark| !had.contains(mark))
        .map(|mark| (mark, true));
    cut.chain(set)
}

fn prev_kept(tree: &Tree, id: BlockId, kept: &BTreeSet<BlockId>) -> Option<BlockId> {
    let parent = tree.nodes.get(&id)?.parent;
    let siblings = tree.children(parent);
    let at = siblings.iter().position(|each| *each == id)?;
    siblings[..at]
        .iter()
        .rev()
        .find(|each| kept.contains(each))
        .copied()
}

fn longest_rising<Key: Ord>(siblings: &[(Key, BlockId)]) -> Vec<BlockId> {
    let mut ends: Vec<usize> = Vec::new();
    let mut before = Vec::with_capacity(siblings.len());
    for (at, (key, _)) in siblings.iter().enumerate() {
        let length = ends.partition_point(|end| siblings[*end].0 < *key);
        before.push(length.checked_sub(1).map(|shorter| ends[shorter]));
        match ends.get_mut(length) {
            Some(end) => *end = at,
            None => ends.push(at),
        }
    }
    let run = std::iter::successors(ends.last().copied(), |at| before[*at]);
    run.map(|at| siblings[at].1).collect()
}

fn standing(heard: &Tree, wanted: &[Want]) -> BTreeSet<BlockId> {
    let mut siblings: BTreeMap<Option<BlockId>, Vec<_>> = BTreeMap::new();
    for want in wanted.iter().filter(|want| want.id != TITLE) {
        let node = heard.nodes.get(&want.id);
        if let Some(node) = node.filter(|node| node.parent == want.parent) {
            let place = (&node.pos, want.id);
            siblings
                .entry(want.parent)
                .or_default()
                .push((place, want.id));
        }
    }
    let kept = siblings.values().flat_map(|row| longest_rising(row));
    kept.collect()
}

pub(crate) fn diff(heard: &Tree, wanted: &[Want]) -> (Vec<BlockEdit>, Tree) {
    let standing = standing(heard, wanted);
    let mut sim = heard.clone();
    let mut edits = Vec::new();
    let mut push = |sim: &mut Tree, edit: BlockEdit| {
        if sim.edit(&edit) {
            edits.push(edit);
        }
    };
    let kept: BTreeSet<BlockId> = wanted.iter().map(|want| want.id).collect();
    for want in wanted.iter().filter(|want| want.id != TITLE) {
        let stands = sim.nodes.get(&want.id).map(|node| {
            let same_parent = node.parent == want.parent;
            let in_place = || prev_kept(&sim, want.id, &kept) == want.after;
            standing.contains(&want.id) || (same_parent && in_place())
        });
        match stands {
            None => push(
                &mut sim,
                BlockEdit::Insert {
                    block: want.id,
                    parent: want.parent,
                    after: want.after,
                    kind: want.kind.clone(),
                    text: want.text.clone(),
                    marks: tidy(&want.marks),
                },
            ),
            Some(false) => push(
                &mut sim,
                BlockEdit::Move {
                    block: want.id,
                    parent: want.parent,
                    after: want.after,
                },
            ),
            Some(true) => {}
        }
    }
    let gone: Vec<BlockId> = sim
        .nodes
        .iter()
        .filter(|(id, node)| {
            let unwanted = !kept.contains(id) & (**id != TITLE);
            let parent_kept = node.parent.is_none_or(|parent| kept.contains(&parent));
            unwanted & parent_kept
        })
        .map(|(id, _)| *id)
        .collect();
    for block in gone {
        push(&mut sim, BlockEdit::Remove { block });
    }
    for want in wanted {
        let Some(before) = heard.nodes.get(&want.id) else {
            continue;
        };
        let Some(now) = sim.nodes.get(&want.id).cloned() else {
            continue;
        };
        if (now.kind != want.kind) & (want.id != TITLE) {
            let kind = want.kind.clone();
            push(
                &mut sim,
                BlockEdit::SetKind {
                    block: want.id,
                    kind,
                },
            );
        }
        let is_a_todo = matches!(want.kind, Kind::Todo { .. });
        if (now.checked != want.checked) & is_a_todo {
            let checked = want.checked;
            push(
                &mut sim,
                BlockEdit::SetChecked {
                    block: want.id,
                    checked,
                },
            );
        }
        let rev = before.rev;
        if let Some(splice) = splice_between(&now.text, &want.text) {
            let edits = vec![splice];
            push(
                &mut sim,
                BlockEdit::EditText {
                    block: want.id,
                    rev,
                    edits,
                },
            );
            continue;
        }
        let (had, has) = (tidy(&now.marks), tidy(&want.marks));
        for (mark, on) in marks_between(&had, &has) {
            let marked = BlockEdit::Mark {
                block: want.id,
                rev,
                start: mark.start,
                end: mark.end,
                style: mark.style.clone(),
                on,
            };
            push(&mut sim, marked);
        }
    }
    (edits, sim)
}

/// An edit sent and not yet seen land: its tag, its edits carried over what landed since, and
/// who tells how it ended.
#[derive(Clone, Debug, PartialEq, BorshSerialize, BorshDeserialize)]
pub(crate) struct Flight {
    pub(crate) tag: u64,
    pub(crate) edits: Vec<BlockEdit>,
    pub(crate) teller: Teller,
    /// The feed was asked and named no end: the next save asks it again.
    pub(crate) unheard: bool,
}

/// Who tells how the edit in flight ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub(crate) enum Teller {
    /// The ask that sent it.
    Submit,
    /// The host's outbox: an earlier instance of the view sent it.
    Outbox,
    /// The page's feed, read to its end once: the outbox no longer knows it.
    Feed,
    /// Its event, or the first block past `until`: the node could not say.
    Doubt { until: u64 },
    /// The page's feed: no block can carry it any more. Not there, it is said and stays, to be
    /// known if it is heard after all, until the next save.
    Lapsed,
    /// Nobody more: a block carries it, and its event is still to be heard.
    Landed,
    /// The page's feed, until no block can carry it any more: whoever sent it is gone with the
    /// host's outbox, and the first block heard says until when.
    Gone { until: Option<u64> },
}

/// What a page read whole says of an edit no feed tells of any more.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fate {
    Landed,
    Never,
    Unknown,
}

fn edited(edit: &BlockEdit) -> BlockId {
    match edit {
        BlockEdit::Insert { block, .. }
        | BlockEdit::EditText { block, .. }
        | BlockEdit::Mark { block, .. }
        | BlockEdit::Move { block, .. }
        | BlockEdit::Remove { block }
        | BlockEdit::SetKind { block, .. }
        | BlockEdit::SetChecked { block, .. } => *block,
    }
}

impl Node {
    fn says(&self, other: &Node) -> bool {
        let is_placed = self.parent == other.parent;
        let is_kind = (&self.kind, self.checked) == (&other.kind, other.checked);
        let is_text = (&self.text, tidy(&self.marks)) == (&other.text, tidy(&other.marks));
        is_placed & is_kind & is_text
    }
}

impl Flight {
    fn text_of(&self, block: BlockId) -> Vec<Splice> {
        self.edits
            .iter()
            .filter_map(|edit| match edit {
                BlockEdit::EditText {
                    block: of, edits, ..
                } if *of == block => Some(edits.clone()),
                _ => None,
            })
            .flatten()
            .collect()
    }

    fn carry_over(&mut self, block: BlockId, landed: &[Splice]) {
        for edit in &mut self.edits {
            match edit {
                BlockEdit::EditText {
                    block: of, edits, ..
                } if *of == block => *edits = transform(edits, landed).0,
                BlockEdit::Mark {
                    block: of,
                    start,
                    end,
                    ..
                } if *of == block => (*start, *end) = text::carry_range(*start, *end, landed),
                _ => {}
            }
        }
    }
}

/// What a change heard from someone else does to the page as it shows now.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Shown {
    /// Splices of the block's text as the page shows it.
    Text { block: BlockId, edits: Vec<Splice> },
    /// A style set or cut over the block's text as the page shows it.
    Marked {
        block: BlockId,
        start: u32,
        end: u32,
        style: pages_contract::Style,
        on: bool,
    },
    /// A block placed, moved, removed, or made another kind: read it from the blocks heard.
    Placed(Change),
}

/// The open page's sync: what was heard of it, the edit in flight, and the blocks as they will
/// stand once it lands.
#[derive(Clone, Debug, Default, PartialEq, BorshSerialize, BorshDeserialize)]
pub(crate) struct Sync {
    pub(crate) page: PageId,
    pub(crate) seq: u64,
    pub(crate) heard: Tree,
    pub(crate) shadow: Tree,
    pub(crate) flight: Option<Flight>,
}

impl Sync {
    pub(crate) fn of(page: PageId, seq: u64, heard: Tree) -> Self {
        Sync {
            page,
            seq,
            shadow: heard.clone(),
            heard,
            flight: None,
        }
    }

    pub(crate) fn send(&mut self, wanted: &[Want], tag: u64) -> Option<Vec<BlockEdit>> {
        if self.flight.is_some() {
            return None;
        }
        let (edits, shadow) = diff(&self.heard, wanted);
        if edits.is_empty() {
            return None;
        }
        self.shadow = shadow;
        self.flight = Some(Flight {
            tag,
            edits: edits.clone(),
            teller: Teller::Submit,
            unheard: false,
        });
        Some(edits)
    }

    pub(crate) fn flown(&self) -> Option<u64> {
        self.flight.as_ref().map(|flight| flight.tag)
    }

    pub(crate) fn told_by(&self, teller: Teller) -> bool {
        (self.flight.as_ref()).is_some_and(|flight| flight.teller == teller)
    }

    pub(crate) fn is_unheard(&self) -> bool {
        self.flight.as_ref().is_some_and(|flight| flight.unheard)
    }

    pub(crate) fn set_unheard(&mut self, unheard: bool) {
        if let Some(flight) = &mut self.flight {
            flight.unheard = unheard;
        }
    }

    pub(crate) fn feed_tells(&self) -> bool {
        self.told_by(Teller::Feed) | self.told_by(Teller::Lapsed)
    }

    pub(crate) fn is_ended_by_a_block(&self) -> bool {
        let teller = self.flight.as_ref().map(|flight| flight.teller);
        matches!(teller, Some(Teller::Doubt { .. } | Teller::Gone { .. }))
    }

    pub(crate) fn may_land(&self) -> bool {
        let teller = self.flight.as_ref().map(|flight| flight.teller);
        matches!(teller, Some(Teller::Gone { .. }))
    }

    pub(crate) fn is_judged_by_the_page(&self) -> bool {
        self.feed_tells() | self.may_land() | self.told_by(Teller::Landed)
    }

    pub(crate) fn block_landed(&mut self, height: u64) -> Option<Teller> {
        let flight = self.flight.as_mut()?;
        let (until, next) = match flight.teller {
            Teller::Doubt { until } => (until, Teller::Lapsed),
            Teller::Gone { until: Some(until) } => (until, Teller::Feed),
            Teller::Gone { until: None } => {
                let until = Some(height + KEPT_FOR_THE_FRAME_ANCHOR_WINDOW);
                flight.teller = Teller::Gone { until };
                return None;
            }
            _ => return None,
        };
        (height > until).then_some(next)
    }

    pub(crate) fn fate(&self, now: &Tree) -> Option<Fate> {
        let flight = self.flight.as_ref()?;
        if flight.teller == Teller::Landed {
            return None;
        }
        let touched: BTreeSet<BlockId> = flight.edits.iter().map(edited).collect();
        let at = |id: &BlockId| {
            let trees = [&self.heard, &self.shadow, now];
            trees.map(|tree| tree.nodes.get(id))
        };
        let is_untouched = touched.iter().any(|id| {
            let [was, _, is] = at(id);
            was.zip(is).is_some_and(|(was, is)| was.rev == is.rev)
        });
        let is_there = touched.iter().any(|id| match at(id) {
            [None, _, Some(_)] | [Some(_), None, None] => true,
            [Some(_), Some(sent), Some(is)] => sent.says(is),
            _ => false,
        });
        let was_only_added = touched.iter().all(|id| at(id)[0].is_none());
        Some(match (is_untouched, is_there, was_only_added) {
            (true, _, _) => Fate::Never,
            (false, true, _) => Fate::Landed,
            (false, false, true) => Fate::Never,
            (false, false, false) => Fate::Unknown,
        })
    }

    pub(crate) fn told(&mut self, teller: Teller) {
        if let Some(flight) = &mut self.flight {
            flight.teller = teller;
        }
    }

    pub(crate) fn lost(&mut self) {
        self.flight = None;
        self.shadow = self.heard.clone();
    }

    pub(crate) fn hear(
        &mut self,
        event: &Event,
        me: Option<u64>,
        mut shown: BTreeMap<BlockId, String>,
    ) -> Result<Vec<Shown>, Gap> {
        self.seq = event.seq;
        let ours = self
            .flight
            .as_ref()
            .is_some_and(|flight| (flight.tag == event.tag) & (Some(event.by) == me));
        if ours {
            return self.hear_our_own(event, shown);
        }
        let mut out = Vec::new();
        for change in &event.changes {
            if !self.heard.hear(change)? {
                continue;
            }
            out.push(self.show(change, &mut shown));
            self.shadow = self.replayed();
        }
        Ok(out)
    }

    fn hear_our_own(
        &mut self,
        event: &Event,
        mut shown: BTreeMap<BlockId, String>,
    ) -> Result<Vec<Shown>, Gap> {
        for change in &event.changes {
            self.heard.hear(change)?;
        }
        self.flight = None;
        let touched: BTreeSet<BlockId> = event.changes.iter().map(block_of).collect();
        let mut out = Vec::new();
        for block in touched {
            let predicted = self.shadow.nodes.get(&block).cloned();
            let landed = self.heard.nodes.get(&block).cloned();
            let (Some(predicted), Some(landed)) = (predicted, landed) else {
                continue;
            };
            let mut predicted_marks = predicted.marks;
            if let Some(splice) = splice_between(&predicted.text, &landed.text) {
                text::carry_marks(&mut predicted_marks, std::slice::from_ref(&splice));
                let correction = Change::Text {
                    block,
                    rev: landed.rev,
                    edits: vec![splice],
                };
                out.push(self.show(&correction, &mut shown));
            }
            let (had, has) = (tidy(&predicted_marks), tidy(&landed.marks));
            self.shadow.nodes.insert(block, landed.clone());
            for (mark, on) in marks_between(&had, &has) {
                let correction = Change::Marked {
                    block,
                    rev: landed.rev,
                    start: mark.start,
                    end: mark.end,
                    style: mark.style.clone(),
                    on,
                };
                out.push(self.show(&correction, &mut shown));
            }
        }
        self.shadow = self.heard.clone();
        Ok(out)
    }

    fn show(&mut self, change: &Change, shown: &mut BTreeMap<BlockId, String>) -> Shown {
        let carried = self.carried(change, shown);
        if let Shown::Text { block, edits } = &carried {
            shown.entry(*block).and_modify(|text| {
                text::apply(text, edits).ok();
            });
        }
        carried
    }

    pub(crate) fn replayed(&self) -> Tree {
        let mut shadow = self.heard.clone();
        if let Some(flight) = &self.flight {
            for edit in &flight.edits {
                shadow.edit(edit);
            }
        }
        shadow
    }

    fn pending(&self, block: BlockId, shown: &BTreeMap<BlockId, String>) -> Vec<Splice> {
        let mut pending = self
            .flight
            .as_ref()
            .map(|flight| flight.text_of(block))
            .unwrap_or_default();
        let unsent = self
            .shadow
            .nodes
            .get(&block)
            .zip(shown.get(&block))
            .and_then(|(node, now)| splice_between(&node.text, now));
        pending.extend(unsent);
        pending
    }

    fn carried(&mut self, change: &Change, shown: &BTreeMap<BlockId, String>) -> Shown {
        match change {
            Change::Text { block, edits, .. } => {
                let pending = self.pending(*block, shown);
                let landed = transform(&pending, edits).1;
                if let Some(flight) = &mut self.flight {
                    flight.carry_over(*block, edits);
                }
                Shown::Text {
                    block: *block,
                    edits: landed,
                }
            }
            Change::Marked {
                block,
                start,
                end,
                style,
                on,
                ..
            } => {
                let pending = self.pending(*block, shown);
                let (start, end) = text::carry_range(*start, *end, &pending);
                Shown::Marked {
                    block: *block,
                    start,
                    end,
                    style: style.clone(),
                    on: *on,
                }
            }
            other => Shown::Placed(other.clone()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pages::Style;

    fn block(id: BlockId, text: &str, marks: Vec<Marked>, rev: u64, pos: u8) -> PageBlock {
        PageBlock {
            id,
            parent: None,
            pos: vec![pos],
            kind: Kind::Paragraph,
            text: text.into(),
            marks,
            checked: false,
            rev,
            by: 1,
        }
    }

    fn want(id: BlockId, after: Option<BlockId>, text: &str, marks: Vec<Marked>) -> Want {
        Want {
            id,
            parent: None,
            after,
            kind: Kind::Paragraph,
            text: text.into(),
            marks,
            checked: false,
        }
    }

    fn put(at: u32, insert: &str) -> Splice {
        Splice {
            at,
            delete: 0,
            insert: insert.into(),
        }
    }

    fn event(seq: u64, by: u64, tag: u64, changes: Vec<Change>) -> Event {
        Event {
            seq,
            height: seq,
            by,
            tag,
            changes,
        }
    }

    fn typed(block: BlockId, rev: u64, edits: Vec<Splice>) -> Change {
        Change::Text { block, rev, edits }
    }

    fn diffed(order: &[BlockId]) -> Vec<BlockEdit> {
        let blocks = (2..8).map(|id| block(id, "", Vec::new(), 1, id as u8));
        let heard = Tree::of(blocks.collect());
        let before = std::iter::once(None).chain(order.iter().copied().map(Some));
        let wanted: Vec<Want> = (order.iter().zip(before))
            .map(|(id, before)| want(*id, before, "", Vec::new()))
            .collect();
        let (edits, sent) = diff(&heard, &wanted);
        let again = diff(&sent, &wanted).0;
        assert!(again.is_empty(), "{order:?} is not whole yet: {again:?}");
        edits
    }

    #[test]
    fn a_new_order_is_sent_in_the_fewest_moves() {
        let moved = |block, after| BlockEdit::Move {
            block,
            parent: None,
            after,
        };
        assert_eq!(diffed(&[2, 3, 4, 5, 6, 7]), []);
        assert_eq!(diffed(&[3, 4, 5, 6, 7, 2]), [moved(2, Some(7))]);
        assert_eq!(diffed(&[7, 2, 3, 4, 5, 6]), [moved(7, None)]);
        let two = [moved(2, Some(4)), moved(5, Some(7))];
        assert_eq!(diffed(&[3, 4, 2, 6, 7, 5]), two);
        assert_eq!(diffed(&[7, 6, 5, 4, 3, 2]).len(), 5);
    }

    #[test]
    fn an_edit_the_open_read_already_holds_is_not_shown_again_and_the_next_one_is() {
        let inserted = block(6, "new", Vec::new(), 0, 2);
        let blocks = vec![block(5, "A hello", Vec::new(), 2, 1), inserted.clone()];
        let mut sync = Sync::of(1, 0, Tree::of(blocks));
        let shown = BTreeMap::from([(5, "A hello".to_owned()), (6, "new".to_owned())]);
        let replayed = event(
            1,
            2,
            9,
            vec![Change::Inserted(inserted), typed(5, 2, vec![put(0, "A ")])],
        );
        assert_eq!(sync.hear(&replayed, Some(1), shown.clone()), Ok(Vec::new()));
        let screen = [
            want(5, None, "A hello", Vec::new()),
            want(6, Some(5), "new", Vec::new()),
        ];
        assert_eq!(sync.send(&screen, 7), None);
        let next = event(2, 2, 10, vec![typed(5, 3, vec![put(7, "!")])]);
        let expected = Shown::Text {
            block: 5,
            edits: vec![put(7, "!")],
        };
        assert_eq!(sync.hear(&next, Some(1), shown), Ok(vec![expected]));
        assert_eq!(sync.heard.nodes[&5].text, "A hello!");
    }

    #[test]
    fn our_typing_the_program_kept_off_a_mention_shows_as_it_landed_and_is_not_sent_back() {
        let mention = Marked {
            start: 3,
            end: 7,
            style: Style::Mention("<@15>".into()),
        };
        let before = block(5, "hi @ann", vec![mention.clone()], 1, 1);
        let mut sync = Sync::of(1, 0, Tree::of(vec![before]));
        let sent = sync.send(&[want(5, None, "hi @an!n", Vec::new())], 7);
        let typed_inside = BlockEdit::EditText {
            block: 5,
            rev: 1,
            edits: vec![put(6, "!")],
        };
        assert_eq!(sent, Some(vec![typed_inside]));
        let mut screen = "hi @an!n?".to_owned();
        let mut screen_marks: Vec<Marked> = Vec::new();
        let echo = event(1, 1, 7, vec![typed(5, 2, vec![put(7, "!")])]);
        let heard = sync
            .hear(&echo, Some(1), BTreeMap::from([(5, screen.clone())]))
            .expect("the echo follows what was heard");
        for shown in heard {
            match shown {
                Shown::Text { edits, .. } => {
                    text::apply(&mut screen, &edits).expect("fits the screen");
                    text::carry_marks(&mut screen_marks, &edits);
                }
                Shown::Marked {
                    start,
                    end,
                    style,
                    on,
                    ..
                } => text::set_style(&mut screen_marks, start, end, &style, on),
                Shown::Placed(change) => panic!("nothing was placed: {change:?}"),
            }
        }
        assert_eq!(screen, "hi @ann!?");
        assert_eq!(tidy(&screen_marks), [mention]);
        let resent = sync.send(&[want(5, None, &screen, screen_marks.clone())], 8);
        let only_the_unsent = BlockEdit::EditText {
            block: 5,
            rev: 2,
            edits: vec![put(8, "?")],
        };
        assert_eq!(resent, Some(vec![only_the_unsent]));
        let landed = event(2, 1, 8, vec![typed(5, 3, vec![put(8, "?")])]);
        let shown = BTreeMap::from([(5, screen.clone())]);
        assert_eq!(sync.hear(&landed, Some(1), shown), Ok(Vec::new()));
        assert_eq!(sync.send(&[want(5, None, &screen, screen_marks)], 9), None);
    }
}
