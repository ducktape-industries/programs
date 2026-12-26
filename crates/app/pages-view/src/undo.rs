//! Undo on the open page: the keys that ask for it once the field they went down in has nothing of
//! its own left, and where the page and the keyboard go when a step was taken back or made again
//! (`doc/past.rs`).
use view::prelude::*;

use crate::Pages;
use crate::doc::{Lands, Way};
use crate::pointer::Selection;
use crate::unsent::{Key, Saving};

const ASKS: [(&str, Way); 5] = [
    ("cmd-z", Way::Back),
    ("ctrl-z", Way::Back),
    ("cmd-shift-z", Way::Again),
    ("ctrl-shift-z", Way::Again),
    ("ctrl-y", Way::Again),
];

pub(crate) fn keys() -> [&'static str; 5] {
    ASKS.map(|(keys, _)| keys)
}

pub(crate) fn asked_by(event: &KeyDownEvent) -> Option<Way> {
    let pressed = &event.keystroke;
    let is_pressed = |keys: &'static str| {
        let asked = view::Keystroke::parse(keys);
        asked.is_ok_and(|asked| (&asked.key, asked.modifiers) == (&pressed.key, pressed.modifiers))
    };
    let mut asked = ASKS.into_iter().filter(|(keys, _)| is_pressed(keys));
    asked.next().map(|(_, way)| way)
}

impl Pages {
    pub(crate) fn notes_the_step(&mut self) {
        if let Some(key) = self.open_key() {
            self.notes_the_step_on(key);
        }
    }

    pub(crate) fn notes_the_step_on(&mut self, key: Key) {
        let in_hand = self.in_hand(key);
        let drawn = self.held(key).map(|doc| doc.record(in_hand));
        if self.is_open(key) {
            drawn
                .into_iter()
                .flatten()
                .for_each(|drawn| self.shows(drawn));
        }
    }

    pub(crate) fn take_back(&mut self, way: Way, window: &mut Window, cx: &mut Context<Self>) {
        let in_hand = self.open_page.focus.in_hand(self.host_takes_in);
        let Some(doc) = &mut self.doc else { return };
        let (drawn, lands) = doc.take_back(way, in_hand);
        for drawn in drawn {
            self.shows(drawn);
        }
        cx.notify();
        let Some(lands) = lands else { return };
        self.open_page.menu = None;
        self.open_page.folding = None;
        self.open_page.struck.clear();
        if let Some(doc) = &mut self.doc {
            doc.saving = Saving::Edited;
        }
        self.save(cx);
        self.goes_to_the_step(lands, window, cx);
    }

    fn goes_to_the_step(&mut self, lands: Lands, window: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = &mut self.doc else { return };
        match lands {
            Lands::Chosen(came) => {
                came.iter().for_each(|block| doc.unfold_to(*block));
                let order = doc.order().into_iter();
                let came: Vec<u64> = order.filter(|id| came.contains(id)).collect();
                if let Some((first, last)) = came.first().copied().zip(came.last().copied()) {
                    let chosen = Selection::new(first, last, came).by_keys();
                    self.selects(chosen, window, cx);
                    self.aim_at_selected();
                }
            }
            Lands::Caret(place, at) => {
                doc.unfold_to(place.row());
                let goes_there = doc.caret_at(place, at);
                let is_drawn = doc.draws_a_field_of(place.words(), Some(place.row()));
                if let Some(goes_there) = goes_there.filter(|_| is_drawn) {
                    window.dispatch(goes_there);
                }
                self.open_page.selected.clear();
                self.focus_words(place, window);
            }
            Lands::Stays(block) => {
                let line = block.and_then(|block| doc.line_of(block));
                if let Some(line) = line {
                    self.open_page.listed.aim(line);
                }
            }
        }
    }
}
