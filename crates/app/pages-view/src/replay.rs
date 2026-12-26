//! This view's own edits played again over what landed meanwhile, as the pages program would take
//! them: each offset carried over the words others wrote, a removal kept off a block someone wrote
//! in, and a block of ours whose place is gone put back where it stood.
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use pages_contract::text::{self, transform};
use pages_contract::{BlockEdit, BlockId, Change, Splice, TITLE};

use crate::splices::{moved_by, splices_between};
use crate::sync::{Landed, Node, Says, Tree};

/// Where the words of a block that was joined into another now begin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Home {
    pub(crate) into: BlockId,
    pub(crate) at: u32,
}

/// What landed: how each block's words changed, the blocks written in or placed, and where the
/// words of each block that was joined went.
#[derive(Debug, Default)]
pub(crate) struct News {
    words: BTreeMap<BlockId, Vec<Splice>>,
    inserted: BTreeSet<BlockId>,
    placed: BTreeSet<BlockId>,
    pub(crate) joined: BTreeMap<BlockId, Home>,
}

fn puts_words(edits: &[Splice]) -> bool {
    edits.iter().any(|splice| !splice.insert.is_empty())
}

fn put(at: u32, insert: String) -> Splice {
    Splice {
        at,
        delete: 0,
        insert,
    }
}

fn taken(from: u32, to: u32) -> Splice {
    Splice {
        at: from,
        delete: to - from,
        insert: String::new(),
    }
}

fn cut_at(edits: Vec<Splice>, mut at: u32) -> (Vec<Splice>, Vec<Splice>) {
    let (mut before, mut past) = (Vec::new(), Vec::new());
    for splice in edits {
        let (from, to) = (splice.at, splice.at + splice.delete);
        if to > at {
            past.push(taken(from.max(at) - at, to - at));
        }
        if from < at {
            before.push(taken(from, to.min(at)));
            at -= to.min(at) - from;
        }
        match from <= at {
            true => {
                at += splice.insert.len() as u32;
                before.push(put(from, splice.insert));
            }
            false => past.push(put(from - at, splice.insert)),
        }
    }
    (before, past)
}

impl News {
    pub(crate) fn tell(&mut self, change: &Change) {
        match change {
            Change::Text { block, edits, .. } => self.tell_words(*block, edits.clone()),
            Change::Inserted(block) => {
                self.inserted.insert(block.id);
            }
            Change::Moved { block, .. } => {
                self.placed.insert(*block);
            }
            Change::Marked { .. }
            | Change::Removed { .. }
            | Change::Kind { .. }
            | Change::Checked { .. } => {}
        }
    }

    fn tell_words(&mut self, block: BlockId, edits: Vec<Splice>) {
        let is_an_edit = |splice: &Splice| (splice.delete > 0) | !splice.insert.is_empty();
        let edits = edits.into_iter().filter(is_an_edit);
        self.words.entry(block).or_default().extend(edits);
    }

    pub(crate) fn between(was: &Tree, now: &Tree) -> Self {
        let mut news = News::default();
        for (id, node) in now.nodes() {
            let Some(before) = was.nodes().get(id) else {
                news.inserted.insert(*id);
                continue;
            };
            if before.parent != node.parent {
                news.placed.insert(*id);
            }
            if Rc::ptr_eq(&before.says, &node.says) {
                continue;
            }
            let words = splices_between(&before.text, &node.text);
            if !words.is_empty() {
                news.tell_words(*id, words);
            }
        }
        for (id, node) in (was.nodes().iter()).filter(|(id, _)| !now.nodes().contains_key(id)) {
            news.joins(*id, &node.text, now);
        }
        news
    }

    /// `block` went with `words` in it: whether another block took them in, which is then their
    /// home.
    pub(crate) fn joins(&mut self, block: BlockId, words: &str, now: &Tree) -> bool {
        let home = self.taken_in_as(words, now);
        self.joined.extend(home.map(|home| (block, home)));
        home.is_some()
    }

    fn taken_in_as(&self, words: &str, now: &Tree) -> Option<Home> {
        if words.is_empty() {
            return None;
        }
        let mut standing = (self.words.iter()).filter(|(into, _)| now.nodes().contains_key(into));
        standing.find_map(|(into, splices)| {
            let put = splices.iter().position(|splice| splice.insert == words)?;
            let (splice, since) = (&splices[put], &splices[put + 1..]);
            let at = text::carry_range(splice.at, splice.at, since).0;
            Some(Home { into: *into, at })
        })
    }

    fn heard_in(&self, block: BlockId) -> &[Splice] {
        self.words.get(&block).map_or(&[], Vec::as_slice)
    }

    fn keeps(&self, going: &[BlockId]) -> bool {
        let is_written =
            |block: &BlockId| self.inserted.contains(block) || puts_words(self.heard_in(*block));
        let words = going.iter().any(is_written);
        words || (going.iter().skip(1)).any(|under| self.placed.contains(under))
    }
}

/// A block that an edit needs and someone else took out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Missing {
    /// It is put back: what its writer has just written in it is not lost
    PutBack,
    /// It stays out, with whatever was done in it: a step taken back covers nobody else's
    LeftOut,
}

/// `was` is the page the edits were made on and `now` the page they are played on, both as the
/// edits played so far leave them; the news still says how the words of `was` became those of `now`.
pub(crate) struct Replay {
    was: Tree,
    now: Tree,
    news: News,
    missing: Missing,
    made: Vec<BlockEdit>,
}

impl Replay {
    pub(crate) fn over(was: Tree, now: Tree, news: News, missing: Missing) -> Self {
        Self {
            was,
            now,
            news,
            missing,
            made: Vec::new(),
        }
    }

    /// The edits as they are made on the page now: where a block's words went, and with what had to
    /// be put back for them.
    pub(crate) fn play(&mut self, edits: Vec<BlockEdit>) -> Vec<BlockEdit> {
        for edit in edits {
            self.step(edit);
        }
        std::mem::take(&mut self.made)
    }

    pub(crate) fn landed(self) -> Landed {
        Landed {
            stands: self.now,
            edits: self.news.words,
            joined: self.news.joined,
        }
    }

    fn make(&mut self, edit: BlockEdit) -> bool {
        let is_made = self.now.edit(&edit);
        if is_made {
            self.made.push(edit);
        }
        is_made
    }

    fn step(&mut self, edit: BlockEdit) {
        match edit {
            BlockEdit::EditText { block, rev, edits } => {
                if !self.stands(block) & puts_words(&edits) {
                    self.bring_back(block);
                }
                let landed = self.news.words.remove(&block).unwrap_or_default();
                let (carried, landed) = transform(&edits, &landed);
                self.news.words.insert(block, landed);
                self.write(block, carried);
                self.was.edit(&BlockEdit::EditText { block, rev, edits });
            }
            BlockEdit::Mark {
                block,
                rev,
                start,
                end,
                style,
                on,
            } => {
                let carried = text::carry_range(start, end, self.heard_in(block));
                let marked = |block, (start, end)| BlockEdit::Mark {
                    block,
                    rev,
                    start,
                    end,
                    style: style.clone(),
                    on,
                };
                let there = match self.home(block) {
                    Some(Home { into, at }) => marked(into, (carried.0 + at, carried.1 + at)),
                    None => marked(block, carried),
                };
                self.make(there);
                self.was.edit(&marked(block, (start, end)));
            }
            BlockEdit::Insert { block, parent, .. } => {
                self.hold(parent);
                self.was.edit(&edit);
                self.put(block);
            }
            BlockEdit::Split {
                block,
                rev,
                at,
                new,
                parent,
                ref kind,
                ..
            } => {
                self.hold(parent);
                let carried = text::carry_range(at, at, self.heard_in(block)).0;
                let past = self.landed_length(block) - carried;
                self.was.edit(&edit);
                let home = self.home(block);
                let (into, cut) =
                    home.map_or((block, carried), |home| (home.into, home.at + carried));
                let end = self.length(into);
                let spot = self.spot(new);
                let after =
                    Some(into).filter(|into| home.is_some() && self.is_under(*into, spot.0));
                let is_put = self.make(BlockEdit::Split {
                    block: into,
                    rev,
                    at: cut,
                    new,
                    parent: spot.0,
                    after: after.or(spot.1),
                    kind: kind.clone(),
                });
                let landed = self.news.words.remove(&block).unwrap_or_default();
                let (kept, moved) = cut_at(landed, at);
                self.news.words.insert(block, kept);
                self.news.words.insert(new, moved);
                match is_put {
                    true => self.cut_homes(into, cut, new),
                    false if self.stays_out(into) => {}
                    false => self.put(new),
                }
                if is_put & home.is_some() {
                    self.news.tell_words(into, vec![taken(cut, end)]);
                    let more = self.words_past(new, past);
                    self.news.tell_words(new, vec![put(past, more)]);
                }
            }
            BlockEdit::Join { block, into } => {
                let gone = self
                    .was
                    .nodes()
                    .get(&block)
                    .map_or(0, |node| words_in(node));
                if self.stands(block) & !self.stands(into) {
                    self.bring_back(into);
                }
                let end = self.landed_length(into);
                let home = self.home(into);
                let target = home.map_or(into, |home| home.into);
                let from = self.length(target);
                let more = home.map(|home| self.words_past(target, home.at + end));
                let more = more.unwrap_or_default();
                let joining = self.words_past(block, 0);
                let is_joined = self.make(BlockEdit::Join {
                    block,
                    into: target,
                });
                let landed = self.news.words.remove(&block).unwrap_or_default();
                let landed = match is_joined {
                    true => {
                        let past = end + more.len() as u32;
                        [vec![put(end, more)], moved_by(&landed, past)].concat()
                    }
                    false => vec![taken(end, end + gone)],
                };
                self.news.tell_words(into, landed);
                if is_joined {
                    for (homed, home) in self.homes_in(block) {
                        let at = from + home.at;
                        self.news.joined.insert(homed, Home { into: target, at });
                    }
                }
                if is_joined & home.is_some() {
                    self.news.tell_words(target, vec![put(from, joining)]);
                }
                self.was.edit(&edit);
            }
            BlockEdit::Move { block, parent, .. } => {
                if self.stands(block) {
                    self.hold(parent);
                }
                self.was.edit(&edit);
                let (parent, after) = self.spot(block);
                self.make(BlockEdit::Move {
                    block,
                    parent,
                    after,
                });
            }
            BlockEdit::RemoveAsRead { block, .. } => {
                self.was.edit(&edit);
                let is_kept =
                    self.stands(block) && self.news.keeps(&self.now.with_everything_under(block));
                if !is_kept {
                    self.make(edit);
                }
            }
            BlockEdit::Remove { .. } | BlockEdit::SetKind { .. } | BlockEdit::SetChecked { .. } => {
                self.was.edit(&edit);
                self.make(edit);
            }
        }
    }

    fn stands(&self, block: BlockId) -> bool {
        self.now.nodes().contains_key(&block)
    }

    fn home(&self, block: BlockId) -> Option<Home> {
        let home = self.news.joined.get(&block).copied();
        home.filter(|home| !self.stands(block) & self.stands(home.into))
    }

    fn heard_in(&self, block: BlockId) -> &[Splice] {
        self.news.heard_in(block)
    }

    fn length(&self, block: BlockId) -> u32 {
        self.now
            .nodes()
            .get(&block)
            .map_or(0, |node| words_in(node))
    }

    fn landed_length(&self, block: BlockId) -> u32 {
        let Some(node) = self.was.nodes().get(&block) else {
            return 0;
        };
        let landed = self.heard_in(block).iter();
        landed.fold(words_in(node), |length, splice| {
            length - splice.delete + splice.insert.len() as u32
        })
    }

    fn words_past(&self, block: BlockId, at: u32) -> String {
        let words = self.now.nodes().get(&block).map(|node| node.text.as_str());
        let past = words.and_then(|words| words.get(at as usize..));
        past.unwrap_or_default().to_owned()
    }

    fn homes_in(&self, into: BlockId) -> Vec<(BlockId, Home)> {
        let homes = self.news.joined.iter().map(|(block, home)| (*block, *home));
        homes.filter(|(_, home)| home.into == into).collect()
    }

    /// `into` was cut at `cut`: the words of a block it had taken in are now in `new` if they began
    /// past the cut, and those a cut fell among are followed up to it.
    fn cut_homes(&mut self, into: BlockId, cut: u32, new: BlockId) {
        for (block, home) in self.homes_in(into) {
            if home.at >= cut {
                let at = home.at - cut;
                self.news.joined.insert(block, Home { into: new, at });
                continue;
            }
            let end = home.at + self.landed_length(block);
            if cut < end {
                let past = taken(cut - home.at, end - home.at);
                self.news.tell_words(block, vec![past]);
            }
        }
    }

    /// `edits` in `into` were made in the words of `block`: the words of every other block it had
    /// taken in move by them, or have them among their own.
    fn shift_homes(&mut self, into: BlockId, edits: &[Splice], block: BlockId) {
        let homes = self.homes_in(into).into_iter();
        for (other, Home { mut at, .. }) in homes.filter(|(other, _)| *other != block) {
            let mut length = self.landed_length(other);
            let mut among = Vec::new();
            for splice in edits {
                let end = splice.at + splice.delete;
                let (from, to) = (splice.at.max(at), end.min(at + length));
                if from < to {
                    among.push(taken(from - at, to - at));
                    length -= to - from;
                }
                at -= at.min(end).saturating_sub(splice.at);
                let put_in = splice.insert.len() as u32;
                match splice.at {
                    before if before <= at => at += put_in,
                    inside if inside < at + length => {
                        among.push(put(inside - at, splice.insert.clone()));
                        length += put_in;
                    }
                    _ => {}
                }
            }
            self.news.tell_words(other, among);
            self.news.joined.insert(other, Home { into, at });
        }
    }

    fn write(&mut self, block: BlockId, edits: Vec<Splice>) {
        let home = self.home(block);
        let (into, edits) = match home {
            Some(Home { into, at }) => (into, moved_by(&edits, at)),
            None => (block, edits),
        };
        self.shift_homes(into, &edits, block);
        self.make(BlockEdit::EditText {
            block: into,
            rev: 0,
            edits: edits.clone(),
        });
        if home.is_some() {
            self.news.tell_words(into, edits);
        }
    }

    fn is_under(&self, block: BlockId, parent: Option<BlockId>) -> bool {
        let node = self.now.nodes().get(&block).filter(|_| block != TITLE);
        node.is_some_and(|node| node.parent == parent)
    }

    fn spot(&self, block: BlockId) -> (Option<BlockId>, Option<BlockId>) {
        let was = self.was.nodes().get(&block).and_then(|node| node.parent);
        let parent = was.map(|parent| self.home(parent).map_or(parent, |home| home.into));
        let parent = parent.filter(|parent| *parent != TITLE);
        let siblings = self.was.children(was);
        let at = siblings.iter().position(|each| *each == block);
        let mut above = siblings[..at.unwrap_or(siblings.len())].iter().rev();
        let after = above.find(|each| self.is_under(**each, parent));
        (parent, after.copied())
    }

    fn put(&mut self, block: BlockId) {
        let Some(node) = self.was.nodes().get(&block) else {
            return;
        };
        let mut says = Says::clone(&node.says);
        let landed = self.heard_in(block);
        if text::apply(&mut says.text, landed).is_ok() {
            text::carry_marks(&mut says.marks, landed);
        }
        let (parent, after) = self.spot(block);
        let is_put = self.make(BlockEdit::Insert {
            block,
            parent,
            after,
            kind: says.kind,
            text: says.text,
            marks: says.marks,
        });
        if is_put & says.checked {
            let checked = true;
            self.make(BlockEdit::SetChecked { block, checked });
        }
    }

    fn hold(&mut self, parent: Option<BlockId>) {
        if let Some(parent) = parent.filter(|parent| !self.stands(*parent)) {
            self.bring_back(parent);
        }
    }

    fn stays_out(&self, block: BlockId) -> bool {
        (self.missing == Missing::LeftOut) & !self.stands(block)
    }

    fn bring_back(&mut self, block: BlockId) {
        if self.home(block).is_some() | self.stays_out(block) {
            return;
        }
        let mut whole = block;
        while let Some(parent) = self.was.nodes().get(&whole).and_then(|node| node.parent) {
            if self.stands(parent) {
                break;
            }
            whole = parent;
        }
        for gone in self.was.with_everything_under(whole) {
            self.put(gone);
        }
    }
}

fn words_in(node: &Node) -> u32 {
    node.text.len() as u32
}
