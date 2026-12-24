//! The waits the screens say, and what their words need (`working_view::Waits`): each agent's newest,
//! those of the opened conversation, and what holds each drawn piece of work.
use harness_contract::Place;
use store::standings::Standing;
use view::prelude::*;
use working_view::{Hold, Line, Names, SaysWaits, Stood, Turns, Waits};

use crate::Agents;
use crate::read::{Card, Roster, Transcript};
use crate::words::{Called, place_label};

impl SaysWaits for Agents {
    fn waits(&mut self) -> &mut Waits {
        &mut self.waits
    }
}

impl Agents {
    pub(crate) fn settle_waits(&mut self, cx: &mut Context<Self>) {
        let holds = self.drawn_holds();
        let chain = self.chain.clone();
        working_view::follow_waits(self, &chain, holds, cx);
    }

    fn drawn_holds(&self) -> Vec<Hold> {
        let roll = self.roll();
        let roster = roll.roster.ready().into_iter();
        let newest = roster
            .flat_map(Roster::cards)
            .filter_map(|card| card.waits.newest.as_ref());
        let opened = self.transcript();
        let armed = opened.iter().flat_map(|shown| &shown.armed);
        let of_agents = newest
            .chain(armed)
            .map(|row| Hold::of(&row.event, &self.chain));
        let day = self.day();
        let of_the_day = day.rows().filter_map(|row| row.stands.hold());
        (of_agents.chain(self.work().held().cloned()))
            .chain(of_the_day.cloned())
            .chain(self.record().holds())
            .collect()
    }
}

fn named<R>(agent: u64, called: Called, waits: &Waits, say: impl FnOnce(&mut Names) -> R) -> R {
    say(&mut Names {
        account: &mut |account| called.name(account),
        place: &|channel| {
            let place = Place::at(channel, None).ok()?;
            Some(place_label(agent, &place, called))
        },
        waits,
    })
}

pub(crate) fn held_by(hold: &Hold, agent: u64, called: Called, waits: &Waits) -> String {
    named(agent, called, waits, |names| hold.said(names))
}

/// How a thing an agent made stands, as its program says it, where it says more than that it goes on.
pub(crate) fn made_stands(standing: &Standing, agent: u64, view: &Agents) -> Option<Line> {
    let stood = Stood::of(Some(standing), None, &Turns::default(), &view.chain)?;
    let face = |agent| view.faces().of(agent);
    Some(named(agent, view.called(), &view.waits, |names| {
        Line::of(&stood, names, face, None)
    }))
}

pub(crate) fn newest_words(card: &Card, called: Called, waits: &Waits) -> Option<String> {
    let newest = card.waits.newest.as_ref()?;
    let hold = Hold::of(&newest.event, waits.chain());
    let held = held_by(&hold, card.setup.agent, called, waits);
    Some(match card.waits.count.saturating_sub(1) {
        0 => format!("waits {held}"),
        more => {
            let more = design::plural(more, "more wait", "more waits");
            format!("waits {held} · {more}")
        }
    })
}

pub(crate) fn armed_words(shown: &Transcript, called: Called, waits: &Waits) -> Option<String> {
    let waits_for_nothing = shown.thread.closed || shown.armed.is_empty();
    if waits_for_nothing {
        return None;
    }
    let each: Vec<String> = (shown.armed.iter())
        .map(|row| {
            let hold = Hold::of(&row.event, waits.chain());
            held_by(&hold, row.agent, called, waits)
        })
        .collect();
    Some(format!("Waits {}", each.join(" · ")))
}
