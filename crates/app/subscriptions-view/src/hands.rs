//! What the reader's hand did to the things an agent is at: which of them is picked, the oldest until
//! the reader picks another or that one ends; whether they are laid out one under another; and the
//! room of the title over the cards, which stays as it was for as long as a hand is on them.
use view::design::{Hand, HandOver};
use view::prelude::*;

use crate::Now;

#[derive(Clone, Copy)]
pub(crate) struct TitleRoom {
    pub(crate) tall: Pixels,
    pub(crate) lines: usize,
}

#[derive(Default)]
pub(crate) struct Hands {
    pub(crate) over: HandOver,
    pub(crate) is_laid: bool,
    picked: Option<u64>,
    title_stands: Option<TitleRoom>,
    title_keeps: Option<TitleRoom>,
}

impl Hands {
    pub(crate) fn place(&self, mut held: impl Iterator<Item = u64>) -> usize {
        let picked = self.picked;
        let place = picked.and_then(|picked| held.position(|held| held == picked));
        place.unwrap_or(0)
    }

    pub(crate) fn title_keeps(&self) -> Option<TitleRoom> {
        self.title_keeps
    }

    pub(crate) fn let_go(&mut self) {
        self.over.let_go();
        self.title_keeps = None;
    }

    /// What one hand holds alone is neither laid out nor gone over.
    pub(crate) fn holds_one(&mut self, cx: &mut Context<Self>) {
        let was_laid = std::mem::replace(&mut self.is_laid, false);
        let kept_a_title = self.title_keeps.is_some();
        self.let_go();
        if was_laid | kept_a_title {
            cx.notify();
        }
    }

    fn lay_out_or_gather(&mut self, cx: &mut Context<Self>) {
        self.is_laid = !self.is_laid;
        self.let_go();
        cx.notify();
    }

    fn takes(&mut self, held: &[u64], hand: Hand) -> Took {
        let stood = self.place(held.iter().copied());
        let (place, is_pressed) = match hand {
            Hand::Over(None) => {
                return match self.title_keeps.take() {
                    Some(_) => Took::Draws,
                    None => Took::Nothing,
                };
            }
            Hand::Over(Some(place)) => {
                self.title_keeps = self.title_keeps.or(self.title_stands);
                (place, false)
            }
            Hand::Settled(place) => (place, false),
            Hand::Pressed(place) => (place, true),
        };
        let Some(&at) = held.get(place) else {
            return Took::Nothing;
        };
        match (place == stood, is_pressed) {
            (true, true) => Took::Opens(place),
            (true, false) => Took::Nothing,
            (false, _) => {
                self.picked = Some(at);
                Took::Draws
            }
        }
    }
}

enum Took {
    Nothing,
    Draws,
    Opens(usize),
}

impl Now {
    pub(crate) fn hand_on_work(&mut self, agent: u64, hand: Hand, cx: &mut Context<Self>) {
        let busy = self.work().get().of(agent).cloned();
        let Some((busy, hands)) = busy.zip(self.hands.get(&agent)) else {
            return;
        };
        let held: Vec<u64> = busy.works.iter().map(|work| work.conversation).collect();
        let took = hands.update(cx, |hands, cx| {
            let took = hands.takes(&held, hand);
            if matches!(took, Took::Draws) {
                cx.notify();
            }
            took
        });
        let link = match took {
            Took::Nothing | Took::Draws => None,
            Took::Opens(place) => busy.works[place].link.as_deref(),
        };
        if let Some(link) = link {
            cx.host().open_link(link);
        }
    }

    pub(crate) fn hand_on_the_asleep(
        &mut self,
        asleep: &[(u64, String)],
        hand: Hand,
        cx: &mut Context<Self>,
    ) {
        let held: Vec<u64> = asleep.iter().map(|(account, _)| *account).collect();
        match self.asleep.takes(&held, hand) {
            Took::Nothing => {}
            Took::Draws => cx.notify(),
            Took::Opens(place) => cx.host().open_link(&asleep[place].1),
        }
    }

    pub(crate) fn lay_out_or_gather(&mut self, agent: u64, cx: &mut Context<Self>) {
        if let Some(hands) = self.hands.get(&agent) {
            hands.update(cx, Hands::lay_out_or_gather);
        }
    }

    pub(crate) fn title_stands(
        &mut self,
        agent: u64,
        (tall, line): (Pixels, Pixels),
        cx: &mut Context<Self>,
    ) {
        if let Some(hands) = self.hands.get(&agent) {
            let lines = (tall / line).round() as usize;
            hands.update(cx, |hands, _| {
                hands.title_stands = Some(TitleRoom { tall, lines });
            });
        }
    }
}
