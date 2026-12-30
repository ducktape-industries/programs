//! What the screens say agents wait for, and what its words need (`working_view::Waits`): the newest
//! work each agent's calls started, that of the opened conversation, and what holds each drawn piece of
//! work.
use harness_contract::{UnderWay, WaitFor};
use store::standings::Standing;
use view::labels::Standings;
use view::prelude::*;
use working_view::{Hold, Line, Names, Stood, Turns, Waits};

use crate::Agents;
use crate::read::{Card, Roster, Transcript};
use crate::told::tell;
use crate::words::Called;

impl Agents {
    pub(crate) fn settle_waits(&mut self, cx: &mut Context<Self>) {
        let holds = self.drawn_holds();
        let chain = self.chain.clone();
        tell(&self.waits, cx, |waits, cx| {
            working_view::follow_waits(waits, &chain, holds, cx);
        });
        let links = self.newest_links();
        let limit = links.len() as u64;
        let of: fn(&mut Standings) -> &mut Standings = |whose_move| whose_move;
        tell(&self.whose_move, cx, |whose_move, cx| {
            whose_move.show(&chain, links, limit, cx, of);
        });
    }

    fn newest_links(&self) -> Vec<String> {
        let roll = self.roll();
        let cards = roll.roster.ready().into_iter().flat_map(Roster::cards);
        cards
            .filter_map(|card| card.under_way.newest.as_ref()?.about.clone())
            .collect()
    }

    fn drawn_holds(&self) -> Vec<Hold> {
        let roll = self.roll();
        let roster = roll.roster.ready().into_iter();
        let newest = roster
            .flat_map(Roster::cards)
            .filter_map(|card| card.under_way.newest.as_ref());
        let opened = self.transcript();
        let under_way = opened.iter().flat_map(|shown| &shown.under_way);
        let of_agents = newest.chain(under_way).map(hold_of);
        let day = self.day();
        let of_the_day = day.rows().filter_map(|row| row.stands.hold());
        (of_agents.chain(self.work().held().cloned()))
            .chain(of_the_day.cloned())
            .chain(self.record().holds())
            .collect()
    }
}

pub(crate) fn hold_of(work: &UnderWay) -> Hold {
    held_by_work(&work.program, work.about.as_deref())
}

/// What an open conversation rests until, which harness only ever answers as work it waits for.
pub(crate) fn waited_for(wait: &WaitFor) -> Option<Hold> {
    match wait {
        WaitFor::Work { program, about } => Some(held_by_work(program, about.as_deref())),
        _ => None,
    }
}

fn held_by_work(program: &str, about: Option<&str>) -> Hold {
    match about {
        Some(link) => Hold::Link(link.to_owned()),
        None => Hold::Words(program.rsplit('/').next().unwrap_or(program).to_owned()),
    }
}

fn named<R>(called: Called, waits: &Waits, say: impl FnOnce(&mut Names) -> R) -> R {
    say(&mut Names {
        account: &mut |account| called.name(account),
        waits,
    })
}

pub(crate) fn held_by(hold: &Hold, called: Called, waits: &Waits) -> String {
    named(called, waits, |names| hold.said(names))
}

/// How a thing an agent made stands, as its program says it, where it says more than that it goes on.
pub(crate) fn made_stands(standing: &Standing, view: &Agents) -> Option<Line> {
    let stood = Stood::of(Some(standing), None, &Turns::default())?;
    let face = |agent| view.faces().of(agent);
    Some(named(view.called(), &view.waits(), |names| {
        Line::of(&stood, names, face, None)
    }))
}

pub(crate) fn newest_words(card: &Card, called: Called, waits: &Waits) -> Option<String> {
    let newest = card.under_way.newest.as_ref()?;
    let held = held_by(&hold_of(newest), called, waits);
    Some(match card.under_way.count.saturating_sub(1) {
        0 => say!(waits_held_in_text, held),
        more => {
            let more = say!(more_waits, more);
            say!(waits_held_more, held, more)
        }
    })
}

pub(crate) fn under_way_words(shown: &Transcript, called: Called, waits: &Waits) -> Option<String> {
    let waits_for_nothing = shown.thread.closed || shown.under_way.is_empty();
    if waits_for_nothing {
        return None;
    }
    let each: Vec<String> = (shown.under_way.iter())
        .map(|work| held_by(&hold_of(work), called, waits))
        .collect();
    Some(say!(waits_each, each = each.join(" · ")))
}
