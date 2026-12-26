//! What a task waits on, in words a person reads: someone's answer, another task, a place, or nothing,
//! which reads as stopped. Those waiting on the reader's own answer lead the list.
use std::collections::HashMap;

use view::labels::Labels;
use view::prelude::*;
use working_view::asks::{Ask, Asked, AskedHand, Pressed, icon_of};

use crate::age::{self, Age};
use crate::list::{List, Says};
use crate::read::read_yours;
use crate::words::{change_named, is_within_the_task, long_ago};
use crate::{Row, Tasks, Wait, Word};

pub(crate) const NOTHING_SAID: &str = "Nothing says what it waits for.";

/// The icon of the kind of place an answer is given in, and what the place is called.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Place {
    pub(crate) icon: &'static str,
    pub(crate) called: String,
    is_a_room: bool,
}

impl Place {
    fn within_the_task() -> Self {
        Self {
            icon: icon_of(::task_contract::PROGRAM),
            called: "this task".to_owned(),
            is_a_room: true,
        }
    }

    pub(crate) fn of(link: &str, labels: &Labels) -> Self {
        let program = ducklink::Link::parse(link).ok().map(|link| link.program);
        let kind = program.as_deref().and_then(|id| id.rsplit('/').next());
        let icon = icon_of(program.as_deref().unwrap_or_default());
        let (unnamed, is_a_room) = match kind {
            Some("chat" | "conversations") => ("a conversation".to_owned(), true),
            Some("pages") => ("a page".to_owned(), false),
            Some("forge") => ("a code change".to_owned(), false),
            Some("task") => ("another task".to_owned(), false),
            Some(_) => (labels.place(link), false),
            None => ("something it links".to_owned(), false),
        };
        let Some(label) = labels.label(link) else {
            return Self {
                icon,
                called: unnamed,
                is_a_room,
            };
        };
        let called = match kind {
            Some("task") => label,
            _ => label.split(" · ").next().unwrap_or_default(),
        };
        Self {
            icon,
            called: called.to_owned(),
            is_a_room: called.starts_with('#'),
        }
    }

    pub(crate) fn said(&self) -> String {
        match self.is_a_room {
            true => format!("in {}", self.called),
            false => format!("on {}", self.called),
        }
    }
}

impl Tasks {
    pub(crate) fn place_of(&self, task: u32, wait: &Wait) -> Place {
        if self.is_in_the_flow(task, wait) {
            return Place::within_the_task();
        }
        let place = Place::of(&wait.link, &self.open.labels);
        match change_named(&wait.link) {
            Some(called) => Place { called, ..place },
            None => place,
        }
    }
}

pub(crate) fn waits_for(wait: &Wait, who: impl Fn(u64) -> String, place: &Place) -> String {
    match wait.awaited {
        Some(account) => format!("{}’s answer", who(account)),
        None => format!("After: {}", place.called),
    }
}

pub(crate) fn untold(owner: &str) -> String {
    format!("What it waited for is over, and {owner} could not be told.")
}

pub(crate) fn says(view: &List, row: &Row) -> Says {
    match (row.status, &row.wait) {
        (Word::Waiting, None) => Says::Stopped(NOTHING_SAID.to_owned()),
        (Word::Waiting, Some(wait)) if wait.unwoken => Says::Stopped(untold(&view.who(row.owner))),
        (Word::Waiting, Some(wait)) => {
            let place = Place::of(&wait.link, &view.labels);
            Says::Waits(waits_for(wait, |account| view.who(Some(account)), &place))
        }
        _ => Says::Now(row.now.clone()),
    }
}

/// The tasks waiting on the reader's own answer, as the head of the list asks for it.
#[derive(Default)]
pub(crate) struct Yours {
    read: Reread<Vec<Row>>,
    pub(crate) asks: Vec<Ask>,
    pub(crate) hand: AskedHand,
    pub(crate) ages: Vec<(u32, Entity<Age>)>,
}

impl Yours {
    pub(crate) fn rows(&self) -> &[Row] {
        self.read.ready().map_or(&[], Vec::as_slice)
    }

    pub(crate) fn failed(&self) -> Option<&Error> {
        self.read.failed()
    }

    pub(crate) fn has(&self, task: u32) -> bool {
        self.rows().iter().any(|row| row.id == task)
    }
}

pub(crate) const ASKED: Asked<List> = Asked {
    hand: |list| &mut list.yours.hand,
    pressed: List::pressed_yours,
};

impl List {
    pub(crate) fn list_yours(&mut self, cx: &mut Context<Self>) {
        self.yours = Yours::default();
        self.read_yours(cx);
    }

    pub(crate) fn read_yours(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.around.account else {
            return;
        };
        cx.reread(
            self,
            |list| &mut list.yours.read,
            move |_, reading| read_yours(reading.host(), account),
            Self::read_yours,
        );
    }

    fn asks_within_itself(&self, row: &Row) -> bool {
        let chain = self.around.chain.as_deref();
        let asked = chain.zip(row.wait.as_ref());
        asked.is_some_and(|(chain, wait)| is_within_the_task(&wait.link, chain, row.id))
    }

    fn ask_of(&self, row: &Row) -> Ask {
        let link = row.wait.as_ref().map(|wait| wait.link.as_str());
        let link = link.unwrap_or_default();
        let place = match self.asks_within_itself(row) {
            true => Place::within_the_task(),
            false => Place::of(link, &self.labels),
        };
        Ask {
            id: row.id.to_string(),
            title: row.title.clone(),
            said: row.now.clone(),
            icon: place.icon,
            place: place.said(),
            opens: (self.around.chain.as_deref()).and_then(|chain| crate::task_link(chain, row.id)),
            answers: row.wait.as_ref().map(|wait| wait.link.clone()),
        }
    }

    pub(crate) fn settle_yours(&mut self, now: u64, cx: &mut Context<Self>) {
        let asks = self.yours.rows().iter().map(|row| self.ask_of(row));
        self.yours.asks = asks.collect();
        let held = std::mem::take(&mut self.yours.ages).into_iter();
        let mut held: HashMap<u32, Entity<Age>> = held.collect();
        let ages = self.yours.rows().iter().map(|row| {
            let since = row.wait.as_ref().map_or(now, |wait| wait.since);
            let age = age::told(held.remove(&row.id), since, now, long_ago, cx);
            (row.id, age)
        });
        self.yours.ages = ages.collect();
    }

    fn pressed_yours(&mut self, pressed: Pressed, cx: &mut Context<Self>) {
        let row = |at: usize| self.yours.rows().get(at);
        match pressed {
            Pressed::Lay => {
                self.yours_laid = !self.yours_laid;
                cx.notify();
            }
            Pressed::Told => cx.notify(),
            Pressed::Open(at, in_a_new_window) => {
                if let Some(task) = row(at).map(|row| row.id) {
                    self.pick(task, in_a_new_window, cx);
                }
            }
            Pressed::Answer(at) if row(at).is_some_and(|row| self.asks_within_itself(row)) => {
                self.pressed_yours(Pressed::Open(at, false), cx);
            }
            Pressed::Answer(at) => {
                if let Some(wait) = row(at).and_then(|row| row.wait.as_ref()) {
                    cx.host().open_link_beside(&wait.link);
                }
            }
        }
    }
}
