//! The Stats tab's reads: each agent's usage over the tab's day or week, the hours over (`UsageByAgent`)
//! and the current one (`UsageSums`), the conversations whose model asks go unanswered now with their
//! rooms (`AllFinalErrors`), and its table in the order of a column, laid as its rows or names move.
use crate::read::{Rooms, name_rooms, page};
use crate::tokens::{HOUR, Range, cache_hit};
use crate::told::tell;
use crate::usage::{Interval, Span, Tab, sum};
use crate::work::Stands;
use crate::{Agents, Screen};
use harness_contract::{AgentUsageStat, FinalError, Place, UsageFacet, UsageStat, Wake};
use std::collections::BTreeMap;
use view::prelude::*;

pub(crate) const ROUTE: &str = "stats";

/// A conversation whose model asks go unanswered, with its agent and the room it was opened in.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Failing {
    pub agent: u64,
    pub channel: Option<String>,
    pub error: FinalError,
    pub goes_on: bool,
}

impl Failing {
    pub(crate) fn stands(&self) -> Stands {
        let reason = self.error.text.clone();
        match self.goes_on {
            true => Stands::Again(reason),
            false => Stands::Failing(reason),
        }
    }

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

fn shared(part: u64, whole: u64) -> f64 {
    part as f64 / whole.max(1) as f64
}

impl Column {
    /// The number it reads, which its rows are ordered by; an agent's are by its name.
    pub(crate) fn value(self, stat: &UsageStat) -> f64 {
        match self {
            Column::Agent => 0.,
            Column::Tokens => stat.tokens() as f64,
            Column::HitRate => {
                let (hit, read) = cache_hit(&stat.usage);
                shared(hit, read)
            }
            Column::Turns => stat.responses as f64,
            Column::PerTurn => shared(stat.tokens(), stat.responses),
            Column::Failures => stat.model_failures as f64,
            Column::Compactions => stat.summaries as f64,
        }
    }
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
    /// The rows' places in the order picked.
    arranged: Vec<usize>,
    followed: Option<(u64, u64)>,
    rooms: Rooms,
}

impl State {
    pub(crate) fn of(rooms: Rooms) -> Self {
        Self {
            rooms,
            ..Self::default()
        }
    }

    pub(crate) fn follow(&mut self, span: Option<(u64, u64)>, cx: &mut Context<Self>) {
        if self.followed == span {
            return;
        }
        self.followed = span;
        match span {
            Some(_) => self.read(cx),
            None => self.data.rest(),
        }
    }

    pub(crate) fn read(&mut self, cx: &mut Context<Self>) {
        let Some(span) = self.followed else {
            return;
        };
        cx.reread(
            self,
            |stats| &mut stats.data,
            move |stats, reading| load(reading.host(), stats.rooms.clone(), span),
            Self::read,
        );
    }

    fn agents(&self) -> &[AgentUsageStat] {
        let agents = self.data.ready().map(|stats| stats.agents.as_slice());
        agents.unwrap_or_default()
    }

    fn arrange(&mut self, name: impl Fn(u64) -> String, cx: &mut Context<Self>) {
        let agents = self.agents();
        let mut arranged: Vec<usize> = (0..agents.len()).collect();
        match self.order.by {
            Column::Agent => {
                arranged.sort_by_cached_key(|at| name(agents[*at].agent).to_lowercase());
            }
            by => {
                let value = |at: &usize| by.value(&agents[*at].stat);
                arranged.sort_by(|one, other| value(other).total_cmp(&value(one)));
            }
        }
        if self.order.reversed {
            arranged.reverse();
        }
        if self.arranged != arranged {
            self.arranged = arranged;
            cx.notify();
        }
    }

    pub(crate) fn arranged(&self) -> impl Iterator<Item = &AgentUsageStat> {
        let agents = self.agents();
        self.arranged.iter().filter_map(move |at| agents.get(*at))
    }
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
        failing_now(&host),
    )?;
    let places = failing.iter().filter_map(Failing::place);
    name_rooms(&host, &rooms, places).await?;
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

pub(crate) async fn failing_now(host: &Host) -> Result<Vec<Failing>, Error> {
    let errors = host
        .query_all(|after| harness_contract::ask::AllFinalErrors { page: page(after) })
        .await?;
    placed(host, errors).await
}

async fn placed(host: &Host, errors: Vec<FinalError>) -> Result<Vec<Failing>, Error> {
    let conversations: Vec<u64> = errors.iter().map(|error| error.thread).collect();
    let places = match conversations.is_empty() {
        true => Vec::new(),
        false => {
            host.query_all(|after| harness_contract::ask::OpenedAt {
                conversations: conversations.clone(),
                page: page(after),
            })
            .await?
        }
    };
    let go_on = conversations.iter().map(|thread| goes_on(host, *thread));
    let go_on = futures::future::try_join_all(go_on).await?;
    Ok(errors
        .into_iter()
        .zip(go_on)
        .filter_map(|(error, goes_on)| {
            let place = places
                .iter()
                .find(|place| place.conversation == error.thread)?;
            Some(Failing {
                agent: place.agent,
                channel: place.channel.clone(),
                error,
                goes_on,
            })
        })
        .collect())
}

async fn goes_on(host: &Host, thread: u64) -> Result<bool, Error> {
    let wakes = host
        .query_all(|after| harness_contract::ask::WokenBy {
            thread,
            page: page(after),
        })
        .await?;
    let asks_again = |wake: &Wake| {
        matches!(
            wake,
            Wake::Unseen | Wake::Turn | Wake::Flight | Wake::Retry { .. } | Wake::RetryAfter { .. }
        )
    };
    Ok(wakes.iter().any(asks_again))
}

impl Agents {
    pub(crate) fn stats_open(&mut self, agent: u64, cx: &mut Context<Self>) {
        let span = match self.tokens().range {
            Range::Day => Span::Day,
            Range::Week => Span::Week,
        };
        self.go(Screen::Agent(agent), cx);
        self.usage_span(span, cx);
        self.usage_tab(Tab::Metrics, cx);
    }

    pub(crate) fn stats_ordered(&mut self, column: Column, cx: &mut Context<Self>) {
        tell(&self.stats, cx, |stats, cx| {
            stats.order = stats.order.pressed(column);
            cx.notify();
        });
    }

    /// The table's rows are laid again as they land, as another column is pressed, or as one of the
    /// agents is named otherwise.
    pub(crate) fn arrange_stats(&mut self, cx: &mut Context<Self>) {
        let called = self.called();
        tell(&self.stats, cx, |stats, cx| {
            stats.arrange(|agent| called.name(agent), cx)
        });
    }
}
