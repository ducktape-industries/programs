//! A long message drawn shut to ten lines of its text until the reader opens it with Show more,
//! while the reader's Fold long messages setting is on; its pictures, files, quoted messages, page
//! cards and Details blocks draw whole and count no line; and the folds and snippets opened.
use std::collections::{BTreeMap, BTreeSet};

use view::design::Ladder;
use view::prelude::*;
use view::{Div, Rems, Stateful};

use crate::message::ChatMessage;
use crate::{Chat, Pane, words};

const SHUT_TO_TEN_LINES: Rems = design::rem(64. / 3. * 10.);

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

    fn said(&self) -> Option<&'static str> {
        let toggles = self.on && self.taller() && !self.found;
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

impl Chat {
    pub(crate) fn fold_of(&self, pane: Pane, message: &ChatMessage) -> Fold {
        let key = key(pane, &message.id);
        Fold {
            on: self.folds.on,
            heights: self.folds.heights.get(&key).cloned().unwrap_or_default(),
            budget: self.layout.pixels(SHUT_TO_TEN_LINES).round() as u32,
            open: self.folds.open.contains(&key),
            found: self.find_current() == Some(message.seq),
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

    pub(crate) fn toggle_fold(&mut self, pane: Pane, id: &str, cx: &mut Context<Self>) {
        let key = key(pane, id);
        if !self.folds.open.remove(&key) {
            self.folds.open.insert(key);
        }
        cx.notify();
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

    pub(crate) fn toggle_opened(&mut self, key: &str, cx: &mut Context<Self>) {
        if !self.folds.opened.remove(key) {
            self.folds.opened.insert(key.to_owned());
        }
        cx.notify();
    }

    fn flip_folding(&mut self, cx: &mut Context<Self>) {
        self.folds.on = !self.folds.on;
        self.save_folding(cx);
        cx.notify();
    }
}

pub(crate) fn body(
    chat: &Chat,
    pane: Pane,
    message: &ChatMessage,
    pieces: Vec<(bool, AnyElement)>,
    column: impl Fn() -> Div,
    cx: &mut Context<Chat>,
) -> AnyElement {
    let fold = chat.fold_of(pane, message);
    if !fold.on {
        let pieces = pieces.into_iter().map(|(_, piece)| piece);
        return column().children(pieces).into_any_element();
    }
    let mut parts: Vec<(bool, Vec<AnyElement>)> = Vec::new();
    for (text, piece) in pieces {
        match parts.last_mut() {
            Some((true, run)) if text => run.push(piece),
            _ => parts.push((text, vec![piece])),
        }
    }
    let runs = parts.iter().filter(|(text, _)| *text).count();
    let mut drawn = Vec::new();
    let mut run = 0;
    for (text, pieces) in parts {
        if !text {
            drawn.extend(pieces);
            continue;
        }
        let at = (run, runs);
        drawn.push(clip(
            pane,
            message,
            &fold,
            at,
            column().children(pieces),
            cx,
        ));
        run += 1;
    }
    column().children(drawn).into_any_element()
}

fn clip(
    pane: Pane,
    message: &ChatMessage,
    fold: &Fold,
    (run, runs): (usize, usize),
    text: Div,
    cx: &mut Context<Chat>,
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

pub(crate) fn toggle(chat: &Chat, pane: Pane, message: &ChatMessage) -> Option<&'static str> {
    chat.fold_of(pane, message).said()
}

pub(crate) fn setting(
    chat: &Chat,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Chat>,
) -> Stateful<Div> {
    let flip = cx.listener(|chat, _: &ClickEvent, _, cx| chat.flip_folding(cx));
    let switch = design::switch(
        "chat-settings-fold-switch",
        words::FOLD_LONG_MESSAGES,
        chat.folds.on,
        true,
        ladder,
        theme,
        flip,
    );
    design::setting_row(
        "chat-settings-fold",
        words::FOLD_LONG_MESSAGES,
        words::FOLD_LONG_MESSAGES_ABOUT,
        switch,
        ladder,
        theme,
    )
}
