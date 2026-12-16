//! The Stats tab's reads: every agent's usage over the tab's day or week (`UsageByAgent`) and the
//! conversations whose model asks go unanswered now (`AllFinalErrors`), each with its room.
use crate::read::{Rooms, name_rooms, page};
use crate::tokens::{Range, window};
use crate::usage::{Span, Tab};
use crate::{Agents, Screen};
use harness::{AgentUsageStat, FinalError};
use view::prelude::*;

pub(crate) const ROUTE: &str = "stats";

/// A conversation whose model asks go unanswered, with its agent and the room it was opened in.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Failing {
    pub agent: u64,
    pub channel: Option<String>,
    pub error: FinalError,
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

#[derive(Default)]
pub(crate) struct State {
    pub data: Reread<Stats>,
    pub picked: Option<u64>,
    pub plotted: Option<Bounds<Pixels>>,
}

async fn load(host: Host, rooms: Rooms, (from, to): (u64, u64)) -> Result<Stats, Error> {
    let (mut agents, mut complete, mut after) = (Vec::new(), true, None);
    loop {
        let asked = harness::ask::UsageByAgent {
            from,
            to,
            page: page(after),
        };
        let read = host.query(asked).await?;
        complete = complete && read.complete;
        agents.extend(read.rows.items);
        match read.rows.next {
            None => break,
            next => after = next,
        }
    }
    let failing = failing_now(&host, &rooms).await?;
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
        .query_all(|after| harness::ask::AllFinalErrors { page: page(after) })
        .await?;
    placed(host, rooms, errors).await
}

pub(crate) async fn failing_of(
    host: &Host,
    rooms: &Rooms,
    agent: u64,
) -> Result<Vec<Failing>, Error> {
    let errors = host
        .query_all(|after| harness::ask::FinalErrors {
            agent,
            page: page(after),
        })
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
            host.query_all(|after| harness::ask::ThreadPlaces {
                conversations: conversations.clone(),
                page: page(after),
            })
            .await?
        }
    };
    let channels = places.iter().filter_map(|place| place.channel.as_deref());
    name_rooms(host, rooms, channels.collect()).await?;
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
        let now = self.now.get();
        let unread = now == 0 || self.active_screen() != Screen::Stats;
        if unread {
            return;
        }
        let span = window(now, self.tokens.range);
        cx.reread(
            self,
            |view| &mut view.stats.data,
            move |view, cx| load(cx.host(), view.rooms.clone(), span),
            Self::read_stats,
        );
    }

    pub(crate) fn stats_ticked(&mut self, cx: &mut Context<Self>) {
        if self.active_screen() != Screen::Stats {
            return;
        }
        let (_, to) = window(self.now.get(), self.tokens.range);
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
