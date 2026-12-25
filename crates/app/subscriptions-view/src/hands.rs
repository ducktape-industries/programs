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

pub(crate) struct Soon<What>(Option<(What, bool)>);

impl<What> Default for Soon<What> {
    fn default() -> Self {
        Self(None)
    }
}

impl<What: Copy> Soon<What> {
    pub(crate) fn begin(&mut self, what: What) {
        self.0 = Some((what, false));
    }

    pub(crate) fn drawn(&mut self) -> Option<What> {
        let (what, was_drawn) = self.0.take()?;
        self.0 = (!was_drawn).then_some((what, true));
        Some(what)
    }
}

impl Now {
    pub(crate) fn hand_on_work(&mut self, agent: u64, hand: Hand, cx: &mut Context<Self>) {
        let busy = self.at_work.busy().into_iter().flatten();
        let Some(busy) = busy.into_iter().find(|busy| busy.agent == agent) else {
            return;
        };
        let held: Vec<u64> = busy.works.iter().map(|work| work.conversation).collect();
        let took = self.hands.entry(agent).or_default().takes(&held, hand);
        let link = match took {
            Took::Nothing => return,
            Took::Draws => {
                self.settles.begin(agent);
                return cx.notify();
            }
            Took::Opens(place) => busy.works[place].link.clone(),
        };
        if let Some(link) = link {
            cx.host().open_link(&link);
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
        let hands = self.hands.entry(agent).or_default();
        hands.is_laid = !hands.is_laid;
        hands.let_go();
        self.settles = Soon::default();
        self.lays.begin(agent);
        cx.notify();
    }

    pub(crate) fn title_stands(&mut self, agent: u64, tall: Pixels, line: Pixels) {
        if let Some(hands) = self.hands.get_mut(&agent) {
            let lines = (tall / line).round() as usize;
            hands.title_stands = Some(TitleRoom { tall, lines });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_just_moved_is_told_to_two_renders_and_no_more() {
        let mut soon = Soon::default();
        assert_eq!(soon.drawn(), None);
        soon.begin(21);
        assert_eq!(
            [soon.drawn(), soon.drawn(), soon.drawn()],
            [Some(21), Some(21), None]
        );
        soon.begin(21);
        soon.drawn();
        soon.begin(66);
        assert_eq!(
            [soon.drawn(), soon.drawn(), soon.drawn()],
            [Some(66), Some(66), None]
        );
    }
}
