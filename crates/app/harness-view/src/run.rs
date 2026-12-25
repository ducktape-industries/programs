//! One conversation as far as it is read: how it stands, what was said in it, what it made, and how
//! many steps it had taken by the times a page draws.
use harness_contract::{Asking, FinalError, PageRequest, StepsBy, ThreadRow, UnderWay};
use view::Paged;
use view::prelude::*;

use crate::moments::{ASKED, MADE, SAID, Told, is_to_come, links, noted, paged};
use crate::record::State;
use crate::slot::Slot;
use crate::spoken::{Ask, Post, Spoken, answer, newest_ask, spoken};
use crate::steps::{BY_NOW, Steps, by};

const PAGE: u64 = 40;
const FEW: u64 = 12;
const HELD: u64 = 20;

/// How much of a conversation what draws it needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Depth {
    /// What was said in it last.
    Words,
    /// How it stands besides.
    Row,
    /// All that was said, a page at a time, and what it made.
    Page,
}

/// What harness says of a conversation now.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Bearing {
    pub row: ThreadRow,
    pub runs_on: bool,
    pub link: Option<String>,
    pub under_way: Vec<UnderWay>,
    pub failed: Option<FinalError>,
    pub asks_again_by_itself: bool,
    pub by_now: Option<StepsBy>,
}

impl Bearing {
    pub(crate) fn works(&self) -> bool {
        self.runs_on || is_asking(&self.row)
    }

    pub(crate) fn runs_a_tool(&self) -> bool {
        self.runs_on || self.row.asking == Asking::Running
    }
}

fn is_asking(row: &ThreadRow) -> bool {
    !row.closed && row.asking != Asking::Idle
}

async fn runs_on(host: &Host, row: &ThreadRow) -> Result<bool, Error> {
    if row.closed || is_asking(row) {
        return Ok(false);
    }
    let turns = harness_contract::ask::TurnsNow {
        conversations: vec![row.id],
    };
    Ok(!host.query(turns).await?.is_empty())
}

async fn bearing(host: Host, thread: u64) -> Result<Option<Bearing>, Error> {
    let Some(row) = host.query(harness_contract::ask::Thread { thread }).await? else {
        return Ok(None);
    };
    let link = harness_contract::ask::LinksOf {
        conversations: vec![thread],
        page: PageRequest::first(1),
    };
    let under_way = harness_contract::ask::UnderWay {
        thread,
        page: PageRequest::first(HELD),
    };
    let (runs_on, links, under_way, failed, by_now) = futures::try_join!(
        runs_on(&host, &row),
        host.query(link),
        host.query(under_way),
        host.query(harness_contract::ask::FinalError { thread }),
        by(host.clone(), thread, vec![BY_NOW]),
    )?;
    let asks_again_by_itself = match failed {
        Some(_) => crate::stats::goes_on(&host, thread).await?,
        None => false,
    };
    Ok(Some(Bearing {
        row,
        runs_on,
        link: links.items.into_iter().next().map(|(_, link)| link),
        under_way: under_way.items,
        failed,
        asks_again_by_itself,
        by_now: by_now.and_then(|by| by.into_iter().next()),
    }))
}

/// What a call that writes answered, and when.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Made {
    pub time: u64,
    pub links: Vec<String>,
}

type Moments = Paged<Told, State>;

/// What was derived of it stands while its page rests, and is read on from there.
#[derive(Default)]
pub(crate) struct Run {
    pub bearing: Slot<Option<Bearing>>,
    pub said: Option<Moments>,
    limit: u64,
    made_in: Option<Moments>,
    asks: Option<Moments>,
    pub steps: Steps,
    pub spoken: Vec<Spoken>,
    pub made: Vec<Made>,
    pub asked: Vec<Spoken>,
}

fn rows(moments: &Option<Moments>) -> Option<&[Told]> {
    let moments = moments.as_ref()?;
    let is_read = !moments.is_loading() && moments.failed().is_none();
    is_read.then(|| moments.rows())
}

fn of(record: &mut State, conversation: u64) -> Option<&mut Run> {
    record.runs.get_mut(&conversation)
}

impl Run {
    pub(crate) fn bears(&self) -> Option<&Bearing> {
        self.bearing.read.as_ref()?.as_ref()
    }

    pub(crate) fn is_nowhere(&self) -> bool {
        matches!(self.bearing.read, Some(None))
    }

    pub(crate) fn is_told(&self) -> bool {
        rows(&self.said).is_some() || !self.spoken.is_empty()
    }

    pub(crate) fn is_to_come(&self) -> bool {
        rows(&self.said).is_some_and(is_to_come)
    }

    pub(crate) fn is_read(&self) -> bool {
        let reads_asks = self.asks.as_ref().is_some_and(Paged::is_loading);
        let stands = self.bears().is_some() && !self.steps.is_counting();
        self.is_nowhere() || (stands && self.is_told() && !reads_asks)
    }

    pub(crate) fn refusal(&self) -> Option<&Error> {
        let said = self.said.as_ref().and_then(Paged::failed);
        self.bearing.refused.as_ref().or(said)
    }

    pub(crate) fn ask(&self, is_a_person: impl Fn(u64) -> bool) -> Option<&Ask> {
        let asked = match self.asked.is_empty() {
            true => &self.spoken,
            false => &self.asked,
        };
        newest_ask(asked, is_a_person)
    }

    pub(crate) fn answer(&self, ask: &Ask) -> Option<&Post> {
        answer(&self.spoken, ask)
    }

    pub(crate) fn follows(&mut self, conversation: u64, depth: Depth, cx: &mut Context<State>) {
        self.bearing.refused = None;
        self.bearing.follows = (depth > Depth::Words).then(|| {
            cx.keep(
                move |_: &mut State, reading| bearing(reading.host(), conversation),
                move |record, read, cx| record.bears_anew(conversation, read, cx),
            )
        });
        let limit = match depth {
            Depth::Page => PAGE,
            Depth::Words | Depth::Row => FEW,
        };
        let is_refused = self
            .said
            .as_ref()
            .is_some_and(|said| said.failed().is_some());
        let reads_anew = self.said.is_none() || self.limit != limit || is_refused;
        if reads_anew {
            let said = paged(
                conversation,
                SAID,
                limit,
                move |record: &mut State| of(record, conversation)?.said.as_mut(),
                cx,
            );
            (self.said, self.limit) = (Some(said.on_moved(State::retold)), limit);
        }
        self.made_in = (depth == Depth::Page).then(|| {
            let made = paged(
                conversation,
                MADE,
                PAGE,
                move |record: &mut State| of(record, conversation)?.made_in.as_mut(),
                cx,
            );
            made.on_moved(State::retold)
        });
        self.steps.rest();
    }

    pub(crate) fn follows_asks(&mut self, conversation: u64, from: u64, cx: &mut Context<State>) {
        let Some(asks) = &mut self.asks else {
            let asks = paged(
                conversation,
                ASKED,
                FEW,
                move |record: &mut State| of(record, conversation)?.asks.as_mut(),
                cx,
            );
            self.asks = Some(asks.on_moved(State::retold));
            return;
        };
        let oldest = noted(asks.rows()).next_back();
        let is_short = oldest.is_some_and(|oldest| oldest.time >= from);
        let reads_on = is_short && asks.refused().is_none();
        if reads_on {
            asks.more(cx);
        }
    }

    pub(crate) fn rests(&mut self) {
        (self.said, self.made_in, self.asks) = (None, None, None);
        self.bearing.follows = None;
        self.steps.rest();
    }

    pub(crate) fn tells(&mut self) {
        if let Some(said) = rows(&self.said) {
            self.spoken = spoken(noted(said), std::mem::take(&mut self.spoken));
        }
        if let Some(asked) = rows(&self.asks) {
            self.asked = spoken(noted(asked), std::mem::take(&mut self.asked));
        }
        if let Some(made) = rows(&self.made_in) {
            let made = noted(made).map(|moment| Made {
                time: moment.time,
                links: links(moment),
            });
            self.made = made.collect();
        }
    }

    pub(crate) fn unread_before(&self) -> Option<u64> {
        let said = self.said.as_ref().filter(|said| said.goes_on())?;
        let oldest = noted(said.rows()).next_back()?;
        Some(oldest.time)
    }
}
