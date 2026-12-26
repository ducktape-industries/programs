//! A long message shut to its first lines until Show more: ten where its embedder folds long ones (`Given::fold`), whose
//! cards, pictures, files, quotes and Details draw whole and count no line, a run of text left with none measured under the
//! one over it; two in an unfolded run of agents' talk (`bursts`), whose words stand alone. And what a reader opened in place.
use std::collections::{BTreeMap, BTreeSet};

use view::prelude::*;
use view::{Div, Rems};

use crate::markup::{self, Drawn, Part};
use crate::message::ChatMessage;
use crate::{Conversation, Pane};

const SHUT_TO_TEN_LINES: Rems = design::rem(64. / 3. * 10.);
const SHUT_TO_TWO_LINES: Rems = design::rem(64. / 3. * 2.);

#[derive(Default)]
pub(crate) struct Folds {
    pub(crate) on: bool,
    heights: BTreeMap<String, Vec<u32>>,
    open: BTreeSet<String>,
    opened: BTreeSet<String>,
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
            true => "Show less",
            false => "Show more",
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

pub(crate) fn opens(open: &mut BTreeSet<String>, key: &str) -> bool {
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

pub(crate) fn toggle(
    chat: &Conversation,
    pane: Pane,
    message: &ChatMessage,
) -> Option<&'static str> {
    chat.fold_of(pane, message).said()
}
