//! The open page against the pages program: its blocks as last heard, the one edit in flight, the
//! edits that turn what was heard into what the page shows, and each change heard from others
//! carried over what this view has not yet seen land.
use std::collections::{BTreeMap, BTreeSet};

use pages::text::{self, transform};
use pages::{Block, BlockEdit, BlockId, Change, Event, Kind, Marked, PageId, Splice, TITLE, order};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Node {
    pub(crate) parent: Option<BlockId>,
    pub(crate) pos: Vec<u8>,
    pub(crate) kind: Kind,
    pub(crate) text: String,
    pub(crate) marks: Vec<Marked>,
    pub(crate) checked: bool,
    pub(crate) rev: u64,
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
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Tree {
    pub(crate) nodes: BTreeMap<BlockId, Node>,
}

/// A heard change that does not follow what was heard before it: the page is read again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Gap;

impl Tree {
    pub(crate) fn of(blocks: Vec<Block>) -> Self {
        let nodes = blocks
            .into_iter()
            .map(|block| (block.id, node(block)))
            .collect();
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

    pub(crate) fn hear(&mut self, change: &Change) -> Result<(), Gap> {
        match change {
            Change::Inserted(block) => {
                self.nodes
                    .entry(block.id)
                    .or_insert_with(|| node(block.clone()));
            }
            Change::Removed { block } => self.remove(*block),
            Change::Text { block, rev, edits } => {
                let Some(node) = self.fresh(*block, *rev)? else {
                    return Ok(());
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
                    return Ok(());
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
                    return Ok(());
                };
                node.parent = *parent;
                node.pos = pos.clone();
                node.rev = *rev;
            }
            Change::Kind { block, rev, kind } => {
                let Some(node) = self.fresh(*block, *rev)? else {
                    return Ok(());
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
                    return Ok(());
                };
                node.checked = *checked;
                node.rev = *rev;
            }
        }
        Ok(())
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

fn node(block: Block) -> Node {
    Node {
        parent: block.parent,
        pos: block.pos,
        kind: block.kind,
        text: block.text,
        marks: block.marks,
        checked: block.checked,
        rev: block.rev,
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

pub(crate) fn diff(heard: &Tree, wanted: &[Want]) -> (Vec<BlockEdit>, Tree) {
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
            same_parent & (prev_kept(&sim, want.id, &kept) == want.after)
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
        for (mark, on) in had
            .iter()
            .filter(|mark| !has.contains(mark))
            .map(|mark| (mark, false))
            .chain(
                has.iter()
                    .filter(|mark| !had.contains(mark))
                    .map(|mark| (mark, true)),
            )
        {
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
/// the frame it went in, once the node answered.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Flight {
    pub(crate) tag: u64,
    pub(crate) edits: Vec<BlockEdit>,
    pub(crate) frame: Option<([u8; 32], u64)>,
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
        style: pages::Style,
        on: bool,
    },
    /// A block placed, moved, removed, or made another kind: read it from the blocks heard.
    Placed(Change),
}

/// Who edited each block, and the seq of each one's last edit to it.
pub(crate) type Authors = BTreeMap<BlockId, BTreeMap<u64, u64>>;

/// The open page's sync: what was heard of it, the edit in flight, the blocks as they will
/// stand once it lands, and who edited each block.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Sync {
    pub(crate) page: PageId,
    pub(crate) seq: u64,
    pub(crate) heard: Tree,
    pub(crate) shadow: Tree,
    pub(crate) flight: Option<Flight>,
    pub(crate) authors: Authors,
}

impl Sync {
    pub(crate) fn of(page: PageId, seq: u64, heard: Tree) -> Self {
        Sync {
            page,
            seq,
            shadow: heard.clone(),
            heard,
            flight: None,
            authors: Authors::new(),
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
            frame: None,
        });
        Some(edits)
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
        for change in &event.changes {
            let by = self.authors.entry(block_of(change)).or_default();
            let last = by.entry(event.by).or_default();
            *last = (*last).max(event.seq);
        }
        let ours = self
            .flight
            .as_ref()
            .is_some_and(|flight| (flight.tag == event.tag) & (Some(event.by) == me));
        if ours {
            for change in &event.changes {
                self.heard.hear(change)?;
            }
            self.lost();
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        for change in &event.changes {
            let carried = self.carried(change, &shown);
            if let Shown::Text { block, edits } = &carried {
                shown.entry(*block).and_modify(|text| {
                    text::apply(text, edits).ok();
                });
            }
            out.push(carried);
            self.heard.hear(change)?;
            self.shadow = self.replayed();
        }
        Ok(out)
    }

    fn replayed(&self) -> Tree {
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
