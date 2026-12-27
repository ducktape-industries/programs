//! What a task waits on, in words a person reads: someone's answer, another task, a place, or nothing,
//! which reads as stopped. Those waiting on the reader's own answer lead the list, and the one told
//! shows the pictures it was asked with.
use view::labels::Labels;
use view::prelude::*;
use working_view::asks::{Ask, Asked, AskedHand, Pressed, icon_of};

use crate::answering::{Answering, QuestionId};
use crate::list::{List, Says};
use crate::read::{Pictured, Question, read_pictures, read_yours};
use crate::words::{change_named, is_within_the_task, on_one_line};
use crate::{Row, Tasks, Wait, Word};
use ::task_contract::Recommended;

pub(crate) const NOTHING_SAID: Words = Words::new(
    "Nothing says what it waits for.",
    "무엇을 기다리는지 적혀 있지 않습니다.",
);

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
            called: says!("this task", "이 할 일").to_owned(),
            is_a_room: true,
        }
    }

    pub(crate) fn of(link: &str, labels: &Labels) -> Self {
        let program = ducklink::Link::parse(link).ok().map(|link| link.program);
        let kind = program.as_deref().and_then(|id| id.rsplit('/').next());
        let icon = icon_of(program.as_deref().unwrap_or_default());
        let (unnamed, is_a_room) = match kind {
            Some("chat" | "conversations") => (says!("a conversation", "대화").to_owned(), true),
            Some("pages") => (says!("a page", "페이지").to_owned(), false),
            Some("forge") => (says!("a code change", "코드 변경안").to_owned(), false),
            Some("task") => (says!("another task", "다른 할 일").to_owned(), false),
            Some(_) => (labels.place(link), false),
            None => (says!("something it links", "연결된 항목").to_owned(), false),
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
            true => says!(
                format!("in {}", self.called),
                format!("{}에서", self.called)
            ),
            false => says!(
                format!("on {}", self.called),
                format!("{}에서", self.called)
            ),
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
        Some(account) => says!(
            format!("{}’s answer", who(account)),
            format!("{}의 답", who(account))
        ),
        None => says!(
            format!("After: {}", place.called),
            format!("{} 이후", place.called)
        ),
    }
}

pub(crate) fn untold(owner: Option<String>) -> String {
    match owner {
        Some(owner) => says!(
            format!("What it waited for is over, and {owner} could not be told."),
            format!("기다리던 일은 끝났지만 담당자 {owner}에게 알리지 못했습니다.")
        ),
        None => says!(
            "What it waited for is over, and no one could be told.",
            "기다리던 일은 끝났지만 담당자에게 알리지 못했습니다."
        )
        .to_owned(),
    }
}

pub(crate) fn says(view: &List, row: &Row) -> Says {
    match (row.status, &row.wait) {
        (Word::Waiting, None) => Says::Stopped(NOTHING_SAID.to_owned()),
        (Word::Waiting, Some(wait)) if wait.unwoken => {
            Says::Stopped(untold(row.owner.map(|owner| view.who(Some(owner)))))
        }
        (Word::Waiting, Some(wait)) => {
            let place = Place::of(&wait.link, &view.labels);
            Says::Waits(waits_for(wait, |account| view.who(Some(account)), &place))
        }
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

/// The tasks waiting on the reader's own answer, as the head of the list asks for it.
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
            said: on_one_line(&self.faces, &row.now),
            icon: place.icon,
            place: place.said(),
            opens: (self.around.chain.as_deref()).and_then(|chain| crate::task_link(chain, row.id)),
            answers: row.wait.as_ref().map(|wait| wait.link.clone()),
        }
    }

    pub(crate) fn settle_yours(&mut self, cx: &mut Context<Self>) {
        let asks = self.yours.rows().map(|row| self.ask_of(row));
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
        cx.reread(
            self,
            |list| &mut list.yours.shown.pictures,
            move |_, reading| read_pictures(reading.host(), link),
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
