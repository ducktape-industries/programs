//! What this writer did to the open page, step by step, and how a step is taken back or made again
//! over whatever others wrote since (README, "Taking back what was done"). A field's own undo holds
//! what was typed in it last; every other step, and each one the field let go of, is held here.
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use pages_contract::text::{self, transform};
use pages_contract::{BlockEdit, BlockId, Splice};
use view::TextField;
use view::wire::{ChangedBy, Edit, TextChange, WidgetCommand, changed_span};

use super::{Doc, Drawn, answering, grid};
use crate::block::Shape;
use crate::blocks::{self, InHand};
use crate::find::Place;
use crate::hand;
use crate::replay::{Missing, News, Replay};
use crate::splices::splices_between;
use crate::sync::{Landed, Says, Tree, Want, Wants, edited, reach};

const STEPS_KEPT: usize = 500;

/// Blocks as they stood at one moment, in reading order.
type Laid = Rc<Vec<Want>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Way {
    Back,
    Again,
}

/// Where the writer is taken once a step was taken back or made again: to the blocks that came with
/// it, to where words changed, or nowhere, the block it was done to being brought in view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Lands {
    Chosen(Vec<BlockId>),
    Caret(Place, usize),
    Stays(Option<BlockId>),
}

/// A field whose own undo holds steps, for as long as it is of this generation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Holder {
    block: BlockId,
    generation: u64,
}

/// A change of a block's words as its field told it.
#[derive(Clone, Copy, Debug)]
struct Typed {
    holder: Holder,
    edit: Option<Edit>,
    by_history: bool,
}

/// Letters typed, or rubbed out, one after another: where they begin, and the last of them.
#[derive(Clone, Copy, Debug)]
struct Run {
    from: u32,
    last: Edit,
}

impl Run {
    fn of(edit: Edit) -> Run {
        Run {
            from: edit.range.start,
            last: edit,
        }
    }

    fn goes_on(self, edit: Edit, words: &str) -> Option<Run> {
        let at = self.last.range.start + self.last.len;
        let (start, end) = (edit.range.start, edit.range.end);
        let above = words.get(..start as usize)?;
        let put_there = words.get(start as usize..)?;
        let is_past_a_word = (start > self.from) & above.ends_with(char::is_whitespace);
        let begins_a_word = is_past_a_word & !put_there.starts_with(char::is_whitespace);
        let puts = self.last.len > 0;
        let is_next = match puts {
            true => (end == at) & (start >= self.from) & !begins_a_word,
            false => (start == at) | (end == at),
        };
        (is_next & (puts == (edit.len > 0))).then_some(Run {
            from: start.min(self.from),
            last: edit,
        })
    }
}

/// One thing the writer did: the blocks before it and after it, all of the page's where one came,
/// went or changed its place, else those alone that say something else.
#[derive(Clone, Debug)]
struct Step {
    before: Laid,
    after: Laid,
    is_whole: bool,
    acts: Vec<BlockEdit>,
    holder: Option<Holder>,
    run: Option<Run>,
}

fn says_in(laid: &[Want], block: BlockId) -> Option<&Rc<Says>> {
    let want = laid.iter().find(|want| want.id == block)?;
    Some(&want.says)
}

fn words_in(laid: &[Want], block: BlockId) -> Option<&str> {
    says_in(laid, block).map(|says| says.text.as_str())
}

fn say_in(laid: &mut Laid, block: BlockId, says: Rc<Says>) {
    let at = laid.iter().position(|want| want.id == block);
    if let Some(at) = at {
        Rc::make_mut(laid)[at].says = says;
    }
}

fn write_in(laid: &mut Laid, block: BlockId, edits: &[Splice]) {
    let Some(mut says) = says_in(laid, block).map(|says| Says::clone(says)) else {
        return;
    };
    if text::apply(&mut says.text, edits).is_ok() {
        text::carry_marks(&mut says.marks, edits);
        say_in(laid, block, Rc::new(says));
    }
}

impl Step {
    fn between(before: Laid, after: Laid, is_whole: bool) -> Step {
        Step {
            before,
            after,
            is_whole,
            acts: Vec::new(),
            holder: None,
            run: None,
        }
    }

    fn is_held_by(&self, holder: Holder) -> bool {
        self.holder == Some(holder)
    }

    fn is_of_one_block(&self) -> bool {
        !self.is_whole & (self.after.len() == 1)
    }

    fn passes(&self, block: BlockId, words: &str) -> bool {
        let sides = words_in(&self.before, block).zip(words_in(&self.after, block));
        let Some((before, after)) = sides else {
            return false;
        };
        let Some((changed, put)) = changed_span(before, after) else {
            return false;
        };
        let (start, end) = (changed.start as usize, changed.end as usize);
        let inside = (words.strip_prefix(&before[..start]))
            .and_then(|rest| rest.strip_suffix(&before[end..]));
        inside.is_some_and(|inside| {
            let is_part_of = |side: &str| side.starts_with(inside) | side.ends_with(inside);
            is_part_of(&before[start..end]) | is_part_of(&put)
        })
    }

    fn sides(&self, way: Way) -> [&Laid; 2] {
        match way {
            Way::Back => [&self.after, &self.before],
            Way::Again => [&self.before, &self.after],
        }
    }

    fn takes(&mut self, next: &Step) -> bool {
        let is_in_one_place = self.is_of_one_block() & next.is_of_one_block();
        let is_held_alike = self.holder.is_some() & (self.holder == next.holder);
        let runs = self.run.zip(next.run);
        let run = runs
            .filter(|_| is_in_one_place & is_held_alike)
            .and_then(|(run, next_run)| run.goes_on(next_run.last, &next.after[0].says.text));
        if run.is_some() {
            self.after = Rc::clone(&next.after);
            self.run = run;
        }
        run.is_some()
    }

    fn hears(&mut self, block: BlockId, way: Way, heard: &[Splice]) -> Vec<Splice> {
        let [near, far] = self.sides(way);
        let words = words_in(near, block).zip(words_in(far, block));
        let leads = words.map(|(near, far)| splices_between(near, far));
        let (_, farther) = transform(&leads.unwrap_or_default(), heard);
        let (near, far) = match way {
            Way::Back => (&mut self.after, &mut self.before),
            Way::Again => (&mut self.before, &mut self.after),
        };
        write_in(near, block, heard);
        write_in(far, block, &farther);
        self.run = None;
        farther
    }

    fn acts(&self, way: Way) -> Vec<BlockEdit> {
        if way == Way::Again {
            return self.acts.clone();
        }
        let mut page = Tree::shown(&self.before);
        let mut back = Vec::new();
        for act in &self.acts {
            let undoes = undoes(&page, act);
            if page.edit(act) {
                back.extend(undoes);
            }
        }
        back.reverse();
        back
    }
}

fn undoes(page: &Tree, act: &BlockEdit) -> Option<BlockEdit> {
    match *act {
        BlockEdit::Split { block, new, .. } => Some(BlockEdit::Join {
            block: new,
            into: block,
        }),
        BlockEdit::Join { block, into } => {
            let gone = page.nodes().get(&block)?;
            let at = page.nodes().get(&into)?.text.len() as u32;
            let siblings = page.children(gone.parent);
            let above = siblings.iter().take_while(|each| **each != block).last();
            Some(BlockEdit::Split {
                block: into,
                rev: 0,
                at,
                new: block,
                parent: gone.parent,
                after: above.copied(),
                kind: gone.kind.clone(),
            })
        }
        _ => None,
    }
}

/// The steps this writer made while the page is open, and the page as the last of them left it.
#[derive(Default)]
pub(super) struct Past {
    stood: Laid,
    done: Vec<Step>,
    taken_back: Vec<Step>,
    typed: Option<Typed>,
    acts: Vec<BlockEdit>,
}

impl Past {
    pub(super) fn of(stood: Vec<Want>) -> Past {
        Past {
            stood: Rc::new(stood),
            ..Past::default()
        }
    }

    pub(super) fn acted(&mut self, act: &BlockEdit) {
        self.acts.push(act.clone());
    }

    /// The place of a picture, `block`, was filled: every step that has it empty says what it `now`
    /// says instead.
    pub(super) fn filled(&mut self, block: BlockId, now: &Rc<Says>) {
        let steps = self.done.iter_mut().chain(&mut self.taken_back);
        let sides = steps.flat_map(|step| [&mut step.before, &mut step.after]);
        for laid in sides.chain([&mut self.stood]) {
            let is_empty = says_in(laid, block).is_some_and(|says| says.kind.awaits_its_picture());
            if is_empty {
                say_in(laid, block, Rc::clone(now));
            }
        }
    }

    fn steps(&mut self, way: Way) -> (&mut Vec<Step>, &mut Vec<Step>) {
        match way {
            Way::Back => (&mut self.done, &mut self.taken_back),
            Way::Again => (&mut self.taken_back, &mut self.done),
        }
    }

    fn holders(&self) -> Vec<Holder> {
        let newest = [self.done.last(), self.taken_back.last()];
        newest
            .into_iter()
            .flatten()
            .filter_map(|step| step.holder)
            .collect()
    }

    fn sees(&mut self, wants: Wants) -> Option<Step> {
        let now = match wants {
            Wants::Words(blocks) => return self.sees_words(blocks),
            Wants::Page(now) => now,
        };
        let place = |want: &Want| (want.id, want.parent, want.after);
        let is_laid_so = now.iter().map(place).eq(self.stood.iter().map(place));
        if is_laid_so {
            let blocks = self.stood.iter().zip(now);
            let others = blocks.filter(|(stood, now)| !stood.says.is_what(&now.says));
            let others = others.map(|(_, now)| now).collect();
            return self.sees_words(others);
        }
        let before = std::mem::replace(&mut self.stood, Rc::new(now));
        Some(Step::between(before, Rc::clone(&self.stood), true))
    }

    fn sees_words(&mut self, blocks: Vec<Want>) -> Option<Step> {
        let (mut before, mut after) = (Vec::new(), Vec::new());
        for now in blocks {
            let is_other = |stood: &Want| (stood.id == now.id) & !stood.says.is_what(&now.says);
            let Some(at) = self.stood.iter().position(is_other) else {
                continue;
            };
            let stood = &mut Rc::make_mut(&mut self.stood)[at];
            before.push(std::mem::replace(stood, now.clone()));
            after.push(now);
        }
        let (before, after) = (Rc::new(before), Rc::new(after));
        (!after.is_empty()).then(|| Step::between(before, after, false))
    }

    fn takes(&mut self, step: Step) {
        self.taken_back.clear();
        let goes_on = self.done.last_mut().is_some_and(|last| last.takes(&step));
        if !goes_on {
            self.done.push(step);
        }
        let past_the_kept = self.done.len().saturating_sub(STEPS_KEPT);
        self.done.drain(..past_the_kept);
    }

    fn page_at(&self, step: &Step, side: &Laid) -> Laid {
        if step.is_whole {
            return Rc::clone(side);
        }
        let mut page = Rc::clone(&self.stood);
        for want in side.iter() {
            say_in(&mut page, want.id, Rc::clone(&want.says));
        }
        page
    }

    fn pages(&self, step: &Step, way: Way) -> [Laid; 2] {
        step.sides(way).map(|side| self.page_at(step, side))
    }

    fn held(&self, way: Way, holder: Holder) -> impl Iterator<Item = &Step> {
        let steps = match way {
            Way::Back => &self.done,
            Way::Again => &self.taken_back,
        };
        (steps.iter().rev()).take_while(move |step| step.is_held_by(holder))
    }

    fn goes_over(&mut self, way: Way, count: usize) {
        let (from, onto) = self.steps(way);
        let gone = from.split_off(from.len() - count);
        onto.extend(gone.into_iter().rev());
    }

    fn replayed(&mut self, step: Step, holder: Holder) -> Option<[Laid; 2]> {
        let words = words_in(&step.after, holder.block)?.to_owned();
        for way in [Way::Again, Way::Back] {
            let leads_there = |each: &Step| {
                let [_, to] = each.sides(way);
                words_in(to, holder.block) == Some(words.as_str())
            };
            let Some(at) = self.held(way, holder).position(leads_there) else {
                continue;
            };
            self.goes_over(way, at + 1);
            return self.what_the_field_left(way, holder.block);
        }
        for way in [Way::Back, Way::Again] {
            let parted = self
                .held(way, holder)
                .position(|each| each.passes(holder.block, &words));
            if let Some(at) = parted {
                self.goes_over(way, at);
                self.parts(way, &step.after);
                return None;
            }
        }
        self.done.push(step);
        None
    }

    fn parts(&mut self, way: Way, at: &Laid) {
        let (from, _) = self.steps(way);
        let Some(whole) = from.pop() else { return };
        let (mut first, mut rest) = (whole.clone(), whole);
        (first.after, first.run) = (Rc::clone(at), None);
        (rest.before, rest.run) = (Rc::clone(at), None);
        self.done.push(first);
        self.taken_back.push(rest);
    }

    fn cannot_tell(&self, holder: Holder) -> bool {
        let block = holder.block;
        let passes =
            |step: &Step, words: Option<&str>| words.is_some_and(|words| step.passes(block, words));
        let behind: Vec<&Step> = self.held(Way::Back, holder).collect();
        self.held(Way::Again, holder).any(|next| {
            behind.iter().any(|last| {
                passes(last, words_in(&next.after, block))
                    | passes(next, words_in(&last.before, block))
            })
        })
    }

    fn what_the_field_left(&self, way: Way, block: BlockId) -> Option<[Laid; 2]> {
        let now = says_in(&self.stood, block)?;
        let last = match way {
            Way::Back => self.taken_back.last()?,
            Way::Again => self.done.last()?,
        };
        let [mut from, to] = self.pages(last, way);
        let near = says_in(&from, block)?;
        let says = Says {
            kind: near.kind.clone(),
            text: now.text.clone(),
            marks: now.marks.clone(),
            checked: near.checked,
        };
        say_in(&mut from, block, Rc::new(says));
        Some([from, to])
    }

    fn hears(&mut self, now: Vec<Want>, holder: Option<Holder>, heard: &[Splice]) {
        self.stood = Rc::new(now);
        self.acts.clear();
        let Some(holder) = holder else { return };
        for way in [Way::Back, Way::Again] {
            let (steps, _) = self.steps(way);
            let mut heard = heard.to_vec();
            let held = steps.iter_mut().rev();
            for step in held.take_while(|step| step.is_held_by(holder)) {
                heard = step.hears(holder.block, way, &heard);
            }
        }
    }
}

/// What a step came to over the page as it stood: the edits made of it, that page and its rows in
/// their order, and what the screen does for it.
struct Gone {
    made: Vec<BlockEdit>,
    page: Tree,
    order: Vec<BlockId>,
    drawn: Drawn,
}

impl Gone {
    fn put_in(&self) -> BTreeSet<BlockId> {
        let put_in = self.made.iter().filter_map(|edit| match edit {
            BlockEdit::Insert { block, .. } => Some(*block),
            _ => None,
        });
        put_in.collect()
    }

    fn wrote_at(&self) -> Option<(BlockId, usize)> {
        let mut page = self.page.clone();
        let mut at = None;
        for edit in &self.made {
            let words_of = |block: &BlockId| page.nodes().get(block).map(|node| node.text.len());
            at = match edit {
                BlockEdit::Split { new, .. } => Some((*new, 0)),
                BlockEdit::Join { into, .. } => words_of(into).map(|end| (*into, end)),
                BlockEdit::EditText { block, edits, .. } => {
                    let last = edits.last();
                    last.map(|last| (*block, last.at as usize + last.insert.len()))
                }
                _ => at,
            };
            page.edit(edit);
        }
        at
    }
}

impl Doc {
    pub(super) fn begins_its_past(&mut self) {
        self.past = Past::of(blocks::wanted(&self.rows));
    }

    pub(super) fn was_typed(&mut self, block: BlockId, change: &TextChange) {
        self.past.typed = Some(Typed {
            holder: Holder {
                block,
                generation: change.generation,
            },
            edit: change.edit,
            by_history: change.by == Some(ChangedBy::History),
        });
    }

    pub(crate) fn is_told_by_its_field(&self, block: BlockId, change: &TextChange) -> bool {
        self.is_current(Holder {
            block,
            generation: change.generation,
        })
    }

    fn is_current(&self, holder: Holder) -> bool {
        let field = match self.table_holding(holder.block) {
            Some(table) => (self.row(table)).and_then(|row| row.holding(holder.block)),
            None => None,
        };
        let generation = match field {
            Some((_, cell)) => Some(cell.field.generation()),
            None => (self.row(holder.block)).map(|row| row.field.generation()),
        };
        generation == Some(holder.generation)
    }

    fn asked_of_their_writer(&self, step: &Step) -> Vec<Holder> {
        let is_written = |block: &BlockId| {
            let words = |side: &[Want]| words_in(side, *block).map(str::to_owned);
            words(&step.before) != words(&step.after)
        };
        let asked = answering(&self.rows).into_iter().filter(is_written);
        let holders = asked.filter_map(|block| {
            let (field, asked) = match self.table_holding(block) {
                Some(table) => {
                    let (_, cell) = self.row(table)?.holding(block)?;
                    (&cell.field, cell.asked.as_ref()?)
                }
                None => {
                    let row = self.row(block)?;
                    (&row.field, row.asked.as_ref()?)
                }
            };
            asked.is_the_writers().then_some(Holder {
                block,
                generation: field.generation(),
            })
        });
        holders.collect()
    }

    pub(crate) fn last_deleted_from(&self, table: BlockId) -> bool {
        let Some(step) = self.past.done.last() else {
            return false;
        };
        let around: BTreeMap<_, _> = (step.before.iter())
            .map(|want| (want.id, want.parent))
            .collect();
        let stands: BTreeSet<_> = step.after.iter().map(|want| want.id).collect();
        let mut gone = step.before.iter().filter(|want| !stands.contains(&want.id));
        let is_from_it = gone.any(|want| {
            let line = want.parent;
            let holds_the_line = line.and_then(|line| around.get(&line).copied().flatten());
            (line == Some(table)) | (holds_the_line == Some(table))
        });
        is_from_it && grid::fits(table, [&step.after, &step.before, &self.past.stood])
    }

    pub(crate) fn has_a_step(&self) -> bool {
        !self.past.done.is_empty()
    }

    pub(crate) fn record(&mut self, in_hand: InHand) -> Vec<Drawn> {
        let wants = self.wants();
        let typed = self.past.typed.take();
        let acts = std::mem::take(&mut self.past.acts);
        let Some(mut step) = self.past.sees(wants) else {
            return Vec::new();
        };
        let told = typed.map(|typed| typed.holder);
        let asked = self.asked_of_their_writer(&step);
        let holder = told.or(asked.first().copied());
        let knows_it = |holder: &Holder| step.is_of_one_block() & self.is_current(*holder);
        step.holder = holder.filter(knows_it);
        let replays = typed.is_some_and(|typed| typed.by_history);
        if let Some(holder) = step.holder.filter(|_| replays) {
            return self.replays(step, holder, in_hand);
        }
        step.acts = acts;
        step.run = typed.and_then(|typed| typed.edit).map(Run::of);
        let holder = step.holder;
        let held = self.past.holders().into_iter().chain(told);
        self.past.takes(step);
        let mut asks = Vec::new();
        for held in held.chain(asked.iter().copied()) {
            let is_let_go = (holder != Some(held)) & self.is_current(held);
            if is_let_go {
                let goes_there = asked.contains(&held) | self.is_in_hand(held.block, in_hand);
                let ask = self.makes_its_field_anew(held.block);
                asks.extend(ask.filter(|_| goes_there));
            }
        }
        vec![Drawn {
            asks,
            ..Drawn::default()
        }]
    }

    fn replays(&mut self, step: Step, holder: Holder, in_hand: InHand) -> Vec<Drawn> {
        let left = self.past.replayed(step, holder);
        let keeps = (Some(holder.block), in_hand);
        let gone = left.and_then(|pages| self.goes(pages, Vec::new(), keeps));
        let mut drawn: Vec<Drawn> = gone.map(|gone| gone.drawn).into_iter().collect();
        if self.past.cannot_tell(holder) {
            let is_in_hand = self.is_in_hand(holder.block, in_hand);
            let ask = self.makes_its_field_anew(holder.block);
            drawn.push(Drawn {
                asks: ask.filter(|_| is_in_hand).into_iter().collect(),
                ..Drawn::default()
            });
        }
        drawn
    }

    fn is_in_hand(&self, block: BlockId, in_hand: InHand) -> bool {
        let table = self.table_holding(block).and_then(|table| self.row(table));
        let line = table.and_then(|table| table.line_holding(block));
        in_hand.holds(line.unwrap_or(block))
    }

    fn makes_its_field_anew(&mut self, block: BlockId) -> Option<(BlockId, WidgetCommand)> {
        if let Some(table) = self.table_holding(block) {
            let (_, cell, words) = self.cell_mut(table, block)?;
            let caret = hand::goes_to(&cell.field, cell.asked.as_ref());
            let held = words.clone();
            cell.hand(words).reseed(held);
            return Some((block, hand::chooses(&cell.field, block, caret)));
        }
        let row = self.row_mut(block)?;
        let caret = hand::goes_to(&row.field, row.asked.as_ref());
        let held = row.block.inline.clone();
        row.reseed(held);
        Some((block, hand::chooses(&row.field, block, caret)))
    }

    pub(super) fn past_hears(&mut self, edits: &BTreeMap<BlockId, Vec<Splice>>) {
        let mut holders = self.past.holders().into_iter();
        let holder = holders.find(|held| self.is_current(*held));
        let heard = holder.and_then(|holder| edits.get(&holder.block));
        let heard = heard.map_or(&[][..], Vec::as_slice);
        self.past.hears(blocks::wanted(&self.rows), holder, heard);
    }

    fn goes(
        &mut self,
        [from, to]: [Laid; 2],
        acts: Vec<BlockEdit>,
        (keeps, in_hand): (Option<BlockId>, InHand),
    ) -> Option<Gone> {
        let was = Tree::shown(&from);
        let mut acted = was.clone();
        let mut edits: Vec<BlockEdit> = acts.into_iter().filter(|act| acted.edit(act)).collect();
        edits.extend(reach(&acted, &Wants::Page(to.to_vec()), self.sync.seq).0);
        if edits.is_empty() {
            return None;
        }
        let now = blocks::wanted(&self.rows);
        if !grid::all_fit([&from, &to, &now]) {
            return None;
        }
        let page = Tree::shown(&now);
        let news = News::between(&was, &page);
        let mut replay = Replay::over(was, page.clone(), news, Missing::LeftOut);
        let made = replay.play(edits);
        if made.is_empty() {
            return None;
        }
        let landed = Landed {
            stands: replay.landed().stands,
            edits: BTreeMap::new(),
            joined: BTreeMap::new(),
        };
        let order = self.order();
        let showed = self.sync.showed();
        self.sync.act(&Wants::Page(now), &made);
        let written: BTreeSet<BlockId> = made.iter().flat_map(edited).collect();
        for block in written.into_iter().filter(|block| Some(*block) != keeps) {
            self.makes_its_field_anew(block);
        }
        let drawn = self.draw(Some(landed), &showed, in_hand);
        self.lists_before_the_change = None;
        self.past.stood = Rc::new(blocks::wanted(&self.rows));
        Some(Gone {
            made,
            page,
            order,
            drawn,
        })
    }

    pub(crate) fn take_back(&mut self, way: Way, in_hand: InHand) -> (Vec<Drawn>, Option<Lands>) {
        let mut drawn = self.record(in_hand);
        let chosen = in_hand
            .row
            .and_then(|id| Some((id, self.row(id)?.selection())));
        while let Some(step) = self.past.steps(way).0.pop() {
            for held in self.past.holders().into_iter().chain(step.holder) {
                if self.is_current(held) {
                    self.makes_its_field_anew(held.block);
                }
            }
            let pages = self.past.pages(&step, way);
            let Some(gone) = self.goes(pages, step.acts(way), (None, InHand::default())) else {
                continue;
            };
            self.past.steps(way).1.push(step);
            let lands = self.lands(&gone, in_hand);
            drawn.push(gone.drawn);
            let stays = matches!(lands, Lands::Stays(_));
            let ask = (chosen.clone().filter(|_| stays)).and_then(|(id, chosen)| {
                let row = self.row(id)?;
                Some((id, hand::chooses(&row.field, id, chosen)))
            });
            drawn.push(Drawn {
                asks: ask.into_iter().collect(),
                ..Drawn::default()
            });
            return (drawn, Some(lands));
        }
        (drawn, None)
    }

    fn lands(&self, gone: &Gone, in_hand: InHand) -> Lands {
        let put_in = gone.put_in();
        let holds_something = |id: &BlockId| {
            self.row(*id).is_some_and(|row| {
                let is_blank = row.block.kind.has_field() & row.block.inline.text.is_empty();
                !is_blank
            })
        };
        if put_in.iter().any(holds_something) {
            return Lands::Chosen(put_in.into_iter().collect());
        }
        let blank = put_in
            .iter()
            .find_map(|id| Some((self.words_place(*id)?, 0)));
        let wrote_at = (gone.wrote_at()).and_then(|(id, at)| Some((self.words_place(id)?, at)));
        if let Some((place, at)) = wrote_at.or(blank) {
            return Lands::Caret(place, at);
        }
        let written = gone.made.iter().flat_map(edited);
        let mut standing = written.filter(|id| self.line_of(*id).is_some());
        let types_there = in_hand
            .words
            .is_some_and(|words| self.line_of(words).is_some());
        let went = gone.order.iter().position(|id| self.row(*id).is_none());
        let above = went.and_then(|went| {
            let above = gone.order[..went].iter().rev();
            above.into_iter().find_map(|id| self.words_of(*id, false))
        });
        let types_nowhere = in_hand.words.is_some() & !types_there;
        let in_the_same_row =
            (in_hand.row.filter(|_| types_nowhere)).and_then(|row| self.words_of(row, false));
        match in_the_same_row.or(above.filter(|_| !types_there)) {
            Some(place) => Lands::Caret(place, self.length_of(place)),
            None => Lands::Stays(standing.next()),
        }
    }

    fn words_place(&self, block: BlockId) -> Option<Place> {
        match self.table_holding(block) {
            Some(table) => Some(Place::Cell(table, block)),
            None => {
                let row = self.row(block)?;
                row.block.kind.has_field().then_some(Place::Block(block))
            }
        }
    }

    fn length_of(&self, place: Place) -> usize {
        let says = self.says(place.words());
        says.map_or(0, |says| says.text.len())
    }

    pub(crate) fn caret_at(&self, place: Place, at: usize) -> Option<WidgetCommand> {
        let field = self.field_drawn_at(place)?;
        let at = field.text().floor_char_boundary(at);
        Some(hand::chooses(field, place.words(), at..at))
    }

    /// The caret goes to the end of what is chosen at `place`, where something is.
    pub(crate) fn chooses_no_more(&self, place: Place) -> Option<WidgetCommand> {
        let field = self.field_drawn_at(place)?;
        let chosen = field.selection();
        let rests = || hand::chooses(field, place.words(), chosen.end..chosen.end);
        (!chosen.is_empty()).then(rests)
    }

    fn field_drawn_at(&self, place: Place) -> Option<&TextField> {
        if !self.draws_a_field_of(place.words(), Some(place.row())) {
            return None;
        }
        match place {
            Place::Block(row) => Some(&self.row(row)?.field),
            Place::Cell(table, cell) => Some(&self.row(table)?.holding(cell)?.1.field),
        }
    }
}
