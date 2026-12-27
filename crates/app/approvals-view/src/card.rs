//! One request's card: what it asks, how it stands, and the verbs it offers whoever reads. It
//! holds its own read, whose questions stand on the node, so it is read again as its answers move.
//! Until the first is in it shows the request as the list it was picked from holds it.
use std::cell::RefCell;
use std::rc::Rc;

use view::prelude::*;

use crate::read::{Held, Shown, Source};

pub(crate) struct CardRead;

impl EventEmitter<CardRead> for Card {}

pub(crate) struct Card {
    pub(crate) n: u64,
    reader: Option<u64>,
    held: Rc<RefCell<Held>>,
    pub(crate) read: Reread<Option<Shown>>,
    by_its_row: Option<Shown>,
    pub(crate) signed: design::Moves<(), bool>,
    pub(crate) unfolds_origin: bool,
}

impl Card {
    pub(crate) fn open(
        n: u64,
        reader: Option<u64>,
        held: Rc<RefCell<Held>>,
        by_its_row: Option<Shown>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut card = Self {
            n,
            reader,
            held,
            read: Reread::default(),
            by_its_row,
            signed: design::Moves::default(),
            unfolds_origin: false,
        };
        card.reread(cx);
        card
    }

    pub(crate) fn read_as(&mut self, reader: Option<u64>, cx: &mut Context<Self>) {
        let offered_verbs = self.reader.is_some();
        self.reader = reader;
        self.by_its_row = None;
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

    pub(crate) fn is_being_read(&self) -> bool {
        matches!(&*self.read, Loadable::Idle | Loadable::Loading(_))
    }

    pub(crate) fn shown(&self) -> Option<&Shown> {
        self.read.ready()?.as_ref()
    }

    pub(crate) fn drawn(&self) -> Option<&Shown> {
        match &*self.read {
            Loadable::Idle | Loadable::Loading(_) => self.by_its_row.as_ref(),
            _ => self.shown(),
        }
    }

    pub(crate) fn toggle_origin(&mut self, cx: &mut Context<Self>) {
        self.unfolds_origin = !self.unfolds_origin;
        cx.notify();
    }
}
