//! The task opened: each read of it, and what a person unfolded in it. Another task
//! opened, or another reader seated, replaces it whole, so an answer about the task left has nowhere
//! to land in this one.
use std::collections::BTreeSet;
use std::rc::Rc;

use days_view::OnDays;
use error::code::UNAUTHORIZED;
use identity_role::Kind;
use messaging_trait::Speaker;
use store::said::Line;
use view::Paged;
use view::accounts::Read;
use view::labels::{Labels, Standings};
use view::prelude::*;

use crate::flow::{Flow, Landing};
use crate::list::List;
use crate::read::{links_page, people_page, read_brief, read_head, read_speakers};
use crate::record::Record;
use crate::sessions::Sessions;
use crate::typed::Field;
use crate::words::whole;
use crate::{Head, Opening, PAGE, Said, Tasks};

#[derive(Default)]
pub(crate) struct OpenTask {
    pub(crate) called: Option<String>,
    pub(crate) head: Reread<Option<Rc<Head>>>,
    pub(crate) brief: Reread<Option<Said>>,
    pub(crate) links: Option<Paged<(String, Option<String>), Tasks>>,
    pub(crate) people: Option<Paged<u64, Tasks>>,
    pub(crate) went: Option<Paged<Line, Tasks>>,
    pub(crate) unfolded: BTreeSet<String>,
    pub(crate) labels: Labels,
    pub(crate) standings: Standings,
    pub(crate) speakers: Reread<Vec<Speaker>>,
    pub(crate) summary: Option<bool>,
    pub(crate) days: OnDays,
    pub(crate) flow: Flow,
    pub(crate) sessions: Option<Entity<Sessions>>,
    pub(crate) record: Record,
    pub(crate) landing: Option<Landing>,
    /// The message the link that opened it names, which a card shows alone.
    pub(crate) named: Option<u64>,
    /// How tall a card laid out what the task says of itself now.
    pub(crate) now_h: f32,
    pub(crate) talk_stands: bool,
    pub(crate) card: view::CardOpens,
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

    pub(crate) fn shows_summary(&self) -> bool {
        self.summary == Some(true)
    }

    pub(crate) fn told_brief(&self) -> Option<&Said> {
        self.brief.ready()?.as_ref()
    }
}

impl days_view::HasDays for Tasks {
    fn on_days(&mut self) -> &mut OnDays {
        &mut self.open.days
    }
}

impl Tasks {
    fn opens_summary(&self) -> Option<bool> {
        let task = self.open.head()?;
        if crate::turns::awaits_owner(self, task) {
            return None;
        }
        let folded = task.now.trim().is_empty() || self.open.speakers.failed().is_some();
        if folded {
            return Some(false);
        }
        let names = self.accounts.names();
        let speakers = self.open.speakers.ready()?;
        let mut reading = false;
        for account in speakers.iter().filter_map(|s| s.who.account()) {
            if Some(account) == task.owner {
                continue;
            }
            match names.read(account) {
                Read::Coming => reading = true,
                Read::Is(who) if matches!(who.kind(), Some(Kind::System(_))) => {}
                Read::Is(_) | Read::Nobody => return Some(false),
            }
        }
        match reading {
            true => self.accounts.refused().map(|_| false),
            false => Some(true),
        }
    }

    pub(crate) fn settle_summary(&mut self, cx: &mut Context<Self>) {
        if self.open.summary.is_none() {
            self.open.summary = self.opens_summary();
            if self.open.summary.is_some() {
                cx.notify();
            }
        }
    }

    pub(super) fn open(&mut self, task: Option<u32>, opening: Opening, cx: &mut Context<Self>) {
        self.list().update(cx, List::leave_pictures);
        let changed = self.opened != task;
        self.opened = task;
        self.opening = opening;
        if changed || opening == Opening::Linked {
            self.leave_details_in_place(cx);
        }
        if changed {
            self.picking = None;
            self.let_untried_words_go();
            self.show(cx);
        }
        cx.notify();
    }

    pub(crate) fn read_anew(&mut self, cx: &mut Context<Self>) {
        let (landing, named) = (self.open.landing.take(), self.open.named);
        let called = self.open.called.take();
        let summary = self.open.summary;
        self.show(cx);
        self.open.summary = summary;
        self.open.called = called;
        self.open.landing = landing;
        self.open.named = named;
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
        self.read_how_it_went(task, cx);
        self.read_sessions(cx);
        self.read_asked_in(cx);
        if let Some(link) = self.link_of(task) {
            days_view::read(self, link, self.account(), cx);
        }
    }

    fn read_head(&mut self, cx: &mut Context<Self>) {
        let Some(task) = self.opened else {
            return;
        };
        let change = self.change_awaits_a_read(task);
        let title = self.typing_awaits_a_read(task, Field::Title);
        if change | title {
            self.open.head.ask_anew();
        }
        cx.reread_then(
            self,
            |view| &mut view.open.head,
            move |view, reading| {
                view.change_begins_a_read(task);
                view.typing_begins_a_read(task, Field::Title);
                let read = read_head(reading.host(), task);
                async move { Ok(read.await?.map(Rc::new)) }
            },
            Self::read_head,
            move |view, cx| {
                let change = view.change_was_read(task);
                let title = view.typing_was_read(task, Field::Title);
                if change | title {
                    cx.notify();
                }
            },
        );
    }

    pub(crate) fn read_head_again(&mut self, task: u32, cx: &mut Context<Self>) {
        if self.opened == Some(task) {
            self.read_head(cx);
        }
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
        let brief = self.typing_awaits_a_read(task, Field::Brief);
        if brief {
            self.open.brief.ask_anew();
        }
        cx.reread_then(
            self,
            |view| &mut view.open.brief,
            move |view, reading| {
                view.typing_begins_a_read(task, Field::Brief);
                read_brief(reading.host(), task)
            },
            Self::read_brief,
            move |view, cx| {
                if view.typing_was_read(task, Field::Brief) {
                    cx.notify();
                }
            },
        );
    }

    pub(crate) fn read_brief_again(&mut self, task: u32, cx: &mut Context<Self>) {
        if self.opened == Some(task) {
            self.read_brief(cx);
        }
    }

    pub(crate) fn show_linked(&mut self, cx: &mut Context<Self>) {
        let Some(chain) = self.chain.clone() else {
            return;
        };
        let linked = self.open.links.iter().flat_map(|links| links.rows());
        let linked: Vec<String> = linked.map(|(link, _)| link.clone()).collect();
        let waited = self.open.head().into_iter().flat_map(|task| &task.waits);
        let waited = waited.map(|wait| wait.link.clone());
        let open_until = (self.open.head()).and_then(|task| task.open_until.clone());
        let happened = self.open.record.links();
        let brief = self.open.told_brief().map(|brief| brief.what.as_str());
        let now = self.open.head().map(|task| task.now.as_str());
        let before = self.open.said_before().iter();
        let before = before.map(|line| line.text.as_str());
        let written = brief.into_iter().chain(now).chain(before);
        let written = written.flat_map(|written| {
            let said = whole(self.faces(), written);
            markdown::labels::bare_links(&said)
        });
        let shown: Vec<String> = (linked.iter().cloned())
            .chain(waited)
            .chain(open_until)
            .chain(written)
            .chain(happened)
            .collect();
        (self.open.labels).show(&chain, shown, PAGE, cx, |view: &mut Tasks| {
            &mut view.open.labels
        });
        (self.open.standings).show(&chain, linked, PAGE, cx, |view: &mut Tasks| {
            &mut view.open.standings
        });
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
