//! The waits the screens say, and what their words need (`working_view::Waits`): each agent's newest,
//! those of the opened conversation, and what holds each drawn piece of work.
use harness_contract::Place;
use view::prelude::*;
use working_view::{Hold, Names, SaysWaits, Waits};

use crate::Agents;
use crate::read::{Card, Roster, Transcript};
use crate::words::place_label;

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
        let roster = self.roster.ready().into_iter();
        let newest = roster
            .flat_map(|roster| &roster.agents)
            .filter_map(|card| card.waits.newest.as_ref());
        let opened = self.transcript.ready().and_then(Option::as_ref);
        let armed = opened.into_iter().flat_map(|shown| &shown.armed);
        let of_agents = newest
            .chain(armed)
            .map(|row| Hold::of(&row.event, &self.chain));
        of_agents.chain(self.work.held().cloned()).collect()
    }
}

pub(crate) fn held_by(hold: &Hold, agent: u64, roster: Option<&Roster>, waits: &Waits) -> String {
    let mut names = Names {
        account: &mut |account| match roster {
            Some(roster) => roster.name(account),
            None => format!("account {account}"),
        },
        place: &|channel| {
            let place = Place::at(channel, None).ok()?;
            Some(place_label(agent, &place, roster))
        },
        waits,
    };
    hold.said(&mut names)
}

pub(crate) fn newest_words(card: &Card, roster: &Roster, waits: &Waits) -> Option<String> {
    let newest = card.waits.newest.as_ref()?;
    let hold = Hold::of(&newest.event, waits.chain());
    let held = held_by(&hold, card.setup.agent, Some(roster), waits);
    Some(match card.waits.count.saturating_sub(1) {
        0 => format!("waits {held}"),
        more => {
            let more = design::plural(more, "more wait", "more waits");
            format!("waits {held} · {more}")
        }
    })
}

pub(crate) fn armed_words(
    shown: &Transcript,
    roster: Option<&Roster>,
    waits: &Waits,
) -> Option<String> {
    let waits_for_nothing = shown.thread.closed || shown.armed.is_empty();
    if waits_for_nothing {
        return None;
    }
    let each: Vec<String> = (shown.armed.iter())
        .map(|row| {
            let hold = Hold::of(&row.event, waits.chain());
            held_by(&hold, row.agent, roster, waits)
        })
        .collect();
    Some(format!("Waits {}", each.join(" · ")))
}
