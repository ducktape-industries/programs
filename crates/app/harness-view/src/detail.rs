//! The open agent's setup and conversations, read while its page or a part of it stands: which it
//! lists, open or closed, stays as it was picked for as long as no other agent is opened. `Session`
//! is all a row says of one of its conversations: only a move of that draws the row.
use harness_contract::{FinalError, ThreadRow};
use view::prelude::*;

use crate::read::{self, Detail, Rooms, Shown};
use crate::ui::{BOUND_WORDS, state_words};
use crate::words::{
    Called, context_short, conversation_label, failing_words, quoted, read_otherwise, thread_words,
};
use crate::{State, thread_state};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Session {
    pub(crate) id: u64,
    pub(crate) place: String,
    pub(crate) label: String,
    pub(crate) closed: bool,
    pub(crate) is_current: bool,
    pub(crate) is_bound: bool,
    pub(crate) failing: Option<FinalError>,
    pub(crate) state: State,
    pub(crate) words: Option<String>,
    pub(crate) frames: String,
    pub(crate) context: harness_contract::Context,
    pub(crate) window: Option<u64>,
    pub(crate) threshold: Option<u64>,
    pub(crate) model: Option<String>,
    pub(crate) topic: Option<String>,
    pub(crate) ago: String,
}

impl Session {
    fn of(detail: &Detail, thread: &ThreadRow, now: u64, called: Called) -> Session {
        let id = thread.id;
        let setup = detail.setup.as_ref();
        let kept = detail.models.get(&id).and_then(|row| {
            let kept = row.kept.as_ref()?;
            Some((row.window.tokens(), kept.compact_at))
        });
        let (window, threshold) = kept.unwrap_or_else(|| {
            let reached = setup.and_then(|setup| setup.configured.reached());
            let window = reached.and_then(|reached| reached.window.tokens());
            (
                window,
                setup.and_then(|setup| setup.configured.compact_at()),
            )
        });
        Session {
            id,
            place: thread.place.clone(),
            label: conversation_label(thread, called),
            closed: thread.closed,
            is_current: setup.and_then(|setup| setup.current) == Some(id),
            is_bound: detail.bound.contains(&id),
            failing: detail.failing.get(&id).cloned(),
            state: thread_state(thread),
            words: thread_words(thread),
            frames: design::plural(thread.frames, "frame", "frames"),
            context: thread.context,
            window,
            threshold,
            model: detail.model(thread).map(str::to_owned),
            topic: detail.topics.get(&id).map(|topic| quoted(topic)),
            ago: design::ago(now, thread.last_time),
        }
    }

    pub(crate) fn row_id(&self) -> SharedString {
        format!("thread-{}", self.id).into()
    }

    pub(crate) fn heard(&self) -> String {
        let state = match self.closed {
            true => "Closed",
            false => state_words(self.state),
        };
        let failing = self.failing.as_ref().filter(|_| !self.closed);
        let mut lines = vec![self.label.clone()];
        lines.extend(self.is_current.then(|| "Current".to_owned()));
        lines.extend(self.is_bound.then(|| BOUND_WORDS.to_owned()));
        lines.extend(failing.map(|failing| format!("Failing. {}", failing_words(failing))));
        lines.push(state.to_owned());
        lines.extend(
            [&self.words, &self.model, &self.topic].map(|line| line.clone().unwrap_or_default()),
        );
        lines.push(self.frames.clone());
        lines.push(format!(
            "Context {}",
            context_short(self.context, self.window)
        ));
        lines.push(format!("Last moved {}", design::ago_spoken(&self.ago)));
        design::heard(lines)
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
        rows.map(|(detail, (thread, _))| Session::of(detail, thread, self.now, called))
            .collect()
    }

    pub(crate) fn ticked(&mut self, tip: u64, cx: &mut Context<Self>) {
        self.tip = tip;
        self.age(cx);
    }

    fn age(&mut self, cx: &mut Context<Self>) {
        let (now, tip) = (self.now, self.tip);
        let threads = self.data.ready().map(|detail| &detail.threads);
        let mut threads = threads.into_iter().flatten();
        if threads.any(|(thread, _)| read_otherwise(now, tip, thread.last_time)) {
            self.now = tip;
            cx.notify();
        }
    }
}
