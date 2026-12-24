//! What an agent, or everyone at one piece of work, was asked and answered: the newest conversations'
//! last frames folded into entries (`entries`), and only the frames that follow read as each moves.
//! A finished row of the work page says what came of it from the same frames.
use std::collections::{BTreeMap, BTreeSet};

use harness_contract::{Asking, ThreadRow};
use view::prelude::*;
use working_view::Turns;

use crate::entries::{Entries, Entry};
use crate::told::tell;
use crate::ui::steps::Went;
use crate::words::read_otherwise;
use crate::work::Page;
use crate::{Agents, Look};

const TAIL: u64 = 40;
pub(crate) const RUNS: usize = 6;
const DRAWN: usize = 12;

/// One conversation's last frames, as entries.
#[derive(PartialEq)]
pub(crate) struct Run {
    pub row: ThreadRow,
    pub entries: Entries,
}

impl Run {
    pub(crate) fn asking(&self) -> bool {
        !self.row.closed && self.row.asking != Asking::Idle
    }
}

/// The conversations read, each in a slot of its own that stands while `followed` names it.
#[derive(Default)]
pub(crate) struct State {
    runs: BTreeMap<u64, Reread<Option<Run>>>,
    followed: BTreeSet<u64>,
    /// The conversations whose asks and answers the page tells, the newest first.
    pub recorded: Vec<u64>,
    more: usize,
    turns: Turns,
    pub went: design::Moves<(u64, u64), Went>,
    /// The time its "ago" is counted from.
    pub now: u64,
    tip: u64,
}

/// One entry with the conversation it is from.
pub(crate) struct Drawn<'a> {
    pub run: &'a Run,
    pub entry: &'a Entry,
    pub live: bool,
}
async fn run(host: Host, thread: u64, held: Option<Entries>) -> Result<Option<Run>, Error> {
    let Some(row) = host.query(harness_contract::ask::Thread { thread }).await? else {
        return Ok(None);
    };
    let tail = (row.frames + 1).saturating_sub(TAIL).max(1);
    let held = held.filter(|entries| entries.next >= tail);
    let mut entries = held.unwrap_or_default();
    let first = entries.next.max(tail);
    let count = (row.frames + 1).saturating_sub(first);
    if count > 0 {
        entries.fold(&crate::read::frames(host, thread, first, count).await?);
    }
    entries.next = row.frames + 1;
    Ok(Some(Run { row, entries }))
}

impl State {
    pub(crate) fn at(tip: u64) -> State {
        State {
            tip,
            ..State::default()
        }
    }

    pub(crate) fn run(&self, conversation: u64) -> Option<&Run> {
        self.runs.get(&conversation)?.ready()?.as_ref()
    }

    fn known(&self, conversation: &u64) -> bool {
        let slot = self.runs.get(conversation);
        slot.is_some_and(|slot| slot.ready().is_some())
    }

    pub(crate) fn drawn(&self, wanted: &[u64]) -> (Vec<Drawn<'_>>, bool) {
        let mut drawn: Vec<Drawn> = wanted
            .iter()
            .filter_map(|conversation| self.run(*conversation))
            .flat_map(|run| {
                let last = run.entries.all.len().saturating_sub(1);
                let entries = run.entries.all.iter().enumerate();
                entries.map(move |(at, entry)| Drawn {
                    run,
                    entry,
                    live: run.asking() && at == last,
                })
            })
            .filter(|drawn| drawn.live || drawn.entry.came_to_anything())
            .collect();
        drawn.sort_by_key(|drawn| {
            let place = (drawn.run.row.id, drawn.entry.seq);
            match drawn.live {
                true => (0, 0, std::cmp::Reverse(place)),
                false => (1, u64::MAX - drawn.entry.until, std::cmp::Reverse(place)),
            }
        });
        let rows = DRAWN + self.more;
        let more = drawn.len() > rows;
        drawn.truncate(rows);
        (drawn, more)
    }

    pub(crate) fn unread(&self, wanted: &[u64]) -> bool {
        !wanted.iter().all(|id| self.known(id))
    }

    pub(crate) fn refusal(&self, wanted: &[u64]) -> Option<&Error> {
        let mut unread = wanted.iter().filter(|id| !self.known(id));
        unread.find_map(|id| self.runs.get(id)?.failed())
    }

    pub(crate) fn answer(&self, conversation: u64) -> Option<&str> {
        let entries = &self.run(conversation)?.entries.all;
        entries.last()?.answer()
    }

    fn follow_only(&mut self, wanted: &BTreeSet<u64>) {
        self.followed.retain(|id| wanted.contains(id));
        for (id, slot) in &mut self.runs {
            if !wanted.contains(id) {
                slot.rest();
            }
        }
    }

    /// `recorded` is what the page tells whole, `answered` what it says the last answer of.
    fn follow(&mut self, recorded: Vec<u64>, answered: Vec<u64>, cx: &mut Context<Self>) {
        let wanted: BTreeSet<u64> = recorded.iter().copied().chain(answered).collect();
        if self.recorded != recorded {
            self.recorded = recorded;
            cx.notify();
        }
        if !self.followed.is_subset(&wanted) {
            self.follow_only(&wanted);
        }
        for conversation in wanted {
            if self.followed.insert(conversation) {
                self.read(conversation, cx);
            }
        }
        self.moved(cx);
    }

    fn read(&mut self, conversation: u64, cx: &mut Context<Self>) {
        if !self.followed.contains(&conversation) {
            return;
        }
        cx.reread_then(
            self,
            move |record| record.runs.entry(conversation).or_default(),
            move |record, reading| {
                let held = record.run(conversation);
                let held = held.map(|run| run.entries.clone());
                run(reading.host(), conversation, held)
            },
            move |record, cx| record.read(conversation, cx),
            Self::moved,
        );
    }

    fn moved(&mut self, cx: &mut Context<Self>) {
        let working = self.working();
        let of: fn(&mut Self) -> &mut Turns = |record| &mut record.turns;
        working_view::follow(self, of, Self::doings, working, cx);
        self.age(cx);
    }

    fn ticked(&mut self, tip: u64, cx: &mut Context<Self>) {
        self.tip = tip;
        self.age(cx);
    }

    fn age(&mut self, cx: &mut Context<Self>) {
        let (now, tip) = (self.now, self.tip);
        let is_due = {
            let (drawn, _) = self.drawn(&self.recorded);
            let mut answered = drawn.iter().filter(|drawn| !drawn.live);
            answered.any(|drawn| read_otherwise(now, tip, drawn.entry.until))
        };
        if is_due {
            self.now = tip;
            cx.notify();
        }
    }

    pub(crate) fn read_refused(&mut self, cx: &mut Context<Self>) {
        let refused = self.runs.iter();
        let refused = refused.filter(|(_, slot)| slot.failed().is_some());
        for conversation in refused.map(|(id, _)| *id).collect::<Vec<u64>>() {
            self.read(conversation, cx);
        }
    }

    /// Another page: it opens on as many rows as any does.
    pub(crate) fn turned(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.more) > 0 {
            cx.notify();
        }
    }

    fn working(&self) -> Vec<u64> {
        let working = self.recorded.iter().copied();
        let working = working.filter(|id| self.run(*id).is_some_and(Run::asking));
        working.collect()
    }

    fn doings(&self) -> Vec<String> {
        let working = self.working().into_iter();
        working.map(|asked| self.doing(asked)).collect()
    }

    pub(crate) fn doing(&self, conversation: u64) -> String {
        let turn = self.turns.of(conversation);
        let state = match turn {
            Some(_) => harness_contract::ActivityState::Tools,
            None => harness_contract::ActivityState::Preparing,
        };
        match working_view::Doing::of(&state, turn) {
            working_view::Doing::Tool { words, .. } => words,
            other => other.words(),
        }
    }
}

impl Agents {
    fn recorded(&self, page: &Page) -> Vec<u64> {
        let recorded = self.work().recorded(self.look);
        let newest = match page {
            Page::Agents(agent) if recorded.is_empty() && self.look == Look::Activity => *agent,
            _ => return recorded,
        };
        if self.work().opened.ready().is_none() {
            return recorded;
        }
        let roll = self.roll();
        let card = roll.roster.ready().and_then(|roster| roster.card(newest));
        let newest = card.and_then(|card| card.newest.as_ref());
        newest.map(|newest| newest.thread.id).into_iter().collect()
    }

    pub(crate) fn settle_record(&mut self, cx: &mut Context<Self>) {
        let (recorded, answered) = match self.work_page() {
            None => Default::default(),
            Some(page @ Page::Subject(_)) => (self.recorded(&page), Vec::new()),
            Some(page) => (self.recorded(&page), self.work().finished()),
        };
        tell(&self.record, cx, |record, cx| {
            record.follow(recorded, answered, cx);
        });
    }

    pub(crate) fn record_ticked(&mut self, cx: &mut Context<Self>) {
        let tip = self.now;
        tell(&self.record, cx, |record, cx| record.ticked(tip, cx));
    }

    pub(crate) fn record_again(&mut self, cx: &mut Context<Self>) {
        tell(&self.record, cx, State::read_refused);
    }

    pub(crate) fn record_more(&mut self, cx: &mut Context<Self>) {
        tell(&self.record, cx, |record, cx| {
            record.more += DRAWN;
            cx.notify();
        });
    }
}
