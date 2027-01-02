//! An agent as its row of the list shows it, and how much it worked lately: its calls in each of the
//! last seven days, whose place stands before they are read. The hours counted are over, so they are
//! read again once an hour and never while an agent works.
use std::collections::BTreeMap;

use harness_contract::{UsageFacet, UsageSum};
use view::Div;
use view::design::{Ladder, Rim, space};
use view::faces::Worn;
use view::prelude::*;
use view::wire::Timing;

use crate::links::page_link;
use crate::read::{Card, page};
use crate::roll::{Roll, Whom};
use crate::tokens::HOUR;
use crate::words::{agent_sentence_topic, last_moved};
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

/// All that the row of an agent is drawn from: it is drawn again only as some of it moves.
#[derive(Clone, PartialEq)]
pub(crate) struct Listed {
    pub agent: u64,
    pub name: String,
    pub state: Doing,
    pub activity: Option<String>,
    /// When it last moved, once it has.
    pub moved: Option<u64>,
    pub worn: Worn,
    pub rim: Option<Rim>,
    pub link: Option<String>,
    lately: Option<Lately>,
}

/// Its calls on each of the last days, once they are read, and how the line of them comes up.
#[derive(Clone, PartialEq)]
struct Lately {
    calls: Option<Vec<u64>>,
    timing: Option<Timing>,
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

pub(crate) fn stands(card: &Card) -> bool {
    card.setup.standing != identity_role::Standing::Revoked
}

impl Roll {
    pub(crate) fn draw(&mut self, drawn: Whom, cx: &mut Context<Self>) {
        self.drawn = drawn;
        self.follow_external(cx);
        if drawn == Whom::Every {
            return self.lately_due(cx);
        }
        self.lately.data.rest();
        self.lately.asked = None;
    }

    pub(crate) fn lately_due(&mut self, cx: &mut Context<Self>) {
        let now = self.now / HOUR * HOUR;
        let (Some(from), Some(roster), true) = (
            now.checked_sub(DAYS * DAY),
            self.roster.ready(),
            self.drawn == Whom::Every,
        ) else {
            return;
        };
        let agents = (roster.cards())
            .filter(|card| stands(card))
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
            |roll| &mut roll.lately.data,
            move |_, reading| load(reading.host(), from, agents),
            Self::read_lately,
        );
    }
}

impl Agents {
    fn lists_the_agents(&self) -> bool {
        let screen = self.active_screen();
        match self.desktop {
            true => screen.is_beside_the_agents(),
            false => screen == Screen::List,
        }
    }

    pub(crate) fn draws_of_the_roll(&self) -> Whom {
        match self.lists_the_agents() {
            true => Whom::Every,
            false => self.agent_of_the_page(),
        }
    }

    fn agent_of_the_page(&self) -> Whom {
        let opened = self.transcript().map(|shown| shown.thread.agent);
        Whom::One(self.screen.agent().or(opened))
    }

    pub(crate) fn rests_on(&self) -> Whom {
        match self.active_screen() {
            Screen::Agent(_) | Screen::Thread(_) | Screen::Part(..) | Screen::Usage(_) => {
                self.draws_of_the_roll()
            }
            _ => Whom::Every,
        }
    }

    pub(crate) fn external_row(&self, account: &identity_role::Known) -> Listed {
        let agent = account.number;
        let paused = account.standing == identity_role::Standing::Suspended;
        Listed {
            agent,
            name: account.name.clone(),
            state: if paused {
                Doing::Suspended
            } else {
                Doing::External
            },
            activity: None,
            moved: None,
            worn: self.faces().stirring(agent, None),
            rim: None,
            link: page_link(&self.chain, &agent.to_string()),
            lately: None,
        }
    }

    /// Asked of each agent the list draws, in the order it draws them.
    pub(crate) fn listed(&self, roll: &Roll, card: &Card, place: usize, cx: &App) -> Listed {
        let agent = card.setup.agent;
        let (rim, stirs) = self.at_work(card, Some(place), cx);
        Listed {
            agent,
            name: card.name.clone(),
            state: agent_state(card),
            activity: Some(agent_sentence_topic(card, self.called(), &self.waits())),
            moved: last_moved(card),
            worn: self.faces().stirring(agent, stirs),
            rim,
            link: page_link(&self.chain, &agent.to_string()),
            lately: roll.lately.of(card, place, cx),
        }
    }
}

impl State {
    fn of(&self, card: &Card, place: usize, cx: &App) -> Option<Lately> {
        let agent = card.setup.agent;
        let calls = self.data.ready().and_then(|calls| calls.get(&agent));
        if calls.is_none() && !stands(card) {
            return None;
        }
        let comes_up = calls.is_some() && self.drawn.plays(agent, cx);
        let timing = comes_up.then(|| design::sparks_in_turn(place));
        Some(Lately {
            calls: calls.cloned(),
            timing,
        })
    }
}

impl Listed {
    pub(crate) fn row_id(&self) -> String {
        format!("agent-{}", self.agent)
    }

    pub(crate) fn said(&self) -> String {
        let agent = self.agent;
        self.activity
            .clone()
            .unwrap_or_else(|| say!(account_agent, agent))
    }

    pub(crate) fn called_lately(&self) -> Option<String> {
        let lately = self.lately.as_ref()?;
        Some(match &lately.calls {
            Some(calls) => crate::words::called_lately(calls.iter().sum(), DAYS),
            None => say!(reading_its_last_days).to_owned(),
        })
    }

    pub(crate) fn lately(&self, theme: &Theme, ladder: &Ladder) -> Option<Div> {
        let Lately { calls, timing } = self.lately.as_ref()?;
        let id = format!("agent-{}-lately", self.agent);
        let words = self.called_lately()?;
        let row = div().flex().flex_wrap().items_center().gap_x(space::SM);
        let Some(calls) = calls else {
            return Some(row.child(design::spark(id, words, &[], theme.faint, None)));
        };
        let count = div()
            .min_w_0()
            .max_w_full()
            .whitespace_normal()
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .child(words.clone());
        if calls.iter().all(|count| *count == 0) {
            return Some(row.child(count.id(id)));
        }
        let tone = match self.state {
            Doing::Working => theme.highlight,
            _ => theme.faint,
        };
        let values: Vec<f64> = calls.iter().map(|calls| *calls as f64).collect();
        let line = design::spark(id, words, &values, tone, timing.clone());
        Some(row.child(count).child(line))
    }
}
