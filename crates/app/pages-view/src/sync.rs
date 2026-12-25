//! The open page against the pages program: its blocks as last heard, the one edit in flight and the
//! edits that turn what was heard into what the page shows, played again over whatever lands
//! (`crate::replay`).
use std::collections::{BTreeMap, BTreeSet};

use borsh::{BorshDeserialize, BorshSerialize};
use pages_contract::text;
use pages_contract::{
    BlockEdit, BlockId, Change, Event, KEPT_FOR_THE_FRAME_ANCHOR_WINDOW, Kind, Marked, PageBlock,
    PageId, Splice, Style, TITLE, order,
};

use crate::block::Shape;
use crate::replay::{Home, News, Replay};
use crate::splices::splices_between;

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

    pub(crate) fn families(&self) -> BTreeMap<Option<BlockId>, Vec<BlockId>> {
        let mut families: BTreeMap<Option<BlockId>, Vec<(&Vec<u8>, BlockId)>> = BTreeMap::new();
        for (id, node) in self.nodes.iter().filter(|(id, _)| **id != TITLE) {
            let family = families.entry(node.parent).or_default();
            family.push((&node.pos, *id));
        }
        let ordered = families.into_iter().map(|(parent, mut family)| {
            family.sort();
            (parent, family.into_iter().map(|(_, id)| id).collect())
        });
        ordered.collect()
    }

    pub(crate) fn with_everything_under(&self, block: BlockId) -> Vec<BlockId> {
        let mut found = vec![block];
        let mut at = 0;
        while let Some(id) = found.get(at).copied() {
            found.extend(self.children(Some(id)));
            at += 1;
        }
        found
    }

    fn says_what(&self, other: &Tree) -> bool {
        let same_blocks = self.nodes.keys().eq(other.nodes.keys());
        same_blocks
            && (self.nodes.values().zip(other.nodes.values()))
                .all(|(ours, theirs)| ours.says(theirs) & (ours.pos == theirs.pos))
    }

    pub(crate) fn links_to(&self, url: &str) -> bool {
        let mut marks = self.nodes.values().flat_map(|node| &node.marks);
        marks.any(|mark| matches!(&mark.style, Style::Link(to) if to == url))
    }

    pub(crate) fn place(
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

    /// The block `change` takes away and its last words.
    fn taken_away_by(&self, change: &Change) -> Option<(BlockId, String)> {
        let Change::Removed { block } = change else {
            return None;
        };
        let node = self.nodes.get(block)?;
        Some((*block, node.text.clone()))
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
            BlockEdit::Remove { block } | BlockEdit::RemoveAsRead { block, .. } => {
                let stands = self.nodes.contains_key(block);
                self.remove(*block);
                stands
            }
            BlockEdit::Split {
                block,
                at,
                new,
                parent,
                after,
                kind,
                ..
            } => {
                let parent_stands = parent.is_none_or(|parent| self.nodes.contains_key(&parent));
                let taken = self.nodes.contains_key(new);
                let fits =
                    (self.nodes.get(block)).is_some_and(|node| text::fits(&node.text, *at).is_ok());
                if taken | !parent_stands | !fits {
                    return false;
                }
                let Some(pos) = self.place(*parent, *after, None) else {
                    return false;
                };
                let mut moved = None;
                self.revised(*block, |node| {
                    moved = Some(text::cut(&mut node.text, &mut node.marks, *at));
                    true
                });
                let (text, marks) = moved.unwrap_or_default();
                let node = Node {
                    parent: *parent,
                    pos,
                    kind: kind.clone(),
                    text,
                    marks,
                    checked: false,
                    rev: 0,
                    by: None,
                };
                self.nodes.insert(*new, node);
                true
            }
            BlockEdit::Join { block, into } => {
                let into_itself = self.inside(*block, Some(*into));
                let Some(gone) = self.nodes.get(block).filter(|_| !into_itself).cloned() else {
                    return false;
                };
                let joined = self.revised(*into, |node| {
                    text::join(&mut node.text, &mut node.marks, &gone.text, &gone.marks);
                    true
                });
                if !joined {
                    return false;
                }
                let mut last = self.children(Some(*into)).last().copied();
                for child in self.children(Some(*block)) {
                    self.edit(&BlockEdit::Move {
                        block: child,
                        parent: Some(*into).filter(|into| *into != TITLE),
                        after: last,
                    });
                    last = Some(child);
                }
                self.nodes.remove(block);
                true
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

fn shared_start(one: &str, other: &str) -> usize {
    let mut shared = (one.bytes().zip(other.bytes()))
        .take_while(|(a, b)| a == b)
        .count();
    while !(one.is_char_boundary(shared) & other.is_char_boundary(shared)) {
        shared -= 1;
    }
    shared
}

fn shared_end(one: &str, other: &str) -> usize {
    let mut shared = (one.bytes().rev().zip(other.bytes().rev()))
        .take_while(|(a, b)| a == b)
        .count();
    while !(one.is_char_boundary(one.len() - shared) & other.is_char_boundary(other.len() - shared))
    {
        shared -= 1;
    }
    shared
}

pub(crate) fn splice_between(old: &str, new: &str) -> Option<Splice> {
    if old == new {
        return None;
    }
    let start = shared_start(old, new);
    let end = shared_end(&old[start..], &new[start..]);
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

/// The longest run of `row` whose keys rise, the last of it first.
pub(crate) fn longest_rising<Key: Ord, Item: Copy>(row: &[(Key, Item)]) -> Vec<Item> {
    let mut ends: Vec<usize> = Vec::new();
    let mut before = Vec::with_capacity(row.len());
    for (at, (key, _)) in row.iter().enumerate() {
        let length = ends.partition_point(|end| row[*end].0 < *key);
        before.push(length.checked_sub(1).map(|shorter| ends[shorter]));
        match ends.get_mut(length) {
            Some(end) => *end = at,
            None => ends.push(at),
        }
    }
    let run = std::iter::successors(ends.last().copied(), |at| before[*at]);
    run.map(|at| row[at].1).collect()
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

/// Every edit that turns `base` into the page wanted, each made on the page the ones before it leave.
pub(crate) fn unsent(base: &Tree, wanted: &[Want], seq: u64) -> Vec<BlockEdit> {
    let (mut edits, mut reached) = diff(base, wanted, seq);
    loop {
        let (more, further) = diff(&reached, wanted, seq);
        if more.is_empty() {
            return edits;
        }
        edits.extend(more);
        reached = further;
    }
}

pub(crate) fn diff(heard: &Tree, wanted: &[Want], seq: u64) -> (Vec<BlockEdit>, Tree) {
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
        push(&mut sim, BlockEdit::RemoveAsRead { block, seq });
    }
    for want in wanted {
        let Some(before) = heard.nodes.get(&want.id) else {
            continue;
        };
        let Some(now) = sim.nodes.get(&want.id).cloned() else {
            continue;
        };
        let rev = before.rev;
        if (now.kind != want.kind) & (want.id != TITLE) {
            let unmarked = tidy(&now.marks).into_iter();
            for mark in unmarked.filter(|_| !want.kind.has_inline()) {
                let cut = BlockEdit::Mark {
                    block: want.id,
                    rev,
                    start: mark.start,
                    end: mark.end,
                    style: mark.style,
                    on: false,
                };
                push(&mut sim, cut);
            }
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
        let edits = splices_between(&now.text, &want.text);
        if !edits.is_empty() {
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
        if !want.kind.has_inline() {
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

fn edited(edit: &BlockEdit) -> Vec<BlockId> {
    match edit {
        BlockEdit::Insert { block, .. }
        | BlockEdit::EditText { block, .. }
        | BlockEdit::Mark { block, .. }
        | BlockEdit::Move { block, .. }
        | BlockEdit::Remove { block }
        | BlockEdit::RemoveAsRead { block, .. }
        | BlockEdit::SetKind { block, .. }
        | BlockEdit::SetChecked { block, .. } => vec![*block],
        BlockEdit::Split { block, new, .. } => vec![*block, *new],
        BlockEdit::Join { block, into } => vec![*block, *into],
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

/// The page as it is to be drawn once something landed, the edits that take each block's words there
/// from what was drawn, and where the words of each block someone joined into another went.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Landed {
    pub(crate) stands: Tree,
    pub(crate) edits: BTreeMap<BlockId, Vec<Splice>>,
    pub(crate) joined: BTreeMap<BlockId, Home>,
}

impl Landed {
    /// This, and then `next` over the page it left.
    fn then(mut self, next: Landed) -> Landed {
        for home in self.joined.values_mut() {
            let edits = next.edits.get(&home.into).map_or(&[][..], Vec::as_slice);
            let at = text::carry_range(home.at, home.at, edits).0;
            let further = next.joined.get(&home.into);
            let (into, before) = further.map_or((home.into, 0), |home| (home.into, home.at));
            *home = Home {
                into,
                at: before + at,
            };
        }
        self.joined.extend(next.joined);
        for (block, edits) in next.edits {
            self.edits.entry(block).or_default().extend(edits);
        }
        Landed {
            stands: next.stands,
            ..self
        }
    }
}

/// This view's own edits and the page they were made on, while what someone else did is played
/// under them: up to each block joined into another at a time, so words that went from block to
/// block are followed all the way.
struct Hearing {
    was: Tree,
    edits: [Vec<BlockEdit>; 3],
    landed: Option<Landed>,
}

impl Hearing {
    fn play(&mut self, news: News, now: &Tree) {
        let was = std::mem::replace(&mut self.was, now.clone());
        let mut replay = Replay::over(was, now.clone(), news);
        let edits = std::mem::take(&mut self.edits);
        self.edits = edits.map(|edits| replay.play(edits));
        let next = replay.landed();
        self.landed = Some(match self.landed.take() {
            Some(landed) => landed.then(next),
            None => next,
        });
    }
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
    #[borsh(skip)]
    pub(crate) acts: Option<Acts>,
}

/// What was cut and joined here and is in no flight yet, each with what was written before it, and
/// the page as they leave it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Acts {
    edits: Vec<BlockEdit>,
    leave: Tree,
}

fn is_an_act(edit: &BlockEdit) -> bool {
    matches!(edit, BlockEdit::Split { .. } | BlockEdit::Join { .. })
}

impl Acts {
    fn over(page: &Tree, mut edits: Vec<BlockEdit>) -> Option<Acts> {
        let last = edits.iter().rposition(is_an_act)?;
        edits.truncate(last + 1);
        let mut leave = page.clone();
        edits.retain(|edit| leave.edit(edit));
        Some(Acts { edits, leave })
    }
}

/// The blocks an op changes the words of: a place in one is told only in the words heard, so what
/// comes after in the same block waits for the next op.
#[derive(Default)]
struct Written(BTreeSet<BlockId>);

impl Written {
    fn takes(&mut self, edit: &BlockEdit) -> bool {
        let (placed_in, writes) = match edit {
            BlockEdit::EditText { block, .. } => (Some(*block), vec![*block]),
            BlockEdit::Mark { block, .. } => (Some(*block), Vec::new()),
            BlockEdit::Split { block, new, .. } => (Some(*block), vec![*block, *new]),
            BlockEdit::Join { into, .. } => (None, vec![*into]),
            BlockEdit::Insert { block, .. } => (None, vec![*block]),
            BlockEdit::Move { .. }
            | BlockEdit::Remove { .. }
            | BlockEdit::RemoveAsRead { .. }
            | BlockEdit::SetKind { .. }
            | BlockEdit::SetChecked { .. } => (None, Vec::new()),
        };
        let is_as_heard = placed_in.is_none_or(|block| !self.0.contains(&block));
        if is_as_heard {
            self.0.extend(writes);
        }
        is_as_heard
    }
}

impl Sync {
    pub(crate) fn of(page: PageId, seq: u64, heard: Tree) -> Self {
        Sync {
            page,
            seq,
            shadow: heard.clone(),
            heard,
            flight: None,
            acts: None,
        }
    }

    /// The page as the edit in flight and the acts after it leave it.
    pub(crate) fn acted(&self) -> &Tree {
        self.acts.as_ref().map_or(&self.shadow, |acts| &acts.leave)
    }

    pub(crate) fn acts(&self) -> Vec<BlockEdit> {
        let acts = self.acts.iter().flat_map(|acts| &acts.edits);
        acts.cloned().collect()
    }

    pub(crate) fn take_up(&mut self, acts: Vec<BlockEdit>) {
        self.shadow = self.replayed();
        self.acts = Acts::over(&self.shadow, acts);
    }

    /// `act` was made of a block of the page, which showed `wanted` until then. A block nobody but
    /// this view holds is cut and joined in what it is sent as.
    pub(crate) fn act(&mut self, wanted: &[Want], act: BlockEdit) {
        let (BlockEdit::Split { block, .. } | BlockEdit::Join { block, .. }) = &act else {
            return;
        };
        if !self.acted().nodes.contains_key(block) {
            return;
        }
        let mut edits = self.acts();
        edits.extend(unsent(self.acted(), wanted, self.seq));
        edits.push(act);
        self.acts = Acts::over(&self.shadow, edits);
    }

    fn as_heard(&self, mut edit: BlockEdit) -> BlockEdit {
        let heard = |block: BlockId| self.heard.nodes.get(&block).map_or(0, |node| node.rev);
        match &mut edit {
            BlockEdit::EditText { block, rev, .. }
            | BlockEdit::Mark { block, rev, .. }
            | BlockEdit::Split { block, rev, .. } => *rev = heard(*block),
            BlockEdit::RemoveAsRead { seq, .. } => *seq = self.seq,
            BlockEdit::Insert { .. }
            | BlockEdit::Join { .. }
            | BlockEdit::Move { .. }
            | BlockEdit::Remove { .. }
            | BlockEdit::SetKind { .. }
            | BlockEdit::SetChecked { .. } => {}
        }
        edit
    }

    pub(crate) fn send(&mut self, wanted: &[Want], tag: u64) -> Option<Vec<BlockEdit>> {
        if self.flight.is_some() {
            return None;
        }
        let typed = diff(self.acted(), wanted, self.seq).0;
        let mut written = Written::default();
        let mut edits = self.acts();
        let fits = edits.iter().take_while(|edit| written.takes(edit)).count();
        let later = edits.split_off(fits);
        if later.is_empty() {
            edits.extend(typed.into_iter().take_while(|edit| written.takes(edit)));
        }
        if edits.is_empty() {
            return None;
        }
        let edits: Vec<BlockEdit> = edits.into_iter().map(|edit| self.as_heard(edit)).collect();
        self.flight = Some(Flight {
            tag,
            edits: edits.clone(),
            teller: Teller::Submit,
            unheard: false,
        });
        self.take_up(later);
        Some(edits)
    }

    pub(crate) fn flown(&self) -> Option<u64> {
        self.flight.as_ref().map(|flight| flight.tag)
    }

    /// The blocks the edit in flight writes.
    pub(crate) fn flown_over(&self) -> BTreeSet<BlockId> {
        let edits = self.flight.iter().flat_map(|flight| &flight.edits);
        edits.flat_map(edited).collect()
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
        let touched: BTreeSet<BlockId> = flight.edits.iter().flat_map(edited).collect();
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

    /// The edit in flight will not land: what it cut and joined is to be done again.
    pub(crate) fn lost(&mut self) {
        let flown = self.flight.take().map(|flight| flight.edits);
        let mut edits = flown.unwrap_or_default();
        edits.extend(self.acts());
        self.take_up(edits);
    }

    /// Nothing done here is done again: what the page shows is sent as words written anew.
    pub(crate) fn start_over(&mut self) {
        self.flight = None;
        self.take_up(Vec::new());
    }

    pub(crate) fn hear(
        &mut self,
        event: &Event,
        me: Option<u64>,
        wanted: &[Want],
    ) -> Result<Option<Landed>, Gap> {
        self.seq = event.seq;
        let is_ours = (self.flight.as_ref())
            .is_some_and(|flight| (flight.tag == event.tag) & (Some(event.by) == me));
        if is_ours {
            for change in &event.changes {
                self.heard.hear(change)?;
            }
            return Ok(self.settle(wanted));
        }
        let typed = unsent(self.acted(), wanted, self.seq);
        let flown = self.flight.as_ref().map(|flight| flight.edits.clone());
        let mut hearing = Hearing {
            was: self.heard.clone(),
            edits: [flown.unwrap_or_default(), self.acts(), typed],
            landed: None,
        };
        let mut news: Option<News> = None;
        for change in &event.changes {
            let gone = self.heard.taken_away_by(change);
            if !self.heard.hear(change)? {
                continue;
            }
            let mut told = news.take().unwrap_or_default();
            told.tell(change);
            let is_a_join =
                gone.is_some_and(|(block, words)| told.joins(block, &words, &self.heard));
            match is_a_join {
                true => hearing.play(told, &self.heard),
                false => news = Some(told),
            }
        }
        if let Some(news) = news {
            hearing.play(news, &self.heard);
        }
        let landed = hearing.landed;
        if landed.is_none() {
            return Ok(None);
        }
        let [flown, acts, _] = hearing.edits;
        if let Some(flight) = &mut self.flight {
            flight.edits = flown;
        }
        self.take_up(acts);
        Ok(landed)
    }

    pub(crate) fn read_again(&mut self, whole: Sync, wanted: &[Want]) -> Option<Landed> {
        self.seq = whole.seq;
        self.heard = whole.heard;
        self.settle(wanted)
    }

    fn settle(&mut self, wanted: &[Want]) -> Option<Landed> {
        self.flight = None;
        let expected = std::mem::replace(&mut self.shadow, self.heard.clone());
        if expected.says_what(&self.heard) {
            return None;
        }
        let acted = self.acts.as_ref().map_or(&expected, |acts| &acts.leave);
        let typed = unsent(acted, wanted, self.seq);
        let news = News::between(&expected, &self.heard);
        let mut replay = Replay::over(expected, self.heard.clone(), news);
        let acts = replay.play(self.acts());
        self.take_up(acts);
        replay.play(typed);
        Some(replay.landed())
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
        let (edits, sent) = diff(&heard, &wanted, 0);
        let again = diff(&sent, &wanted, 0).0;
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

    fn line(id: BlockId, after: Option<BlockId>, text: &str) -> Want {
        want(id, after, text, Vec::new())
    }

    fn two_lines() -> Sync {
        let line = |id, text, pos| block(id, text, Vec::new(), 3, pos);
        let blocks = vec![line(5, "one ", 1), line(6, "two three", 2)];
        Sync::of(1, 4, Tree::of(blocks))
    }

    fn cut(block: BlockId, at: u32, new: BlockId) -> BlockEdit {
        BlockEdit::Split {
            block,
            rev: 0,
            at,
            new,
            parent: None,
            after: Some(block),
            kind: Kind::Paragraph,
        }
    }

    fn cut_as_heard(block: BlockId, at: u32, new: BlockId, heard: u64) -> BlockEdit {
        let mut edit = cut(block, at, new);
        if let BlockEdit::Split { rev, .. } = &mut edit {
            *rev = heard;
        }
        edit
    }

    fn write(block: BlockId, rev: u64, splice: Splice) -> BlockEdit {
        let edits = vec![splice];
        BlockEdit::EditText { block, rev, edits }
    }

    #[test]
    fn a_cut_and_a_join_are_sent_as_pressed_and_what_was_typed_after_them_goes_next() {
        let mut sync = two_lines();
        let before = [line(5, None, "one "), line(6, Some(5), "two three")];
        sync.act(&before, cut(6, 4, 9));
        let after_the_cut = [
            line(5, None, "one "),
            line(6, Some(5), "two "),
            line(9, Some(6), "three"),
        ];
        let join = BlockEdit::Join { block: 6, into: 5 };
        sync.act(&after_the_cut, join.clone());
        let screen = [line(5, None, "one two !"), line(9, Some(5), "three")];
        let sent = sync.send(&screen, 7);
        assert_eq!(sent, Some(vec![cut_as_heard(6, 4, 9, 3), join]));
        assert_eq!(sync.acts(), [], "both are on their way");
        let gone = |text: &str| Splice {
            at: 4,
            delete: text.len() as u32,
            insert: String::new(),
        };
        let landed = event(
            5,
            1,
            7,
            vec![
                typed(6, 4, vec![gone("three")]),
                Change::Inserted(block(9, "three", Vec::new(), 0, 3)),
                typed(5, 4, vec![put(4, "two ")]),
                Change::Removed { block: 6 },
            ],
        );
        let landed = sync.hear(&landed, Some(1), &screen).expect("it follows");
        let typed = |landed: Landed| landed.stands.nodes[&5].text.clone();
        assert_eq!(landed.map_or("one two !".to_owned(), typed), "one two !");
        let rest = write(5, 4, put(8, "!"));
        assert_eq!(sync.send(&screen, 8), Some(vec![rest]));
    }

    #[test]
    fn a_cut_of_words_no_one_heard_yet_waits_until_they_land() {
        let mut sync = two_lines();
        let typed_first = [line(5, None, "one "), line(6, Some(5), "two new three")];
        sync.act(&typed_first, cut(6, 4, 9));
        let screen = [
            line(5, None, "one "),
            line(6, Some(5), "two "),
            line(9, Some(6), "new three"),
        ];
        let words = write(6, 3, put(4, "new "));
        assert_eq!(sync.send(&screen, 7), Some(vec![words]));
        assert_eq!(sync.acts(), [cut(6, 4, 9)]);
        let event = event(5, 1, 7, vec![typed(6, 4, vec![put(4, "new ")])]);
        assert_eq!(sync.hear(&event, Some(1), &screen), Ok(None));
        let sent = sync.send(&screen, 8);
        assert_eq!(sent, Some(vec![cut_as_heard(6, 4, 9, 4)]));
    }

    #[test]
    fn a_cut_whose_edit_was_lost_is_sent_again_where_the_words_now_are() {
        let mut sync = two_lines();
        let before = [line(5, None, "one "), line(6, Some(5), "two three")];
        sync.act(&before, cut(6, 4, 9));
        let screen = [
            line(5, None, "one "),
            line(6, Some(5), "two "),
            line(9, Some(6), "three"),
        ];
        assert!(sync.send(&screen, 7).is_some());
        sync.lost();
        let theirs = event(5, 2, 1, vec![typed(6, 4, vec![put(0, "a ")])]);
        let landed = sync.hear(&theirs, Some(1), &screen).expect("it follows");
        let shown = landed.expect("it is new").stands;
        assert_eq!(shown.nodes[&6].text, "a two ");
        assert_eq!(shown.nodes[&9].text, "three");
        let screen = [
            line(5, None, "one "),
            line(6, Some(5), "a two "),
            line(9, Some(6), "three"),
        ];
        let sent = sync.send(&screen, 8);
        assert_eq!(sent, Some(vec![cut_as_heard(6, 6, 9, 4)]));
    }

    #[test]
    fn a_block_only_this_view_holds_is_cut_in_what_it_is_sent_as() {
        let mut sync = two_lines();
        let before = [
            line(5, None, "one "),
            line(8, Some(5), "a b"),
            line(6, Some(8), "two three"),
        ];
        sync.act(&before, cut(8, 2, 9));
        assert_eq!(sync.acts(), []);
        let screen = [
            line(5, None, "one "),
            line(8, Some(5), "a "),
            line(9, Some(8), "b"),
            line(6, Some(9), "two three"),
        ];
        let new = |block, after, text: &str| BlockEdit::Insert {
            block,
            parent: None,
            after: Some(after),
            kind: Kind::Paragraph,
            text: text.into(),
            marks: Vec::new(),
        };
        let both = vec![new(8, 5, "a "), new(9, 8, "b")];
        assert_eq!(sync.send(&screen, 7), Some(both));
    }

    #[test]
    fn a_removal_names_all_that_was_read() {
        let mut sync = two_lines();
        let removed = [line(5, None, "one ")];
        let gone = BlockEdit::RemoveAsRead { block: 6, seq: 4 };
        assert_eq!(sync.send(&removed, 7), Some(vec![gone]));
    }

    #[test]
    fn an_edit_the_open_read_already_holds_is_not_shown_again_and_the_next_one_is() {
        let inserted = block(6, "new", Vec::new(), 0, 2);
        let blocks = vec![block(5, "A hello", Vec::new(), 2, 1), inserted.clone()];
        let mut sync = Sync::of(1, 0, Tree::of(blocks));
        let screen = [
            want(5, None, "A hello", Vec::new()),
            want(6, Some(5), "new", Vec::new()),
        ];
        let replayed = event(
            1,
            2,
            9,
            vec![Change::Inserted(inserted), typed(5, 2, vec![put(0, "A ")])],
        );
        assert_eq!(sync.hear(&replayed, Some(1), &screen), Ok(None));
        assert_eq!(sync.send(&screen, 7), None);
        let next = event(2, 2, 10, vec![typed(5, 3, vec![put(7, "!")])]);
        let landed = sync.hear(&next, Some(1), &screen);
        let landed = landed.expect("it follows").expect("it is new");
        assert_eq!(landed.edits, BTreeMap::from([(5, vec![put(7, "!")])]));
        assert_eq!(landed.stands.nodes[&5].text, "A hello!");
        assert_eq!(sync.heard.nodes[&5].text, "A hello!");
    }

    #[test]
    fn our_typing_the_program_kept_off_a_mention_shows_as_it_landed_and_is_not_sent_back() {
        let mention = Marked {
            start: 3,
            end: 7,
            style: Style::Mention("<@15>".into()),
        };
        let before = block(5, "hi @ann", Vec::new(), 1, 1);
        let mut sync = Sync::of(1, 0, Tree::of(vec![before]));
        let screen = [line(5, None, "hi @an!n")];
        let sent = sync.send(&screen, 7);
        let typed_inside = BlockEdit::EditText {
            block: 5,
            rev: 1,
            edits: vec![put(6, "!")],
        };
        assert_eq!(sent, Some(vec![typed_inside]));
        let named = Change::Marked {
            block: 5,
            rev: 2,
            start: mention.start,
            end: mention.end,
            style: mention.style.clone(),
            on: true,
        };
        let named = sync.hear(&event(1, 2, 9, vec![named]), Some(1), &screen);
        let shown = named.expect("it follows").expect("it is new").stands.nodes[&5].clone();
        assert_eq!((shown.text.as_str(), shown.marks), ("hi @an!n", Vec::new()));
        let screen = [line(5, None, "hi @an!n?")];
        let echo = event(2, 1, 7, vec![typed(5, 3, vec![put(7, "!")])]);
        let landed = sync.hear(&echo, Some(1), &screen);
        let landed = landed.expect("the echo follows what was heard");
        let shown = landed.expect("it landed elsewhere").stands.nodes[&5].clone();
        assert_eq!(shown.text, "hi @ann!?");
        assert_eq!(tidy(&shown.marks), [mention]);
        let screen = [want(5, None, &shown.text, shown.marks)];
        let only_the_unsent = BlockEdit::EditText {
            block: 5,
            rev: 3,
            edits: vec![put(8, "?")],
        };
        assert_eq!(sync.send(&screen, 8), Some(vec![only_the_unsent]));
        let landed = event(3, 1, 8, vec![typed(5, 4, vec![put(8, "?")])]);
        assert_eq!(sync.hear(&landed, Some(1), &screen), Ok(None));
        assert_eq!(sync.send(&screen, 9), None);
    }
}
