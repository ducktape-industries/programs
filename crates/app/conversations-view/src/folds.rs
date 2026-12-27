//! A long message shut to its first lines until Show more: ten where its embedder folds long ones (`Given::fold`), whose
//! cards, pictures, files, quotes and Details draw whole and count no line, a run of text left with none measured under the
//! one over it; two in an unfolded run of agents' talk (`bursts`). And all a reader opened in place, which new code takes over.
use std::collections::{BTreeMap, BTreeSet};
use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};
use view::prelude::*;
use view::{Div, Rems};

use crate::markup::{self, Drawn, Part};
use crate::message::ChatMessage;
use crate::{Conversation, Pane};

const SHUT_TO_TEN_LINES: Rems = design::rem(64. / 3. * 10.);
const SHUT_TO_TWO_LINES: Rems = design::rem(64. / 3. * 2.);

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Folds {
    #[serde(skip)]
    pub(crate) on: bool,
    #[serde(skip)]
    heights: BTreeMap<String, Vec<u32>>,
    open: BTreeSet<String>,
    opened: BTreeSet<String>,
    runs: Vec<RunFold>,
}

#[derive(Clone, Serialize, Deserialize)]
struct RunFold {
    room: String,
    thread: Option<u64>,
    held: RangeInclusive<u64>,
    opens: bool,
    until_left: bool,
}

impl RunFold {
    fn meets(&self, room: &str, pane: Pane, run: &RangeInclusive<u64>) -> bool {
        let is_in_the_pane = self.room == room && self.thread == pane.root();
        is_in_the_pane && self.held.start() <= run.end() && run.start() <= self.held.end()
    }

    fn covers(&self, run: &RangeInclusive<u64>) -> bool {
        self.held.contains(run.start()) && self.held.contains(run.end())
    }

    fn takes_the_place_of(&self, earlier: &RunFold) -> bool {
        let is_in_its_pane = self.room == earlier.room && self.thread == earlier.thread;
        let outlasts_it = earlier.until_left || !self.until_left;
        is_in_its_pane && outlasts_it && self.covers(&earlier.held)
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Fold {
    on: bool,
    heights: Vec<u32>,
    budget: u32,
    open: bool,
    found: bool,
    holds_more: bool,
}

impl Folds {
    pub(crate) fn stays_open(&mut self, pane: Pane, id: &str) {
        self.open.insert(key(pane, id));
    }

    pub(crate) fn run_opens(
        &self,
        room: &str,
        pane: Pane,
        run: &RangeInclusive<u64>,
    ) -> Option<bool> {
        self.run_fold(room, pane, run).map(|fold| fold.opens)
    }

    pub(crate) fn press_run(
        &mut self,
        room: String,
        pane: Pane,
        run: RangeInclusive<u64>,
        opens: bool,
    ) {
        self.fold_run(RunFold {
            room,
            thread: pane.root(),
            held: run,
            opens,
            until_left: false,
        });
    }

    pub(crate) fn reveal(&mut self, room: String, pane: Pane, seq: u64) {
        self.fold_run(RunFold {
            room,
            thread: pane.root(),
            held: seq..=seq,
            opens: true,
            until_left: true,
        });
    }

    pub(crate) fn follow_run(&mut self, room: &str, pane: Pane, run: &RangeInclusive<u64>) -> bool {
        let fold = self.run_fold(room, pane, run);
        let grown = fold.filter(|fold| !fold.covers(run)).cloned();
        let Some(fold) = grown else { return false };
        self.fold_run(RunFold {
            held: run.clone(),
            ..fold
        });
        true
    }

    pub(crate) fn left(&mut self, room: &str) {
        (self.runs).retain(|fold| !(fold.until_left && fold.room == room));
    }

    fn run_fold(&self, room: &str, pane: Pane, run: &RangeInclusive<u64>) -> Option<&RunFold> {
        let mut newest_first = self.runs.iter().rev();
        newest_first.find(|fold| fold.meets(room, pane, run))
    }

    fn fold_run(&mut self, fold: RunFold) {
        (self.runs).retain(|earlier| !fold.takes_the_place_of(earlier));
        self.runs.push(fold);
    }
}

impl Fold {
    fn shut(&self) -> bool {
        self.on && !self.open && !self.found
    }

    fn taller(&self) -> bool {
        self.heights.iter().sum::<u32>() > self.budget
    }

    fn limit(&self, run: usize) -> Option<u32> {
        let above: u32 = self.heights.iter().take(run).sum();
        self.shut().then(|| self.budget.saturating_sub(above))
    }

    fn shows_words_alone(&self) -> bool {
        self.shut() && self.holds_more
    }

    fn said(&self) -> Option<&'static str> {
        let is_cut = self.taller() || self.holds_more;
        let toggles = self.on && is_cut && !self.found;
        toggles.then_some(match self.open {
            true => says!("Show less", "접기"),
            false => says!("Show more", "더 보기"),
        })
    }
}

fn key(pane: Pane, id: &str) -> String {
    match pane {
        Pane::Timeline => format!("timeline/{id}"),
        Pane::Thread(_) => format!("thread/{id}"),
    }
}

impl Conversation {
    pub(crate) fn fold_of(&self, pane: Pane, message: &ChatMessage) -> Fold {
        let key = key(pane, &message.id);
        let is_among_agents = self.is_among_agents(pane, &message.id);
        let shut_to = match is_among_agents {
            true => SHUT_TO_TWO_LINES,
            false => SHUT_TO_TEN_LINES,
        };
        Fold {
            on: self.folds.on || is_among_agents,
            heights: self.folds.heights.get(&key).cloned().unwrap_or_default(),
            budget: self.layout.pixels(shut_to).round() as u32,
            open: self.folds.open.contains(&key),
            found: self.find_current() == Some(message.seq),
            holds_more: is_among_agents
                && markup::holds_more_than_words(self, &message.blocks, &message.from),
        }
    }

    fn fold_measured(
        &mut self,
        key: String,
        (run, runs): (usize, usize),
        height: f32,
        cx: &mut Context<Self>,
    ) {
        let height = height.round() as u32;
        let heights = self.folds.heights.entry(key).or_default();
        let changed = heights.len() != runs || heights.get(run) != Some(&height);
        heights.resize(runs, 0);
        if let Some(at) = heights.get_mut(run) {
            *at = height;
        }
        if changed {
            cx.notify();
        }
    }

    pub(crate) fn toggle_fold(&mut self, pane: Pane, id: &str, cx: &mut Context<Self>) -> bool {
        cx.notify();
        opens(&mut self.folds.open, &key(pane, id))
    }

    pub(crate) fn opened(&self, key: &str) -> bool {
        self.folds.opened.contains(key)
    }

    pub(crate) fn opened_under(&self, prefix: &str) -> Vec<String> {
        (self.folds.opened.range(prefix.to_owned()..))
            .take_while(|key| key.starts_with(prefix))
            .cloned()
            .collect()
    }

    pub(crate) fn toggle_opened(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        cx.notify();
        opens(&mut self.folds.opened, key)
    }
}

fn opens(open: &mut BTreeSet<String>, key: &str) -> bool {
    let was_shut = !open.remove(key);
    if was_shut {
        open.insert(key.to_owned());
    }
    was_shut
}

pub(crate) fn body(
    chat: &Conversation,
    pane: Pane,
    message: &ChatMessage,
    pieces: Vec<Drawn>,
    column: impl Fn() -> Div,
    cx: &mut Context<Conversation>,
) -> Vec<(Part, AnyElement)> {
    let fold = chat.fold_of(pane, message);
    let shown = (pieces.into_iter()).filter(|drawn| drawn.folds || !fold.shows_words_alone());
    let mut parts: Vec<((bool, Part), Vec<AnyElement>)> = Vec::new();
    for Drawn { folds, part, piece } in shown {
        let part = match chat.full_width {
            true => part,
            false => Part::Words,
        };
        let is = (folds & fold.on, part);
        match parts.last_mut() {
            Some((last, run)) if *last == is => run.push(piece),
            _ => parts.push((is, vec![piece])),
        }
    }
    let runs = parts.iter().filter(|((folds, _), _)| *folds).count();
    let mut drawn: Vec<(Part, Div)> = Vec::new();
    let mut run = 0;
    for ((folds, part), pieces) in parts {
        let pieces = column().children(pieces);
        if !folds {
            drawn.push((part, pieces));
            continue;
        }
        let has_no_line = fold.limit(run) == Some(0);
        let clip = clip(pane, message, &fold, (run, runs), pieces, cx);
        run += 1;
        match drawn.pop() {
            Some((over, seen)) if has_no_line => {
                let unseen = div().absolute().top_0().left_0().right_0().child(clip);
                drawn.push((over, seen.relative().child(unseen)));
            }
            over => {
                drawn.extend(over);
                drawn.push((part, div().flex().flex_col().child(clip)));
            }
        }
    }
    (drawn.into_iter())
        .map(|(part, seen)| (part, seen.into_any_element()))
        .collect()
}

fn clip(
    pane: Pane,
    message: &ChatMessage,
    fold: &Fold,
    (run, runs): (usize, usize),
    text: Div,
    cx: &mut Context<Conversation>,
) -> AnyElement {
    let measured = key(pane, &message.id);
    let heard = cx.listener(move |chat, bounds: &Bounds<Pixels>, _, cx| {
        let height = f32::from(bounds.size.height);
        chat.fold_measured(measured.clone(), (run, runs), height, cx);
    });
    let id = format!("chat-message-{}-fold-{run}", message.id);
    let measure = sensor(format!("{id}-measure"), text)
        .flex_shrink_0()
        .on_bounds(heard);
    div()
        .id(id)
        .flex()
        .flex_col()
        .when_some(fold.limit(run), |clip, limit| {
            clip.max_h(px(limit as f32)).overflow_hidden()
        })
        .child(measure)
        .into_any_element()
}

/// What the button under a long message says, and whether the message is open.
pub(crate) fn toggle(
    chat: &Conversation,
    pane: Pane,
    message: &ChatMessage,
) -> Option<(&'static str, bool)> {
    let fold = chat.fold_of(pane, message);
    Some((fold.said()?, fold.open))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: &str = "a room";

    fn opens(folds: &Folds, run: RangeInclusive<u64>) -> Option<bool> {
        folds.run_opens(ROOM, Pane::Timeline, &run)
    }

    fn press(folds: &mut Folds, run: RangeInclusive<u64>, opens: bool) {
        folds.press_run(ROOM.to_owned(), Pane::Timeline, run, opens);
    }

    #[test]
    fn a_run_is_known_by_any_message_it_was_seen_to_hold() {
        let mut folds = Folds::default();
        press(&mut folds, 60..=100, true);
        assert_eq!(opens(&folds, 90..=130), Some(true), "another page of it");
        assert_eq!(opens(&folds, 1..=40), None, "another run");
        assert_eq!(folds.run_opens(ROOM, Pane::Thread(5), &(60..=100)), None);
        assert_eq!(folds.run_opens("b", Pane::Timeline, &(60..=100)), None);
        assert!(folds.follow_run(ROOM, Pane::Timeline, &(1..=100)));
        assert!(!folds.follow_run(ROOM, Pane::Timeline, &(1..=100)), "known");
        assert_eq!(opens(&folds, 1..=40), Some(true), "its older messages");
        assert_eq!(folds.runs.len(), 1, "one run is held once");
    }

    #[test]
    fn a_run_parted_in_two_is_pressed_a_part_at_a_time() {
        let mut folds = Folds::default();
        press(&mut folds, 1..=100, true);
        press(&mut folds, 1..=40, false);
        assert_eq!(opens(&folds, 1..=40), Some(false));
        assert_eq!(opens(&folds, 42..=100), Some(true));
    }

    #[test]
    fn a_run_opened_to_show_a_message_stands_so_until_it_is_pressed_or_the_room_is_left() {
        let mut folds = Folds::default();
        press(&mut folds, 1..=100, false);
        folds.reveal(ROOM.to_owned(), Pane::Timeline, 30);
        folds.follow_run(ROOM, Pane::Timeline, &(1..=100));
        assert_eq!(opens(&folds, 60..=120), Some(true));
        folds.left("another room");
        assert_eq!(opens(&folds, 1..=100), Some(true));
        folds.left(ROOM);
        assert_eq!(opens(&folds, 1..=100), Some(false), "as the reader left it");
        folds.reveal(ROOM.to_owned(), Pane::Timeline, 30);
        press(&mut folds, 1..=100, false);
        assert_eq!(opens(&folds, 1..=100), Some(false), "it was pressed shut");
    }
}
