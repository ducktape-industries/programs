//! The Stats tab's reads: every agent's usage over the tab's day or week (`UsageByAgent`) and the
//! conversations whose model asks go unanswered now (`AllFinalErrors`), each with its room; a
//! write reads again the sums of the agents, or the conversations, it names.
use crate::read::{Rooms, name_rooms, named, page};
use crate::tokens::{Range, window};
use crate::usage::{Span, Tab, sums};
use crate::{Agents, Screen};
use harness_contract::{
    AgentUsageStat, FinalError, SessionRow, UsageFacet, UsageStat, UsageSum, Written,
};
use std::collections::BTreeSet;
use view::prelude::*;

pub(crate) const ROUTE: &str = "stats";

/// A conversation whose model asks go unanswered, with its agent and the room it was opened in.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Failing {
    pub agent: u64,
    pub channel: Option<String>,
    pub error: FinalError,
}

/// A conversation by number, with its final error while it has one.
pub(crate) type Standing = (u64, Option<Failing>);

// puts a conversation's error where harness lists it, by agent and number, or takes it out
pub(crate) fn put_failing(held: &mut Vec<Failing>, (thread, failing): Standing) -> bool {
    let at = held.iter().position(|held| held.error.thread == thread);
    let was = at.map(|at| held.remove(at));
    let moved = was != failing;
    if let Some(failing) = failing {
        let place = (failing.agent, thread);
        let at = held.partition_point(|held| (held.agent, held.error.thread) < place);
        held.insert(at, failing);
    }
    moved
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

/// What blocks wrote that the tab shows, gathered until it is read.
#[derive(Default)]
pub(crate) struct Moved {
    agents: BTreeSet<u64>,
    failing: BTreeSet<u64>,
}

impl Moved {
    fn is_empty(&self) -> bool {
        self.agents.is_empty() && self.failing.is_empty()
    }
}

struct Read {
    sums: Vec<AgentUsageStat>,
    complete: Option<bool>,
    failing: Vec<Standing>,
}

impl Stats {
    fn take(&mut self, read: Read) {
        for sum in read.sums {
            self.agents.retain(|held| held.agent != sum.agent);
            if sum.stat != UsageStat::default() {
                let at = (self.agents).partition_point(|held| held.agent < sum.agent);
                self.agents.insert(at, sum);
            }
        }
        self.complete = read.complete.unwrap_or(self.complete);
        for standing in read.failing {
            put_failing(&mut self.failing, standing);
        }
    }
}

async fn read(
    host: Host,
    rooms: Rooms,
    (from, to): (u64, u64),
    agents: Vec<u64>,
    failing: Vec<u64>,
) -> Result<Read, Error> {
    let (sums, complete) = match agents.is_empty() {
        true => (Vec::new(), None),
        false => {
            let asked = agents.iter().map(|agent| UsageSum {
                agent: *agent,
                facet: UsageFacet::Whole,
                from,
                to,
            });
            let (rows, complete) = sums(&host, asked.collect(), false).await?;
            let sums = (agents.iter().zip(rows)).map(|(agent, row)| AgentUsageStat {
                agent: *agent,
                stat: row.stat,
            });
            (sums.collect(), Some(complete))
        }
    };
    let failing = match failing.is_empty() {
        true => Vec::new(),
        false => {
            let rows = named(&host, failing).await?;
            failing_in(&host, &rooms, &rows).await?
        }
    };
    Ok(Read {
        sums,
        complete,
        failing,
    })
}

#[derive(Default)]
pub(crate) struct State {
    pub data: Reread<Stats>,
    pub moved: Moved,
    pub reading: Option<Task<()>>,
    pub picked: Option<u64>,
    pub plotted: Option<Bounds<Pixels>>,
}

async fn load(host: Host, rooms: Rooms, (from, to): (u64, u64)) -> Result<Stats, Error> {
    let (mut agents, mut complete, mut after) = (Vec::new(), true, None);
    loop {
        let asked = harness_contract::ask::UsageByAgent {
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
        .query_all(|after| harness_contract::ask::AllFinalErrors { page: page(after) })
        .await?;
    placed(host, rooms, errors).await
}

// the final error of each conversation read by number
pub(crate) async fn failing_in(
    host: &Host,
    rooms: &Rooms,
    rows: &[SessionRow],
) -> Result<Vec<Standing>, Error> {
    let errors = rows.iter().filter_map(|row| row.error.clone()).collect();
    let mut failing = placed(host, rooms, errors).await?;
    let standing = rows.iter().map(|row| {
        let thread = row.session.row.id;
        let at = failing.iter().position(|held| held.error.thread == thread);
        (thread, at.map(|at| failing.swap_remove(at)))
    });
    Ok(standing.collect())
}

// every failing conversation of an agent whose card is read for the first time
pub(crate) async fn failing_of(
    host: &Host,
    rooms: &Rooms,
    agent: u64,
) -> Result<Vec<Failing>, Error> {
    let errors = host
        .query_all(|after| harness_contract::ask::FinalErrors {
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
            host.query_all(|after| harness_contract::ask::ThreadPlaces {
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
        self.stats.reading = None;
        self.stats.moved = Moved::default();
        cx.reread_then(
            self,
            |view| &mut view.stats.data,
            move |view, cx| load(cx.host(), view.rooms.clone(), span),
            Self::read_stats,
            Self::read_stats_moved,
        );
    }

    pub(crate) fn stats_written(&mut self, written: &[Written], cx: &mut Context<Self>) {
        let mut answered = false;
        for wrote in written {
            match wrote {
                Written::Usage {
                    agent,
                    facet: UsageFacet::Whole,
                    ..
                } => {
                    self.stats.moved.agents.insert(*agent);
                }
                Written::Usage {
                    facet: UsageFacet::Model { .. },
                    ..
                } => answered = true,
                Written::FinalError { thread, .. } => {
                    self.stats.moved.failing.insert(*thread);
                }
                _ => {}
            }
        }
        if answered {
            self.read_tokens(cx);
        }
        self.read_stats_moved(cx);
    }

    fn read_stats_moved(&mut self, cx: &mut Context<Self>) {
        let nothing_to_read_now = self.stats.reading.is_some() || self.stats.moved.is_empty();
        if nothing_to_read_now {
            return;
        }
        let span = match &*self.stats.data {
            Loadable::Ready(held) => (held.from, held.to),
            Loadable::Loading(_) | Loadable::Reloading(..) => return,
            Loadable::Idle | Loadable::Failed(_) => return self.read_stats(cx),
        };
        let moved = std::mem::take(&mut self.stats.moved);
        let agents = moved.agents.iter().copied().collect();
        let failing = moved.failing.iter().copied().collect();
        let read = read(cx.host(), self.rooms.clone(), span, agents, failing);
        self.stats.reading = Some(cx.land(read, move |view, read, cx| {
            view.stats.reading = None;
            match read {
                Ok(read) => {
                    if let Some(held) = view.stats.data.ready_mut() {
                        held.take(read);
                        cx.notify();
                    }
                    view.read_stats_moved(cx);
                }
                Err(refusal) => {
                    view.stats.moved.agents.extend(moved.agents);
                    view.stats.moved.failing.extend(moved.failing);
                    cx.log_refused("the agents' usage", &refusal);
                }
            }
        }));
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
