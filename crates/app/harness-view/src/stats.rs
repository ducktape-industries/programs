//! The Stats tab's reads: each agent's usage over the tab's day or week, the hours over (`UsageByAgent`)
//! and the current one (`UsageSums`), the conversations whose model asks go unanswered now with their
//! rooms (`AllFinalErrors`), and the columns its table is read and ordered by.
use crate::read::{Rooms, name_rooms, page};
use crate::tokens::{HOUR, Range, window};
use crate::usage::{Interval, Span, Tab, sum};
use crate::{Agents, Screen};
use harness_contract::{AgentUsageStat, FinalError, Place, UsageFacet, UsageStat};
use std::collections::BTreeMap;
use view::prelude::*;

pub(crate) const ROUTE: &str = "stats";

/// A conversation whose model asks go unanswered, with its agent and the room it was opened in.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Failing {
    pub agent: u64,
    pub channel: Option<String>,
    pub error: FinalError,
}

impl Failing {
    pub(crate) fn place(&self) -> Option<Place> {
        Place::at(self.channel.as_deref()?, None).ok()
    }
}

/// What the tab shows of the hours in `[from, to)`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Stats {
    pub from: u64,
    pub to: u64,
    pub agents: Vec<AgentUsageStat>,
    pub complete: bool,
    pub failing: Vec<Failing>,
}

impl Stats {
    pub(crate) fn span(&self) -> u64 {
        self.to - self.from
    }
}

/// A column of the table of agents.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum Column {
    Agent,
    #[default]
    Tokens,
    HitRate,
    Turns,
    PerTurn,
    Failures,
    Compactions,
}

/// What the table is ordered by: names from A, numbers from the highest, or either way reversed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Order {
    pub by: Column,
    pub reversed: bool,
}

impl Order {
    fn pressed(self, column: Column) -> Order {
        Order {
            by: column,
            reversed: self.by == column && !self.reversed,
        }
    }
}

/// A number as its cell shows it: one whose words stay has not moved.
#[derive(Clone, Debug)]
pub(crate) struct Reads {
    pub words: String,
    pub value: f64,
}

impl PartialEq for Reads {
    fn eq(&self, other: &Self) -> bool {
        self.words == other.words
    }
}

#[derive(Default)]
pub(crate) struct State {
    pub data: Reread<Stats>,
    pub order: Order,
    pub moves: design::Moves<(u64, u64, Column), Reads>,
    pub picked: Option<u64>,
    pub plotted: Option<Bounds<Pixels>>,
}

async fn by_agent(
    host: &Host,
    from: u64,
    to: u64,
) -> Result<(BTreeMap<u64, UsageStat>, bool), Error> {
    let (mut agents, mut complete, mut after) = (BTreeMap::new(), true, None);
    loop {
        let asked = harness_contract::ask::UsageByAgent {
            from,
            to,
            page: page(after),
        };
        let read = host.query(asked).await?;
        complete = complete && read.complete;
        agents.extend(read.rows.items.into_iter().map(|row| (row.agent, row.stat)));
        match read.rows.next {
            None => return Ok((agents, complete)),
            next => after = next,
        }
    }
}

async fn load(host: Host, rooms: Rooms, (from, to): (u64, u64)) -> Result<Stats, Error> {
    let current = Interval {
        from: to - HOUR,
        to,
    };
    let ((mut agents, complete), listed, failing) = futures::try_join!(
        by_agent(&host, from, current.from),
        host.query_all(|after| harness_contract::ask::Agents { page: page(after) }),
        failing_now(&host, &rooms),
    )?;
    for agent in listed {
        agents.entry(agent).or_default();
    }
    let spent = agents.keys().map(|agent| {
        let spent = sum(&host, *agent, UsageFacet::Whole, current, false);
        async move { Ok::<_, Error>((*agent, spent.await?)) }
    });
    for (agent, spent) in futures::future::try_join_all(spent).await? {
        agents.entry(agent).or_default().merge(&spent);
    }
    let agents = (agents.into_iter())
        .filter(|(_, stat)| *stat != UsageStat::default())
        .map(|(agent, stat)| AgentUsageStat { agent, stat })
        .collect();
    Ok(Stats {
        from,
        to,
        agents,
        complete,
        failing,
    })
}

pub(crate) async fn failing_now(host: &Host, rooms: &Rooms) -> Result<Vec<Failing>, Error> {
    let errors = host
        .query_all(|after| harness_contract::ask::AllFinalErrors { page: page(after) })
        .await?;
    placed(host, rooms, errors).await
}

async fn placed(
    host: &Host,
    rooms: &Rooms,
    errors: Vec<FinalError>,
) -> Result<Vec<Failing>, Error> {
    let conversations: Vec<u64> = errors.iter().map(|error| error.thread).collect();
    let places = match conversations.is_empty() {
        true => Vec::new(),
        false => {
            host.query_all(|after| harness_contract::ask::ThreadPlaces {
                conversations: conversations.clone(),
                page: page(after),
            })
            .await?
        }
    };
    let bound = places
        .iter()
        .filter_map(|place| Place::at(place.channel.as_deref()?, None).ok());
    name_rooms(host, rooms, bound).await?;
    Ok(errors
        .into_iter()
        .filter_map(|error| {
            let place = places
                .iter()
                .find(|place| place.conversation == error.thread)?;
            Some(Failing {
                agent: place.agent,
                channel: place.channel.clone(),
                error,
            })
        })
        .collect())
}

impl Agents {
    pub(crate) fn read_stats(&mut self, cx: &mut Context<Self>) {
        let now = self.now;
        let unread = now == 0 || self.active_screen() != Screen::Stats;
        if unread {
            return;
        }
        let span = window(now, self.tokens.range);
        cx.reread(
            self,
            |view| &mut view.stats.data,
            move |view, reading| load(reading.host(), view.rooms.clone(), span),
            Self::read_stats,
        );
    }

    pub(crate) fn stats_ticked(&mut self, cx: &mut Context<Self>) {
        if self.active_screen() != Screen::Stats {
            return;
        }
        let (_, to) = window(self.now, self.tokens.range);
        let due = match &*self.stats.data {
            Loadable::Idle => true,
            Loadable::Ready(stats) => stats.to != to,
            _ => false,
        };
        if due {
            self.read_stats(cx);
        }
    }

    pub(crate) fn stats_open(&mut self, agent: u64, cx: &mut Context<Self>) {
        let span = match self.tokens.range {
            Range::Day => Span::Day,
            Range::Week => Span::Week,
        };
        self.go(Screen::Agent(agent), cx);
        self.usage_span(span, cx);
        self.usage_tab(Tab::Metrics, cx);
    }

    pub(crate) fn stats_ordered(&mut self, column: Column, cx: &mut Context<Self>) {
        self.stats.order = self.stats.order.pressed(column);
        cx.notify();
    }

    pub(crate) fn stats_picked(&mut self, picked: Option<u64>, cx: &mut Context<Self>) {
        let hour = picked.map(|time| time / crate::tokens::HOUR * crate::tokens::HOUR);
        if self.stats.picked != hour {
            self.stats.picked = hour;
            cx.notify();
        }
    }

    pub(crate) fn stats_plotted(&mut self, bounds: Bounds<Pixels>, cx: &mut Context<Self>) {
        if self.stats.plotted != Some(bounds) {
            self.stats.plotted = Some(bounds);
            cx.notify();
        }
    }
}
