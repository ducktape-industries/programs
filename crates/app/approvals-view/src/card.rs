//! One request's card: what it asks, how it stands, and the verbs it offers whoever reads. It
//! holds its own read, whose questions stand on the node, so it is read again as its answers move.
//! Until the first is in it shows the request as the list it was picked from holds it.
use std::cell::RefCell;
use std::rc::Rc;

use view::Rems;
use view::design::{Ladder, space};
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
    pub(crate) unfolds_details: bool,
    /// Whose later requests the reader pressed to have go through unasked.
    agrees_to: Option<u64>,
    /// The most answers it offered at once, whose room stays theirs once one of them is given.
    offered: usize,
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
            unfolds_details: false,
            agrees_to: None,
            offered: 0,
        };
        card.reread(cx);
        card
    }

    pub(crate) fn read_as(&mut self, reader: Option<u64>, cx: &mut Context<Self>) {
        let offered_verbs = self.reader.is_some();
        self.reader = reader;
        self.unfolds_details = false;
        self.by_its_row = None;
        self.agrees_to = None;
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
            |card, reading| {
                let source = Source::new(reading, card.held.clone());
                source.shown(card.n, card.reader, card.agrees_to)
            },
            Self::reread,
            Self::landed,
        );
    }

    /// A press on this card that agrees to whatever `by` asks later was sent, however its answer ended:
    /// where the ops went one after another, that one may have run and the answer have stopped.
    pub(crate) fn agreed(&mut self, n: u64, by: u64, cx: &mut Context<Self>) {
        if self.n == n {
            self.agrees_to = Some(by);
            self.reread(cx);
        }
    }

    fn landed(&mut self, cx: &mut Context<Self>) {
        let offers = self.shown().map_or(0, |shown| shown.actions.len());
        self.offered = self.offered.max(offers);
        cx.emit(CardRead);
    }

    /// The least height its answers stand in: under a finger they stand under each other.
    pub(crate) fn answers_height(&self, ladder: &Ladder) -> Rems {
        match self.offered {
            several if ladder.touch && several > 0 => {
                ladder.control * several as f32 + space::SM * (several - 1) as f32
            }
            _ => design::rem(0.),
        }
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

    pub(crate) fn toggle_details(&mut self, cx: &mut Context<Self>) {
        self.unfolds_details = !self.unfolds_details;
        cx.notify();
    }

    pub(crate) fn toggle_origin(&mut self, cx: &mut Context<Self>) {
        self.unfolds_origin = !self.unfolds_origin;
        cx.notify();
    }
}
