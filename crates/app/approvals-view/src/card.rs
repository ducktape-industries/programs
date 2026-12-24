//! One request's card: what it asks, how it stands, and the verbs it offers whoever reads. It
//! holds its own read, whose questions stand on the node, so it is read again as its answers move.
use std::cell::RefCell;
use std::rc::Rc;

use view::prelude::*;

use crate::read::{Held, Shown, Source};

pub(crate) const COPY: &str = "approval-copy";

pub(crate) struct CardRead;

impl EventEmitter<CardRead> for Card {}

pub(crate) struct Card {
    pub(crate) n: u64,
    reader: Option<u64>,
    held: Rc<RefCell<Held>>,
    pub(crate) read: Reread<Option<Shown>>,
    pub(crate) answers: design::Answers,
    pub(crate) signed: design::Moves<(), bool>,
    pub(crate) unfolds_origin: bool,
}

impl Card {
    pub(crate) fn open(
        n: u64,
        reader: Option<u64>,
        held: Rc<RefCell<Held>>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut card = Self {
            n,
            reader,
            held,
            read: Reread::default(),
            answers: design::Answers::default(),
            signed: design::Moves::default(),
            unfolds_origin: false,
        };
        card.reread(cx);
        card
    }

    pub(crate) fn read_as(&mut self, reader: Option<u64>, cx: &mut Context<Self>) {
        let offered_verbs = self.reader.is_some();
        self.reader = reader;
        if offered_verbs {
            self.read = Reread::default();
        }
        self.reread(cx);
        cx.notify();
    }

    pub(crate) fn reread(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |card| &mut card.read,
            |card, reading| Source::new(reading, card.held.clone()).shown(card.n, card.reader),
            Self::reread,
            |_, cx| cx.emit(CardRead),
        );
    }

    pub(crate) fn shown(&self) -> Option<&Shown> {
        self.read.ready()?.as_ref()
    }

    pub(crate) fn toggle_origin(&mut self, cx: &mut Context<Self>) {
        self.unfolds_origin = !self.unfolds_origin;
        cx.notify();
    }

    pub(crate) fn copy(&mut self, link: String, cx: &mut Context<Self>) {
        design::copies(link, COPY, |card| &mut card.answers, cx);
    }
}
