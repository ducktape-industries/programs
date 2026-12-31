//! What a task waits on, in words a person reads: someone's answer, another task, a place, or nothing,
//! which reads as stopped. Those waiting on the reader's own answer lead the list, and the one told
//! shows the pictures it was asked with.
use std::collections::HashSet;

use conversation::document;
use messaging_trait::message::Block;
use view::labels::Labels;
use view::prelude::*;
use working_view::asks::{Ask, Asked, AskedHand, Pressed};
use working_view::{Kind, Kinds};

use crate::answering::{Answering, QuestionId};
use crate::list::{List, Picked, Says};
use crate::read::{Pictured, Question, read_pictures, read_yours};
use crate::words::{change_named, is_within_the_task, on_one_line};
use crate::{Row, Tasks, Wait, Word};
use ::task_contract::Recommended;

pub(crate) const NOTHING_SAID: Words = crate::sentences::nothing_says_what_it_waits;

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
            icon: Kind::Task.icon(),
            called: say!(this_task).to_owned(),
            is_a_room: true,
        }
    }

    pub(crate) fn of(link: &str, labels: &Labels, kinds: &Kinds) -> Self {
        let led = ducklink::Link::parse(link).ok();
        let kind = led.as_ref().and_then(|led| kinds.at(&led.program));
        let is_in_a_change = led.as_ref().is_some_and(|led| kinds.change(led).is_some());
        let icon = led.as_ref().map_or("link", |led| kinds.icon(&led.program));
        let (unnamed, is_a_room) = match kind {
            Some(Kind::Talk) => (say!(conversation).to_owned(), true),
            Some(Kind::Page) => (say!(page).to_owned(), false),
            Some(Kind::Code) if is_in_a_change => (say!(a_code_change).to_owned(), false),
            Some(Kind::Task) => (say!(another_task).to_owned(), false),
            _ if led.is_none() => (say!(something_it_links).to_owned(), false),
            _ => (labels.place(link), false),
        };
        let Some(label) = labels.label(link) else {
            return Self {
                icon,
                called: unnamed,
                is_a_room,
            };
        };
        let called = match kind {
            Some(Kind::Task) => label,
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
            true => say!(in_called, called = self.called),
            false => say!(on_called, called = self.called),
        }
    }
}

impl Tasks {
    pub(crate) fn place_of(&self, task: u32, wait: &Wait) -> Place {
        if self.is_in_the_flow(task, wait) {
            return Place::within_the_task();
        }
        self.place_at(&wait.link)
    }

    pub(crate) fn place_at(&self, link: &str) -> Place {
        let place = Place::of(link, &self.open.labels, self.kinds());
        match change_named(link, self.kinds()) {
            Some(called) => Place { called, ..place },
            None => place,
        }
    }
}

pub(crate) fn waits_for(wait: &Wait, who: impl Fn(u64) -> String, place: &Place) -> String {
    match wait.awaited {
        Some(account) => say!(account_s_answer, account = who(account)),
        None => say!(after_called, called = place.called),
    }
}

/// Of a task kept still until `until` speaks, as `reader` is told it.
pub(crate) fn held(until: u64, reader: Option<u64>, who: impl Fn(u64) -> String) -> String {
    match reader == Some(until) {
        true => say!(on_hold_until_you_speak).to_owned(),
        false => say!(on_hold_until_who_speaks, who = who(until)),
    }
}

pub(crate) fn untold(owner: Option<String>) -> String {
    match owner {
        Some(owner) => say!(what_it_waited_for_is, owner),
        None => say!(what_it_waited_for_is_over).to_owned(),
    }
}

pub(crate) fn says(view: &List, row: &Row) -> Says {
    match (row.status, &row.wait) {
        (Word::Waiting, None) => Says::Stopped(NOTHING_SAID.to_owned()),
        (Word::Waiting, Some(wait)) if wait.unwoken => {
            Says::Stopped(untold(row.owner.map(|owner| view.who(Some(owner)))))
        }
        (Word::Waiting, Some(wait)) => {
            let who = |account| view.who(Some(account));
            Says::Waits(match wait.held_until() {
                Some(until) => held(until, view.around.account, who),
                None => {
                    let place = Place::of(&wait.link, &view.labels, &view.around.kinds);
                    waits_for(wait, who, &place)
                }
            })
        }
        (Word::Active, _) => view.stopped(row).unwrap_or_else(|| view.says_now(row)),
        _ => view.says_now(row),
    }
}

/// What stands under the question told: the answer recommended to it as the reader was first shown
/// it, which nothing its asker does changes under their hand, and the pictures it was asked with.
#[derive(Default)]
pub(crate) struct Shown {
    pub(crate) question: Option<QuestionId>,
    pub(crate) recommended: Option<Recommended>,
    pub(crate) pictures: Reread<Vec<Pictured>>,
}

/// What tasks wait on the reader for, as the head of the list asks for it.
#[derive(Default)]
pub(crate) struct Yours {
    read: Reread<Vec<Question>>,
    pub(crate) asks: Vec<Ask>,
    pub(crate) hand: AskedHand,
    pub(crate) shown: Shown,
    pub(crate) answering: Answering,
}

impl Yours {
    fn questions(&self) -> &[Question] {
        self.read.ready().map_or(&[], Vec::as_slice)
    }

    pub(crate) fn rows(&self) -> impl ExactSizeIterator<Item = &Row> {
        self.questions().iter().map(|question| &question.row)
    }

    /// The question told, and its place among them.
    pub(crate) fn told(&self) -> Option<(usize, &Question)> {
        let at = self.hand.place(self.asks.iter().map(|ask| &ask.id));
        Some((at, self.questions().get(at)?))
    }

    pub(crate) fn failed(&self) -> Option<&Error> {
        self.read.failed()
    }

    pub(crate) fn has(&self, task: u32) -> bool {
        self.rows().any(|row| row.id == task)
    }

    /// How many tasks they are of: one that waits for two things of the reader's stands in no other list twice.
    pub(crate) fn tasks(&self) -> usize {
        let tasks: HashSet<u32> = self.rows().map(|row| row.id).collect();
        tasks.len()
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
        let chain = self.around.chain.clone().unwrap_or_default();
        cx.reread(
            self,
            |list| &mut list.yours.read,
            move |_, reading| read_yours(reading.host(), chain, account),
            Self::read_yours,
        );
    }

    fn asks_within_itself(&self, row: &Row) -> bool {
        let chain = self.around.chain.as_deref();
        let asked = chain.zip(row.wait.as_ref());
        asked.is_some_and(|(chain, wait)| is_within_the_task(&wait.link, chain, row.id))
    }

    fn lines_of(&self, question: &Question) -> Option<(String, String)> {
        let words = question.says.iter();
        let words = words.filter(|block| !matches!(block, Block::Attachment(_)));
        let names = self.faces.names();
        let words = words.map(|block| document::one_line(std::slice::from_ref(block), names));
        let reader = self
            .around
            .account
            .and_then(|account| self.faces.name(account));
        let mut lines = ::task_contract::question_lines(words, reader);
        let first = lines.next()?;
        Some((first, lines.collect::<Vec<_>>().join(" ")))
    }

    fn ask_of(&self, question: &Question) -> Ask {
        let row = &question.row;
        let link = row.wait.as_ref().map(|wait| wait.link.as_str());
        let link = link.unwrap_or_default();
        let within = self.asks_within_itself(row);
        let place = match within {
            true => Place::within_the_task(),
            false => Place::of(link, &self.labels, &self.around.kinds),
        };
        let (title, said, where_asked) = match self.lines_of(question) {
            Some((first, rest)) => {
                let task = match within {
                    true => row.title.clone(),
                    false => format!("{} · {}", row.title, place.said()),
                };
                (first, rest, task)
            }
            None => (
                row.title.clone(),
                on_one_line(&self.faces, &row.now),
                place.said(),
            ),
        };
        Ask {
            id: format!("{}/{link}", row.id),
            title,
            said,
            icon: place.icon,
            place: where_asked,
            opens: (self.around.chain.as_deref()).and_then(|chain| crate::task_link(chain, row.id)),
            answers: row.wait.as_ref().map(|wait| wait.link.clone()),
        }
    }

    pub(crate) fn settle_yours(&mut self, cx: &mut Context<Self>) {
        let asks = self.yours.questions().iter();
        let asks = asks.map(|question| self.ask_of(question));
        self.yours.asks = asks.collect();
        if let Some(questions) = self.yours.read.ready() {
            self.yours.answering.keep_those_of(questions);
        }
        self.show_the_one_told(cx);
    }

    fn show_the_one_told(&mut self, cx: &mut Context<Self>) {
        let told = self.yours.told().filter(|_| !self.yours_laid);
        let told = told.map(|(_, question)| question);
        let question = told.and_then(QuestionId::of);
        let stands = told.and_then(|question| question.recommended.clone());
        if self.yours.shown.question != question {
            self.yours.shown = Shown {
                question,
                ..Shown::default()
            };
            self.read_its_pictures(cx);
        }
        let first = self.yours.shown.recommended.take();
        self.yours.shown.recommended = first.filter(|_| stands.is_some()).or(stands);
    }

    /// The answer recommended now, in place of the one the reader was first shown.
    pub(crate) fn show_what_changed(&mut self, cx: &mut Context<Self>) {
        self.yours.shown.recommended = None;
        cx.notify();
    }

    pub(crate) fn read_its_pictures(&mut self, cx: &mut Context<Self>) {
        let Some(question) = &self.yours.shown.question else {
            return;
        };
        let link = question.link().to_owned();
        let chain = self.around.chain.clone().unwrap_or_default();
        cx.reread(
            self,
            |list| &mut list.yours.shown.pictures,
            move |_, reading| read_pictures(reading.host(), chain, link),
            Self::read_its_pictures,
        );
    }

    pub(crate) fn pressed_yours(&mut self, pressed: Pressed, cx: &mut Context<Self>) {
        let row = |at: usize| self.yours.rows().nth(at);
        match pressed {
            Pressed::Lay => {
                self.yours_laid = !self.yours_laid;
                cx.notify();
            }
            Pressed::Told => cx.notify(),
            Pressed::Open(at) => {
                if let Some(row) = row(at) {
                    cx.emit(Picked::of(row));
                }
            }
            Pressed::Answer(at) if row(at).is_some_and(|row| self.asks_within_itself(row)) => {
                self.pressed_yours(Pressed::Open(at), cx);
            }
            Pressed::Answer(at) => {
                if let Some(wait) = row(at).and_then(|row| row.wait.as_ref()) {
                    cx.host().open_link_beside(&wait.link);
                }
            }
        }
    }
}
