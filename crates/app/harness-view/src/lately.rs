//! How much each agent of the list worked lately: its calls in each of the last seven days, the
//! small line its row draws, whose place stands before it is read. The hours counted are over, so a
//! line is read again once an hour and never while its agent works.
use std::collections::BTreeMap;

use harness_contract::{UsageFacet, UsageSum};
use view::prelude::*;
use view::wire::Timing;
use view::{Div, Stateful};

use crate::read::{Card, Roster, page};
use crate::tokens::HOUR;
use crate::ui::{face_at_rest, face_at_work};
use crate::{Agents, Screen, State as Doing, agent_state};

const DAY: u64 = 24 * HOUR;
const DAYS: u64 = 7;

/// Each agent's calls a day, the oldest day first.
type Calls = BTreeMap<u64, Vec<u64>>;

#[derive(Default)]
pub(crate) struct State {
    data: Reread<Calls>,
    asked: Option<(u64, Vec<u64>)>,
    drawn: design::Once<u64>,
}

/// An agent as its row of the list shows it.
pub(crate) struct Listed<'a> {
    pub card: &'a Card,
    pub face: Stateful<Div>,
    pub lately: Option<Stateful<Div>>,
}

async fn load(host: Host, from: u64, agents: Vec<u64>) -> Result<Calls, Error> {
    let of_a_day = |agent: u64| {
        (0..DAYS).map(move |day| UsageSum {
            agent,
            facet: UsageFacet::Whole,
            from: from + day * DAY,
            to: from + (day + 1) * DAY,
        })
    };
    let sums: Vec<UsageSum> = agents.iter().copied().flat_map(of_a_day).collect();
    let (mut calls, mut after) = (Vec::new(), None);
    loop {
        let asked = harness_contract::ask::UsageSums {
            sums: sums.clone(),
            spreads: None,
            page: page(after),
        };
        let rows = host.query(asked).await?.rows;
        calls.extend(rows.items.iter().map(|row| row.stat.calls()));
        match rows.next {
            None => break,
            next => after = next,
        }
    }
    let days = calls.chunks(DAYS as usize).map(<[u64]>::to_vec);
    Ok(agents.into_iter().zip(days).collect())
}

impl Agents {
    fn lists_the_agents(&self) -> bool {
        match self.active_screen() {
            Screen::List => !self.desktop,
            Screen::Stats | Screen::Work | Screen::Subject | Screen::Agent(_) => self.desktop,
            _ => false,
        }
    }

    pub(crate) fn lately_due(&mut self, cx: &mut Context<Self>) {
        let now = self.now / HOUR * HOUR;
        let (Some(from), Some(roster), true) = (
            now.checked_sub(DAYS * DAY),
            self.roster.ready(),
            self.lists_the_agents(),
        ) else {
            return;
        };
        let agents = (roster.agents.iter())
            .filter(|card| identity_contract::view::standing_listed(card.setup.standing))
            .map(|card| card.setup.agent);
        let asked = Some((from, agents.collect()));
        if self.lately.asked == asked {
            return;
        }
        self.lately.asked = asked;
        self.read_lately(cx);
    }

    fn read_lately(&mut self, cx: &mut Context<Self>) {
        let Some((from, agents)) = self.lately.asked.clone() else {
            return;
        };
        cx.reread(
            self,
            |view| &mut view.lately.data,
            move |_, reading| load(reading.host(), from, agents),
            Self::read_lately,
        );
    }

    pub(crate) fn rest_lately(&mut self) {
        if !self.lists_the_agents() {
            self.lately.data.rest();
            self.lately.asked = None;
        }
    }

    pub(crate) fn listed<'a>(
        &self,
        card: &'a Card,
        place: usize,
        size: impl Into<design::Face>,
        roster: &Roster,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Listed<'a> {
        let stands = identity_contract::view::standing_listed(card.setup.standing);
        let face = match stands {
            true => face_at_work(self, (place, card), size, roster, cx, theme),
            false => face_at_rest(self, card, size, cx, theme),
        };
        Listed {
            card,
            face,
            lately: self.lately_line(card, place, theme, cx),
        }
    }

    fn lately_line(
        &self,
        card: &Card,
        place: usize,
        theme: &Theme,
        cx: &App,
    ) -> Option<Stateful<Div>> {
        let agent = card.setup.agent;
        let stands = identity_contract::view::standing_listed(card.setup.standing);
        let id = SharedString::from(format!("agent-{agent}-lately"));
        let read = (self.lately.data.ready()).and_then(|calls| calls.get(&agent));
        let Some(calls) = read else {
            let reads = "Reading its last days";
            return stands.then(|| design::spark(id, reads, &[], theme.faint, None));
        };
        let tone = match agent_state(card) {
            Doing::Working => theme.agent,
            _ => theme.faint,
        };
        let timing = self.lately.drawn.plays(agent, cx).then(|| Timing {
            delay_ms: place as u32 * design::SPARK_STAGGER_MS,
            ..design::SPARKS
        });
        let words = crate::words::called_lately(calls.iter().sum(), DAYS);
        let values: Vec<f64> = calls.iter().map(|calls| *calls as f64).collect();
        Some(design::spark(id, words, &values, tone, timing))
    }
}
