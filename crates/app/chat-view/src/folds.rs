//! A long message drawn shut to ten lines until the reader opens it with Show more.
use std::collections::BTreeSet;

use view::prelude::*;
use view::{Div, Rems};

use crate::message::ChatMessage;
use crate::{Chat, Pane};

const SHUT_TO_TEN_LINES: Rems = design::rem(64. / 3. * 10.);

/// The messages measured taller than ten lines, and the ones the reader opened, per pane.
#[derive(Default)]
pub(crate) struct Folds {
    taller: BTreeSet<String>,
    open: BTreeSet<String>,
}

/// One message's fold as its row draws it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Fold {
    taller: bool,
    open: bool,
    found: bool,
}

impl Fold {
    fn shut(self) -> bool {
        !self.open && !self.found
    }

    fn said(self) -> Option<&'static str> {
        let toggles = self.taller && !self.found;
        toggles.then_some(match self.open {
            true => "Show less",
            false => "Show more",
        })
    }
}

fn key(pane: Pane, id: &str) -> String {
    match pane {
        Pane::Timeline => format!("timeline/{id}"),
        Pane::Thread => format!("thread/{id}"),
    }
}

impl Chat {
    pub(crate) fn fold_of(&self, pane: Pane, message: &ChatMessage) -> Fold {
        let key = key(pane, &message.id);
        Fold {
            taller: self.folds.taller.contains(&key),
            open: self.folds.open.contains(&key),
            found: self.find_current() == Some(message.seq),
        }
    }

    fn fold_measured(&mut self, key: String, height: f32, cx: &mut Context<Self>) {
        let taller = height > self.layout.pixels(SHUT_TO_TEN_LINES);
        let changed = match taller {
            true => self.folds.taller.insert(key),
            false => self.folds.taller.remove(&key),
        };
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
}

pub(crate) fn body(
    chat: &Chat,
    pane: Pane,
    message: &ChatMessage,
    column: Div,
    cx: &mut Context<Chat>,
) -> AnyElement {
    let shut = chat.fold_of(pane, message).shut();
    let measured = key(pane, &message.id);
    let heard = cx.listener(move |chat, bounds: &Bounds<Pixels>, _, cx| {
        chat.fold_measured(measured.clone(), f32::from(bounds.size.height), cx);
    });
    let id = format!("chat-message-{}-fold", message.id);
    let measure = sensor(format!("{id}-measure"), column)
        .flex_shrink_0()
        .on_bounds(heard);
    div()
        .id(id.clone())
        .flex()
        .flex_col()
        .when(shut, |body| body.max_h(SHUT_TO_TEN_LINES).overflow_hidden())
        .child(measure)
        .into_any_element()
}

pub(crate) fn toggle(chat: &Chat, pane: Pane, message: &ChatMessage) -> Option<&'static str> {
    chat.fold_of(pane, message).said()
}
