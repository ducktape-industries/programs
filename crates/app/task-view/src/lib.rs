//! Tasks: every task newest first, each row its item over its bar on one time axis, and the task
//! picked beside the list as forge draws a change: its head, one timeline from its brief to the
//! reply box and its facts in a panel, each read a page at a time and again whenever task writes.
mod detail;
mod read;
mod river;
#[cfg(test)]
mod tests;
mod timeline;
mod ui;
mod words;

use std::collections::{BTreeSet, HashMap};

use serde::{Deserialize, Serialize};
use view::methods::{ChainHeads, HostRoute, HostSession, HostShowing, HostTitle};
use view::prelude::*;
use view::{Paged, TextField};

use crate::read::{
    kinds_page, links_page, people_page, post_reply, read_brief, read_head, river_page, steps_page,
};
pub use crate::river::Period;
pub use crate::timeline::{Checks, Entry, Line, Shape};
use crate::words::{route_of, tab_title};

pub const PAGE: u64 = 20;

#[derive(Default, Serialize, Deserialize)]
pub struct Tasks {
    pub(crate) opened: Option<u32>,
    pub(crate) period: Period,
    pub(crate) task: Reread<Option<Head>>,
    pub(crate) brief: Reread<Option<Said>>,
    #[serde(skip)]
    pub(crate) rows: Option<Listed<Row>>,
    #[serde(skip)]
    pub(crate) links: Option<Listed<String>>,
    #[serde(skip)]
    pub(crate) kinds: Option<Listed<(String, String)>>,
    #[serde(skip)]
    pub(crate) people: Option<Listed<u64>>,
    #[serde(skip)]
    pub(crate) steps: Option<Listed<Entry>>,
    #[serde(skip)]
    pub(crate) reading: Option<String>,
    #[serde(skip)]
    pub(crate) facts_over: bool,
    #[serde(skip)]
    pub(crate) checks_unfolded: BTreeSet<String>,
    #[serde(skip)]
    pub(crate) reply: TextField,
    #[serde(skip)]
    pub(crate) replying: Replying,
    #[serde(skip)]
    pub(crate) now: Option<u64>,
    #[serde(skip)]
    chain: Option<String>,
    #[serde(skip)]
    pub(crate) names: HashMap<u64, Option<identity::Profile>>,
    #[serde(skip)]
    naming: HashMap<u64, view::Task<()>>,
    #[serde(skip)]
    title: Option<String>,
    #[serde(skip)]
    showing: Option<String>,
    #[serde(skip)]
    pub(crate) labels: view::labels::Labels,
}

/// One task as the list shows it: its item and what its bar spans.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Row {
    pub id: u32,
    pub title: String,
    pub status: Word,
    pub owner: Option<u64>,
    pub now: String,
    pub opened: u64,
    pub finished: Option<u64>,
    pub updated: u64,
    pub updated_by: u64,
}

/// A status as the view names and tints it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Word {
    Active,
    Waiting,
    #[default]
    Todo,
    Done,
    Cancelled,
}

impl Word {
    pub fn is_finished(self) -> bool {
        matches!(self, Word::Done | Word::Cancelled)
    }
}

/// One task opened: its row as its head shows it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Head {
    pub id: u32,
    pub title: String,
    pub status: Word,
    pub owner: Option<u64>,
    pub requester: Option<u64>,
    pub now: String,
    pub steps: u32,
    pub opened: Said,
}

/// One stamp of the task's own (its opening, its brief): what it says, who wrote it and when.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Said {
    pub what: String,
    pub link: Option<String>,
    pub by: u64,
    pub time: u64,
    pub sets_now: bool,
}

/// Where the reply box stands: ready, a reply on its way, or why the last one was refused.
#[derive(Clone, Debug, Default)]
pub(crate) enum Replying {
    #[default]
    Ready,
    Sending,
    Refused(Error),
}

/// A listing of task read a page at a time, the view drawn again as its pages land.
pub(crate) struct Listed<T> {
    pages: Entity<Paged<T>>,
    _landed: Subscription,
}

/// What a list shows of a listing: the rows read, whether more follow, and how its read went.
pub(crate) struct Held<T> {
    pub(crate) rows: Vec<T>,
    pub(crate) more: bool,
    pub(crate) loading: bool,
    pub(crate) failed: Option<Error>,
}

impl<T: Clone + PartialEq + 'static> Listed<T> {
    fn new<F>(ask: impl Fn(Option<Vec<u8>>) -> F + 'static, cx: &mut Context<Tasks>) -> Listed<T>
    where
        F: Future<Output = Result<(Vec<T>, Option<Vec<u8>>), Error>> + 'static,
    {
        let pages = cx.new(|cx| Paged::new(ask, cx));
        let landed = cx.observe(&pages, |_, _, cx| cx.notify());
        Listed {
            pages,
            _landed: landed,
        }
    }

    pub(crate) fn held(&self) -> Held<T> {
        self.pages.read(|pages| Held {
            rows: pages.rows().to_vec(),
            more: pages.count() > pages.rows().len(),
            loading: pages.is_loading(),
            failed: pages.failed().cloned(),
        })
    }

    fn more(&self, cx: &mut Context<Tasks>) {
        let held = self.pages.read(|pages| pages.rows().len());
        self.pages
            .update(cx, |pages, cx| pages.show(held..held + 1, cx));
    }

    fn reread(&self, cx: &mut Context<Tasks>) {
        self.pages.update(cx, |pages, cx| pages.reread(cx));
    }
}

pub(crate) fn held<T: Clone + PartialEq + 'static>(listed: Option<&Listed<T>>) -> Held<T> {
    match listed {
        Some(listed) => listed.held(),
        None => Held {
            rows: Vec::new(),
            more: false,
            loading: true,
            failed: None,
        },
    }
}

impl View for Tasks {
    const NAME: &'static str = "Tasks";
    const DESCRIPTION: &'static str =
        "Every task on one time axis, and each task's timeline, facts and conversation.";
    const ICON: &'static str = "icons/list-checks.svg";
    const TINT: Tint = Tint::Green;
    const GROUP: &'static str = "Work";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Program,
        Capability::Op,
        Capability::Chain,
        Capability::Link,
        Capability::Store,
        Capability::Blob,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(320.);

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.follow::<HostRoute>((), |view, route, cx| match route {
            Ok(route) => view.open(route_of(&route), cx),
            Err(refused) => cx.log_refused("the route", &refused),
        })
        .detach();
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => view.chain = Some(session.chain_id),
            Err(refused) => cx.log_refused("the session", &refused),
        })
        .detach();
        cx.follow::<Changes<::task::Task>>((), |view, change, cx| match change {
            Ok(_) => view.reread(cx),
            Err(refused) => cx.log_refused("task's changes", &refused),
        })
        .detach();
        cx.follow::<ChainHeads>((), |view, head, cx| match head {
            Ok(head) => {
                view.now = Some(head.time);
                cx.notify();
            }
            Err(refused) => cx.log_refused("the chain's heads", &refused),
        })
        .detach();
        self.list(cx);
        self.reread_task(cx);
    }
}

export_view!(Tasks);

impl Tasks {
    pub(crate) fn reread(&mut self, cx: &mut Context<Self>) {
        if let Some(rows) = &self.rows {
            rows.reread(cx);
        }
        if let Some(links) = &self.links {
            links.reread(cx);
        }
        if let Some(kinds) = &self.kinds {
            kinds.reread(cx);
        }
        if let Some(people) = &self.people {
            people.reread(cx);
        }
        if let Some(steps) = &self.steps {
            steps.reread(cx);
        }
        self.reread_task(cx);
    }

    pub(crate) fn reread_task(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.task,
            |view, cx| read_head(cx.host(), view.opened),
            Self::reread_task,
        );
        cx.reread(
            self,
            |view| &mut view.brief,
            |view, cx| read_brief(cx.host(), view.opened),
            Self::reread_task,
        );
    }

    fn list(&mut self, cx: &mut Context<Self>) {
        if self.rows.is_none() {
            let host = cx.host();
            self.rows = Some(Listed::new(
                move |after| river_page(host.clone(), after),
                cx,
            ));
        }
        self.links = None;
        self.kinds = None;
        self.people = None;
        self.steps = None;
        let Some(task) = self.opened else {
            return;
        };
        let host = cx.host();
        self.links = Some(Listed::new(
            move |after| links_page(host.clone(), task, after),
            cx,
        ));
        let host = cx.host();
        self.kinds = Some(Listed::new(
            move |after| kinds_page(host.clone(), task, after),
            cx,
        ));
        let host = cx.host();
        self.people = Some(Listed::new(
            move |after| people_page(host.clone(), task, after),
            cx,
        ));
        let host = cx.host();
        self.steps = Some(Listed::new(
            move |after| steps_page(host.clone(), task, after),
            cx,
        ));
    }

    pub(crate) fn open(&mut self, task: Option<u32>, cx: &mut Context<Self>) {
        if self.opened != task {
            self.opened = task;
            self.reading = None;
            self.facts_over = false;
            self.checks_unfolded.clear();
            self.reply = TextField::default();
            self.replying = Replying::Ready;
            *self.task = Loadable::Idle;
            *self.brief = Loadable::Idle;
            self.reread_task(cx);
            self.list(cx);
        }
        self.settle(cx);
        cx.notify();
    }

    pub(crate) fn back(&mut self, cx: &mut Context<Self>) {
        self.open(None, cx);
    }

    pub(crate) fn pick_period(&mut self, period: Period, cx: &mut Context<Self>) {
        self.period = period;
        cx.notify();
    }

    pub(crate) fn read_here(&mut self, link: &str, cx: &mut Context<Self>) {
        let reading_it = self.reading.as_deref() == Some(link);
        self.reading = match reading_it {
            true => None,
            false => Some(link.to_owned()),
        };
        self.facts_over = false;
        cx.notify();
    }

    pub(crate) fn back_to_timeline(&mut self, cx: &mut Context<Self>) {
        self.reading = None;
        cx.notify();
    }

    pub(crate) fn toggle_facts(&mut self, cx: &mut Context<Self>) {
        self.facts_over = !self.facts_over;
        cx.notify();
    }

    pub(crate) fn toggle_checks(&mut self, key: &str, cx: &mut Context<Self>) {
        if !self.checks_unfolded.remove(key) {
            self.checks_unfolded.insert(key.to_owned());
        }
        cx.notify();
    }

    fn task_link(&self) -> Option<String> {
        let chain = self.chain.as_ref()?;
        let number = self.opened?.to_string();
        ducklink::mint(chain, ::task::PROGRAM, &[number.as_str()])
    }

    fn talk_link(&self, thread: Option<u64>) -> Option<String> {
        let chain = self.chain.as_ref()?;
        let at = conversations::Address::in_thread(::task::resource(self.opened?), thread);
        let path = conversations::link::path(&at, None);
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        ducklink::mint(chain, conversations::PROGRAM, &path)
    }

    pub(crate) fn open_apart(&mut self, cx: &mut Context<Self>) {
        if let Some(link) = self.task_link() {
            cx.host().open_link_pane(&link);
        }
    }

    pub(crate) fn open_talk(&mut self, thread: Option<u64>, cx: &mut Context<Self>) {
        if let Some(link) = self.talk_link(thread) {
            cx.host().open_link_pane(&link);
        }
    }

    pub(crate) fn show_labels(&mut self, cx: &mut Context<Self>) {
        let Some(chain) = self.chain.clone() else {
            return;
        };
        let cards = held(self.links.as_ref()).rows.into_iter();
        let marked = held(self.kinds.as_ref())
            .rows
            .into_iter()
            .map(|(link, _)| link);
        let steps = held(self.steps.as_ref()).rows.into_iter();
        let about = steps.filter_map(|entry| match entry.step.what {
            ::task::What::Happened { link, .. } => link,
            ::task::What::Linked(link)
            | ::task::What::Unlinked(link)
            | ::task::What::Kind { link, .. } => Some(link),
            _ => None,
        });
        let links: Vec<String> = cards.chain(marked).chain(about).collect();
        self.labels
            .show(&chain, links, PAGE, cx, |view: &mut Tasks| &mut view.labels);
    }

    pub(crate) fn more_rows(&mut self, cx: &mut Context<Self>) {
        if let Some(rows) = &self.rows {
            rows.more(cx);
        }
    }

    pub(crate) fn more_links(&mut self, cx: &mut Context<Self>) {
        if let Some(links) = &self.links {
            links.more(cx);
        }
    }

    pub(crate) fn more_kinds(&mut self, cx: &mut Context<Self>) {
        if let Some(kinds) = &self.kinds {
            kinds.more(cx);
        }
    }

    pub(crate) fn more_people(&mut self, cx: &mut Context<Self>) {
        if let Some(people) = &self.people {
            people.more(cx);
        }
    }

    pub(crate) fn more_steps(&mut self, cx: &mut Context<Self>) {
        if let Some(steps) = &self.steps {
            steps.more(cx);
        }
    }

    pub(crate) fn send_reply(&mut self, cx: &mut Context<Self>) {
        let text = self.reply.text().trim().to_owned();
        let Some(task) = self.opened else {
            return;
        };
        let sending = matches!(self.replying, Replying::Sending);
        let may_send = !text.is_empty() && !sending;
        if !may_send {
            return;
        }
        self.replying = Replying::Sending;
        cx.notify();
        let posted = post_reply(cx.host(), task, text.clone());
        cx.spawn(async move |this, cx| {
            let posted = posted.await;
            let _ = this.update(cx, |view, cx| view.replied(&text, posted, cx));
        })
        .detach();
    }

    fn replied(&mut self, sent: &str, posted: Result<(), Error>, cx: &mut Context<Self>) {
        self.replying = match posted {
            Ok(()) => Replying::Ready,
            Err(refusal) => Replying::Refused(refusal),
        };
        let landed = matches!(self.replying, Replying::Ready);
        let unchanged = self.reply.text().trim() == sent;
        let clears = landed && unchanged;
        if clears {
            self.reply.reset("");
        }
        cx.notify();
    }

    pub(crate) fn opened_task(&self) -> Option<&Head> {
        match &*self.task {
            Loadable::Ready(Some(task)) | Loadable::Reloading(Some(task), _) => Some(task),
            _ => None,
        }
    }

    pub(crate) fn opened_brief(&self) -> Option<&Said> {
        match &*self.brief {
            Loadable::Ready(Some(brief)) | Loadable::Reloading(Some(brief), _) => Some(brief),
            _ => None,
        }
    }

    pub(crate) fn settle(&mut self, cx: &mut Context<Self>) {
        let title = match (self.opened, self.opened_task()) {
            (Some(_), Some(task)) => tab_title(task.status, task.id, &task.title),
            (Some(id), None) => format!("T-{id}"),
            (None, _) => "Tasks".to_owned(),
        };
        if self.title.as_deref() != Some(title.as_str()) {
            cx.host().notify::<HostTitle>(title.clone());
            self.title = Some(title);
        }
        let showing = self.opened.map(|id| id.to_string()).unwrap_or_default();
        if self.showing.as_ref() != Some(&showing) {
            cx.host().notify::<HostShowing>(showing.clone());
            self.showing = Some(showing);
        }
    }

    pub(crate) fn roster(&self) -> conversations::view::Names {
        conversations::view::Names::from_roster(self.names.values().flatten().cloned())
    }

    pub(crate) fn who(&mut self, account: Option<u64>, cx: &mut Context<Self>) -> String {
        let Some(account) = account else {
            return "no one".to_owned();
        };
        match self.names.get(&account) {
            Some(Some(profile)) => return profile.name.clone(),
            Some(None) => return format!("account {account}"),
            None => {}
        }
        if let std::collections::hash_map::Entry::Vacant(slot) = self.naming.entry(account) {
            let host = cx.host();
            slot.insert(cx.spawn(async move |this, cx| {
                let read = host.query(identity::ask::Profile { number: account }).await;
                let _ = this.update(cx, |view, cx| {
                    view.naming.remove(&account);
                    view.names.insert(account, read.ok().flatten());
                    cx.notify();
                });
            }));
        }
        format!("account {account}")
    }
}
