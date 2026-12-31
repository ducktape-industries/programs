//! The open agent's setup and conversations, read while its page or a part of it stands: which it
//! lists, open or closed, stays as it was picked for as long as no other agent is opened. `Session`
//! is all a row says of one of its conversations: only a move of that draws the row.
use harness_contract::{FinalError, ThreadRow, moved_at};
use view::prelude::*;

use crate::read::{self, Detail, Rooms, Shown};
use crate::words::{Called, conversation_label};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Session {
    pub(crate) id: u64,
    pub(crate) agent: u64,
    pub(crate) place: String,
    pub(crate) label: String,
    pub(crate) closed: bool,
    pub(crate) failing: Option<FinalError>,
    pub(crate) topic: Option<String>,
    pub(crate) moved: Option<u64>,
}

impl Session {
    fn of(detail: &Detail, thread: &ThreadRow, called: Called) -> Session {
        let id = thread.id;
        Session {
            id,
            agent: thread.agent,
            place: thread.place.clone(),
            label: conversation_label(thread, called),
            closed: thread.closed,
            failing: detail.failing.get(&id).cloned(),
            topic: detail.topics.get(&id).cloned(),
            moved: moved_at(thread.last_time),
        }
    }
}

pub(crate) struct Detailed {
    pub(crate) data: Reread<Detail>,
    shown: Shown,
    followed: Option<(u64, Option<u64>)>,
    rooms: Rooms,
}

impl Detailed {
    pub(crate) fn of(rooms: Rooms) -> Self {
        Self {
            data: Reread::default(),
            shown: Shown::default(),
            followed: None,
            rooms,
        }
    }

    pub(crate) fn follow(
        &mut self,
        agent: Option<u64>,
        reader: Option<u64>,
        listed: bool,
        cx: &mut Context<Self>,
    ) {
        let asked = agent.map(|agent| (agent, reader));
        if self.followed == asked {
            return;
        }
        self.followed = asked;
        if !self.data.is_idle() {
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
        self.read_with(listed, cx);
    }

    pub(crate) fn read(&mut self, cx: &mut Context<Self>) {
        let listed = self
            .data
            .ready()
            .is_some_and(|detail| detail.setup.is_some());
        self.read_with(listed, cx);
    }

    fn read_with(&mut self, listed: bool, cx: &mut Context<Self>) {
        if self.followed.is_none() {
            return;
        }
        cx.reread(
            self,
            |detail| &mut detail.data,
            |detail, reading| {
                read::detail(reading.host(), detail.rooms.clone(), detail.shown, listed)
            },
            Self::read,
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
        rows.map(|(detail, thread)| Session::of(detail, thread, called))
            .collect()
    }
}
