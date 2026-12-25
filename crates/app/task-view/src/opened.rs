//! The task opened beside the list: each read of it, and what a person unfolded in it. Another task
//! opened, or another reader seated, replaces it whole, so an answer about the task left has nowhere
//! to land in this one.
use std::collections::BTreeSet;
use std::rc::Rc;

use error::code::UNAUTHORIZED;
use view::Paged;
use view::labels::{Labels, Standings};
use view::prelude::*;

use crate::age::{self, Age};
use crate::flow::{Flow, Landing};
use crate::read::{links_page, people_page, read_brief, read_head, read_speakers};
use crate::record::Record;
use crate::sessions::{self, Sessions};
use crate::{Head, PAGE, Said, Tasks, Word, words};

#[derive(Default)]
pub(crate) struct OpenTask {
    pub(crate) head: Reread<Option<Rc<Head>>>,
    pub(crate) brief: Reread<Option<Said>>,
    pub(crate) links: Option<Paged<(String, Option<String>), Tasks>>,
    pub(crate) people: Option<Paged<u64, Tasks>>,
    pub(crate) unfolded: BTreeSet<String>,
    pub(crate) labels: Labels,
    pub(crate) standings: Standings,
    pub(crate) speakers: Reread<Vec<u64>>,
    pub(crate) flow: Flow,
    pub(crate) sessions: Sessions,
    pub(crate) record: Record,
    pub(crate) landing: Option<Landing>,
    pub(crate) ages: Ages,
}

/// How long ago it ended.
#[derive(Default)]
pub(crate) struct Ages {
    pub(crate) ended: Option<Entity<Age>>,
}

impl OpenTask {
    /// Why nothing of the task is shown: it was never read, or it is no longer the reader's to
    /// read. Any other refusal leaves the task on screen as it was last read.
    pub(crate) fn refusal(&self) -> Option<&Error> {
        let closed = self.head.refused();
        let closed = closed.filter(|refusal| refusal.code == UNAUTHORIZED);
        self.head.failed().or(closed)
    }

    pub(crate) fn is_being_read(&self) -> bool {
        self.refusal().is_none() && self.head.ready().is_none()
    }

    pub(crate) fn head(&self) -> Option<&Rc<Head>> {
        match self.refusal() {
            Some(_) => None,
            None => self.head.ready()?.as_ref(),
        }
    }

    pub(crate) fn told_brief(&self) -> Option<&Said> {
        self.brief.ready()?.as_ref()
    }
}

impl Tasks {
    pub(crate) fn open(&mut self, task: Option<u32>, cx: &mut Context<Self>) {
        if self.opened != task {
            self.leave_details_in_place(cx);
            self.opened = task;
            self.picking = None;
            self.let_untried_words_go();
            self.show(cx);
        }
        cx.notify();
    }

    pub(crate) fn read_anew(&mut self, cx: &mut Context<Self>) {
        let landing = self.open.landing.take();
        self.show(cx);
        self.open.landing = landing;
        self.ask_rows_again(cx);
    }

    pub(crate) fn show(&mut self, cx: &mut Context<Self>) {
        self.leave_asks(cx);
        self.open = OpenTask::default();
        let Some(task) = self.opened else {
            return;
        };
        self.read_head(cx);
        self.read_brief(cx);
        self.read_speakers(cx);
        self.open.links = Some(Paged::new(
            move |reading, after| links_page(reading.host(), task, after),
            |view: &mut Tasks| view.open.links.as_mut(),
            cx,
        ));
        self.open.people = Some(Paged::new(
            move |reading, after| people_page(reading.host(), task, after),
            |view: &mut Tasks| view.open.people.as_mut(),
            cx,
        ));
        sessions::read(self, cx);
    }

    fn read_head(&mut self, cx: &mut Context<Self>) {
        let Some(task) = self.opened else {
            return;
        };
        cx.reread(
            self,
            |view| &mut view.open.head,
            move |_, reading| {
                let read = read_head(reading.host(), task);
                async move { Ok(read.await?.map(Rc::new)) }
            },
            Self::read_head,
        );
    }

    fn read_speakers(&mut self, cx: &mut Context<Self>) {
        let Some(task) = self.opened else {
            return;
        };
        cx.reread(
            self,
            |view| &mut view.open.speakers,
            move |_, reading| read_speakers(reading.host(), task),
            Self::read_speakers,
        );
    }

    pub(crate) fn read_brief(&mut self, cx: &mut Context<Self>) {
        let Some(task) = self.opened else {
            return;
        };
        cx.reread(
            self,
            |view| &mut view.open.brief,
            move |_, reading| read_brief(reading.host(), task),
            Self::read_brief,
        );
    }

    pub(crate) fn show_linked(&mut self, cx: &mut Context<Self>) {
        let Some(chain) = self.chain.clone() else {
            return;
        };
        let linked = self.open.links.iter().flat_map(|links| links.rows());
        let linked: Vec<String> = linked.map(|(link, _)| link.clone()).collect();
        let waited = self.open.head().into_iter().flat_map(|task| &task.waits);
        let waited = waited.map(|wait| wait.link.clone());
        let happened = self.open.record.links();
        let shown: Vec<String> = (linked.iter().cloned())
            .chain(waited)
            .chain(happened)
            .collect();
        (self.open.labels).show(&chain, shown, PAGE, cx, |view: &mut Tasks| {
            &mut view.open.labels
        });
        (self.open.standings).show(&chain, linked, PAGE, cx, |view: &mut Tasks| {
            &mut view.open.standings
        });
    }

    pub(crate) fn age_the_opened(&mut self, cx: &mut Context<Self>) {
        let Some(task) = self.open.head().cloned() else {
            self.open.ages = Ages::default();
            return;
        };
        let is_over = matches!(task.status, Word::Done | Word::Cancelled);
        let ended = task.finished.filter(|_| is_over);
        let now = self.now.unwrap_or(task.updated);
        let held = self.open.ages.ended.take();
        self.open.ages.ended = ended.map(|since| age::told(held, since, now, words::long_ago, cx));
    }

    pub(crate) fn toggle_card(&mut self, link: &str, cx: &mut Context<Self>) {
        if !self.open.unfolded.remove(link) {
            self.open.unfolded.insert(link.to_owned());
        }
        cx.notify();
    }

    pub(crate) fn more_links(&mut self, cx: &mut Context<Self>) {
        if let Some(links) = &mut self.open.links {
            links.more(cx);
        }
    }

    pub(crate) fn more_people(&mut self, cx: &mut Context<Self>) {
        if let Some(people) = &mut self.open.people {
            people.more(cx);
        }
    }
}
