//! What an agent, or everyone at one piece of work, was asked and answered: the newest conversations'
//! last frames folded into entries (`entries`), and only the frames that follow read as each moves.
//! A finished row of the work page says what came of it from the same frames.
use std::collections::{BTreeMap, BTreeSet};

use harness_contract::{Asking, ThreadRow};
use view::prelude::*;

use crate::entries::{Entries, Entry};
use crate::work::Seat;
use crate::{Agents, Look, Screen};

const TAIL: u64 = 40;
const RUNS: usize = 6;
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
    pub more: usize,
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
    pub(crate) fn follow_only(&mut self, wanted: &BTreeSet<u64>) {
        self.followed.retain(|id| wanted.contains(id));
        for (id, slot) in &mut self.runs {
            if !wanted.contains(id) {
                slot.rest();
            }
        }
    }
}

impl Agents {
    pub(crate) fn recorded(&self) -> Vec<u64> {
        let Some(seats) = self.work.seats.ready() else {
            return Vec::new();
        };
        let mut wanted: Vec<&Seat> = match (self.active_screen(), self.look) {
            (Screen::Agent(agent), Look::Activity) => {
                seats.values().filter(|seat| seat.agent == agent).collect()
            }
            (Screen::Agent(agent), Look::Work) => seats
                .values()
                .filter(|seat| seat.agent == agent && seat.place.is_none())
                .collect(),
            (Screen::Subject, _) => seats
                .values()
                .filter(|seat| Some(seat.about().key()) == self.subject)
                .collect(),
            _ => return Vec::new(),
        };
        wanted.sort_by_key(|seat| u64::MAX - seat.last_moved());
        let mut wanted: Vec<u64> = wanted.iter().map(|seat| seat.conversation).collect();
        wanted.truncate(RUNS);
        if let (true, Screen::Agent(agent), Some(roster)) = (
            wanted.is_empty() && self.look == Look::Activity,
            self.active_screen(),
            self.roster.ready(),
        ) {
            let newest = roster.card(agent).and_then(|card| card.newest.as_ref());
            wanted.extend(newest.map(|newest| newest.thread.id));
        }
        wanted
    }

    pub(crate) fn settle_record(&mut self, cx: &mut Context<Self>) {
        let mut wanted = self.recorded();
        let draws_shelves = self.work_of().is_some() && self.active_screen() != Screen::Subject;
        if draws_shelves {
            wanted.extend(&self.work.leads_of_finished_rows);
        }
        let wanted: BTreeSet<u64> = wanted.into_iter().collect();
        let unwanted = !self.record.followed.is_subset(&wanted);
        if unwanted {
            self.record.follow_only(&wanted);
        }
        for conversation in wanted {
            if self.record.followed.insert(conversation) {
                self.read_run(conversation, cx);
            }
        }
    }

    fn read_run(&mut self, conversation: u64, cx: &mut Context<Self>) {
        if !self.record.followed.contains(&conversation) {
            return;
        }
        cx.reread(
            self,
            move |view| view.record.runs.entry(conversation).or_default(),
            move |view, reading| {
                let held = view.record.run(conversation);
                let held = held.map(|run| run.entries.clone());
                run(reading.host(), conversation, held)
            },
            move |view, cx| view.read_run(conversation, cx),
        );
    }

    pub(crate) fn record_again(&mut self, cx: &mut Context<Self>) {
        let failed = self.record.runs.iter();
        let failed = failed.filter(|(_, slot)| slot.failed().is_some());
        for conversation in failed.map(|(id, _)| *id).collect::<Vec<u64>>() {
            self.read_run(conversation, cx);
        }
    }

    pub(crate) fn record_more(&mut self, cx: &mut Context<Self>) {
        self.record.more += DRAWN;
        cx.notify();
    }
}
