//! The open agent's setup and conversations, read while its page or a part of it stands: which it
//! lists, open or closed, stays as it was picked for as long as no other agent is opened. `Session`
//! is all a row says of one of its conversations: only a move of that draws the row.
use harness_contract::{FinalError, ThreadRow, moved_at};
use view::prelude::*;

use crate::read::{self, Detail, Rooms, Shown};
use crate::words::{Called, conversation_label, read_otherwise};
use crate::{State, thread_state};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Session {
    pub(crate) id: u64,
    pub(crate) agent: u64,
    pub(crate) place: String,
    pub(crate) label: String,
    pub(crate) closed: bool,
    pub(crate) works: bool,
    pub(crate) failing: Option<FinalError>,
    pub(crate) topic: Option<String>,
    pub(crate) ago: Option<String>,
}

impl Session {
    fn of(detail: &Detail, thread: &ThreadRow, now: u64, called: Called) -> Session {
        let id = thread.id;
        Session {
            id,
            agent: thread.agent,
            place: thread.place.clone(),
            label: conversation_label(thread, called),
            closed: thread.closed,
            works: thread_state(thread) == State::Working,
            failing: detail.failing.get(&id).cloned(),
            topic: detail.topics.get(&id).cloned(),
            ago: moved_at(thread.last_time).map(|last| design::ago(now, last)),
        }
    }
}

pub(crate) struct Detailed {
    pub(crate) data: Reread<Detail>,
    /// The time its conversations' "ago" is counted from.
    pub(crate) now: u64,
    tip: u64,
    shown: Shown,
    followed: Option<(u64, Option<u64>)>,
    rooms: Rooms,
}

impl Detailed {
    pub(crate) fn of(rooms: Rooms, tip: u64) -> Self {
        Self {
            data: Reread::default(),
            now: tip,
            tip,
            shown: Shown::default(),
            followed: None,
            rooms,
        }
    }

    pub(crate) fn follow(
        &mut self,
        agent: Option<u64>,
        reader: Option<u64>,
        cx: &mut Context<Self>,
    ) {
        let asked = agent.map(|agent| (agent, reader));
        if self.followed == asked {
            return;
        }
        let was = self.followed.map(|(agent, _)| agent);
        self.followed = asked;
        if was != agent && !self.data.is_idle() {
            self.data = Reread::default();
            cx.notify();
        }
        let Some(agent) = agent else {
            return;
        };
        self.shown = match self.shown.agent == agent {
            true => Shown {
                reader,
                ..self.shown
            },
            false => Shown {
                agent,
                reader,
                ..Shown::default()
            },
        };
        self.read(cx);
    }

    pub(crate) fn read(&mut self, cx: &mut Context<Self>) {
        if self.followed.is_none() {
            return;
        }
        cx.reread_then(
            self,
            |detail| &mut detail.data,
            |detail, reading| read::detail(reading.host(), detail.rooms.clone(), detail.shown),
            Self::read,
            Self::age,
        );
    }

    pub(crate) fn list(&mut self, closed: bool, cx: &mut Context<Self>) {
        self.shown = Shown {
            closed,
            grown: 0,
            ..self.shown
        };
        self.read(cx);
    }

    pub(crate) fn more(&mut self, cx: &mut Context<Self>) {
        if self.data.refused().is_none() {
            self.shown.grown += 1;
        }
        self.read(cx);
    }

    pub(crate) fn sessions(&self, called: Called) -> Vec<Session> {
        let listed = self.data.ready().into_iter();
        let rows = listed.flat_map(|detail| detail.threads.iter().map(move |row| (detail, row)));
        rows.map(|(detail, thread)| Session::of(detail, thread, self.now, called))
            .collect()
    }

    pub(crate) fn ticked(&mut self, tip: u64, cx: &mut Context<Self>) {
        self.tip = tip;
        self.age(cx);
    }

    fn age(&mut self, cx: &mut Context<Self>) {
        let (now, tip) = (self.now, self.tip);
        let threads = self.data.ready().map(|detail| &detail.threads);
        let threads = threads.into_iter().flatten();
        let mut moved = threads.filter_map(|thread| moved_at(thread.last_time));
        if moved.any(|last| read_otherwise(now, tip, last)) {
            self.now = tip;
            cx.notify();
        }
    }
}
