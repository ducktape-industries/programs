//! Tasks: a section per status, each newest first and its rows items over bars on one time axis,
//! and the task picked: its head with its brief, NOW and every link under its kind, each read in
//! place, over its conversation, where its steps stand as rows, read again whenever task writes.
mod detail;
mod notifier;
mod read;
mod rename;
mod river;
mod rows;
mod sections;
mod sessions;
#[cfg(test)]
mod tests;
mod told;
mod ui;
mod words;

use std::collections::{BTreeSet, HashMap};

use ::task_contract::tables::{BRIEFS, COUNTS, LINK_KINDS, LINKS, PARTICIPANTS, STEPS, TASKS};
use conversations_contract::frame::{
    LANDED, Landed, ROWS, Rows, RowsAsk, THREAD_OPEN, ThreadOpened,
};
use serde::{Deserialize, Serialize};
use view::Paged;
use view::methods::{
    ChainHeads, Change, FrameAnswer, FrameAnswering, HostRoute, HostSession, HostShowing,
    HostTitle, LinkWindow,
};
use view::prelude::*;

pub use crate::notifier::TaskTitles;
use crate::read::{Written, links_of, links_page, people_page, read_brief, read_head, steps_page};
pub use crate::river::Period;
view::export_notifier!(TaskTitles);
use crate::sections::Folded;
use crate::words::tab_title;

pub const PAGE: u64 = 20;

#[derive(Default, Serialize, Deserialize)]
pub struct Tasks {
    pub(crate) opened: Option<u32>,
    pub(crate) period: Period,
    pub(crate) task: Reread<Option<Head>>,
    pub(crate) brief: Reread<Option<Said>>,
    #[serde(default)]
    pub(crate) list_w: f32,
    #[serde(default)]
    pub(crate) folded: Folded,
    #[serde(default)]
    pub(crate) links_open: bool,
    #[serde(default)]
    pub(crate) preamble_open: bool,
    #[serde(default)]
    pub(crate) sessions_folded: bool,
    #[serde(default)]
    pub(crate) sessions_pinned: bool,
    #[serde(default)]
    pub(crate) sessions_w: f32,
    #[serde(skip)]
    pub(crate) sections: Vec<(Word, Listed<Row>)>,
    #[serde(skip)]
    pub(crate) counts: Reread<Vec<(Word, u64)>>,
    #[serde(skip)]
    pub(crate) links: Option<Listed<(String, Option<String>)>>,
    #[serde(skip)]
    pub(crate) unfolded: BTreeSet<String>,
    #[serde(skip)]
    pub(crate) people: Option<Listed<u64>>,
    #[serde(skip)]
    pub(crate) sessions: sessions::Sessions,
    #[serde(skip)]
    pub(crate) rows_rev: u64,
    #[serde(skip)]
    pub(crate) talk: crate::rows::Held,
    #[serde(skip)]
    pub(crate) told: crate::told::Told,
    #[serde(skip)]
    pub(crate) width: f32,
    #[serde(skip)]
    pub(crate) pane_w: f32,
    #[serde(skip)]
    pub(crate) frame_h: f32,
    #[serde(skip)]
    pub(crate) now: Option<u64>,
    #[serde(skip)]
    chain: Option<String>,
    #[serde(skip)]
    pub(crate) names: HashMap<u64, Option<identity_contract::Profile>>,
    #[serde(skip)]
    naming: HashMap<u64, view::Task<()>>,
    #[serde(skip)]
    title: Option<String>,
    #[serde(skip)]
    showing: Option<String>,
    #[serde(skip)]
    pub(crate) visits: view::Visits,
    #[serde(skip)]
    pub(crate) labels: view::labels::Labels,
    #[serde(skip)]
    landing: Option<u64>,
    #[serde(skip)]
    pub(crate) renaming: Option<rename::Renaming>,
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
    pub by: u64,
    pub time: u64,
}

/// A listing of task read a page at a time, the view drawn again as its pages land.
pub(crate) struct Listed<T> {
    pages: Paged<T, Tasks>,
}

/// What a list shows of a listing: the rows read, whether more follow, and how its read went.
pub(crate) struct Held<T> {
    pub(crate) rows: Vec<T>,
    pub(crate) more: bool,
    pub(crate) loading: bool,
    pub(crate) failed: Option<Error>,
}

impl<T: Clone + PartialEq + 'static> Listed<T> {
    fn newest_first<F, K: Ord>(
        ask: impl Fn(Option<Vec<u8>>) -> F + 'static,
        key: impl Fn(&T) -> K + 'static,
        at: impl Fn(&mut Tasks) -> Option<&mut Paged<T, Tasks>> + 'static,
        cx: &mut Context<Tasks>,
    ) -> Listed<T>
    where
        F: Future<Output = Result<(Vec<T>, Option<Vec<u8>>), Error>> + 'static,
    {
        Listed {
            pages: Paged::newest_first(ask, key, at, cx),
        }
    }

    fn put(&mut self, held: impl Fn(&T) -> bool, row: Option<T>, cx: &mut Context<Tasks>) -> bool {
        self.pages.put(held, row, cx)
    }

    pub(crate) fn pages_mut(&mut self) -> &mut Paged<T, Tasks> {
        &mut self.pages
    }

    pub(crate) fn held(&self) -> Held<T> {
        let pages = &self.pages;
        Held {
            rows: pages.rows().to_vec(),
            more: pages.goes_on(),
            loading: pages.is_loading(),
            failed: pages.failed().cloned(),
        }
    }

    fn more(&mut self, cx: &mut Context<Tasks>) {
        let held = self.pages.rows().len();
        self.pages.show(held..held + 1, cx);
    }

    fn reread(&mut self, cx: &mut Context<Tasks>) {
        self.pages.reread(cx);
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

fn list_bounds(width: f32) -> (f32, f32) {
    let side = design::width::SIDE as f32;
    (side, (width - design::width::DETAIL as f32).max(side))
}

pub fn list_width(dragged: f32, width: f32) -> f32 {
    let (side, widest) = list_bounds(width);
    let wanted = match dragged > 0. {
        true => dragged,
        false => width * ui::LIST_SHARE,
    };
    wanted.clamp(side, widest)
}

pub(crate) fn list_held(dragged: f32, width: f32) -> design::Held {
    let (side, widest) = list_bounds(width);
    design::Held::before(list_width(dragged, width), side, widest)
}

/// Where the opened task's sessions are drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    /// Out of sight, behind the title row's toggle.
    Folded,
    /// Beside the conversation, which keeps the rest of the pane.
    Docked,
    /// Over the conversation's right edge, which keeps its whole width under them.
    Over,
}

pub fn sessions_fit(pane: f32) -> bool {
    design::docks(
        pane,
        design::width::DETAIL as f32,
        design::width::SIDE as f32,
    )
}

fn sessions_bounds(pane: f32) -> (f32, f32) {
    let side = design::width::SIDE as f32;
    (side, (pane - design::width::DETAIL as f32).max(side))
}

pub fn sessions_width(dragged: f32, pane: f32) -> f32 {
    let (side, widest) = sessions_bounds(pane);
    let wanted = match dragged > 0. {
        true => dragged,
        false => side,
    };
    wanted.clamp(side, widest)
}

pub(crate) fn sessions_held(dragged: f32, pane: f32) -> design::Held {
    let (side, widest) = sessions_bounds(pane);
    design::Held::after(sessions_width(dragged, pane), side, widest)
}

fn answer(host: Host, ask: u64, body: Vec<u8>, cx: &mut Context<Tasks>) {
    let answered = host.ask::<FrameAnswer>(FrameAnswering { ask, body });
    cx.spawn(async move |_, _| {
        let _ = answered.await;
    })
    .detach();
}

impl View for Tasks {
    const NAME: &'static str = "Tasks";
    const DESCRIPTION: &'static str =
        "Every task on one time axis, and each task's NOW over its conversation and its steps.";
    const ICON: &'static str = "icons/list-checks.svg";
    const TINT: Tint = Tint::Green;
    const GROUP: &'static str = "Work";
    const TAKES: &'static [&'static str] = &["ducktape-industries/task/task"];
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Program,
        Capability::Chain,
        Capability::Link,
        Capability::Store,
        Capability::Blob,
        Capability::Op,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(320.);

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.follow::<HostRoute>((), |view, route, cx| match route {
            Ok(route) => {
                view.visits.routed();
                view.routed(&route, cx);
            }
            Err(refused) => cx.log_refused("the route", &refused),
        })
        .detach();
        view::Visits::follow(
            cx,
            |view| &mut view.visits,
            |view, place, cx| {
                view.visits.returned();
                let place = String::from_utf8(place).unwrap_or_default();
                view.open(words::route_of(&place), cx);
            },
        );
        cx.follow::<view::methods::WatchItemAsks>((), |_, ask, cx| match ask {
            Ok(ask) => {
                let item = words::item_of(&ask.route);
                let answer = view::methods::ItemIs { ask: ask.ask, item };
                cx.host().notify::<view::methods::AnswerItem>(answer);
            }
            Err(refused) if refused.code == view::methods::refusal::UNKNOWN_REQUEST => {}
            Err(refused) => cx.log_refused("the host's item asks", &refused),
        })
        .detach();
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => view.chain = Some(session.chain_id),
            Err(refused) => cx.log_refused("the session", &refused),
        })
        .detach();
        cx.follow_reads::<::task_contract::Contract>(
            &[
                &TASKS,
                &COUNTS,
                &BRIEFS,
                &LINKS,
                &LINK_KINDS,
                &STEPS,
                &PARTICIPANTS,
            ],
            |view, change, cx| match change {
                Ok(change) => view.task_moved(change, cx),
                Err(refused) => cx.log_refused("task's changes", &refused),
            },
        )
        .detach();
        cx.follow::<ChainHeads>((), |view, head, cx| match head {
            Ok(head) => view.ticked(head.time, cx),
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
        self.reread_sections(cx);
        if let Some(links) = &mut self.links {
            links.reread(cx);
        }
        if let Some(people) = &mut self.people {
            people.reread(cx);
        }
        self.rows_rev += 1;
        self.reread_task(cx);
        cx.notify();
    }

    fn task_moved(&mut self, change: Option<Change>, cx: &mut Context<Self>) {
        let Some(change) = change else {
            return self.reread(cx);
        };
        let written = Written::of(&change.keys);
        if !written.tasks.is_empty() {
            self.tasks_written(written.tasks.iter().copied().collect(), cx);
        }
        if written.counts {
            self.reread_counts(cx);
        }
        let Some(task) = self.opened else {
            return;
        };
        if written.tasks.contains(&task) {
            self.reread_head(cx);
        }
        if written.briefs.contains(&task) {
            self.reread_brief(cx);
        }
        let links: Vec<String> = (written.links.iter())
            .filter(|(at, _)| *at == task)
            .map(|(_, link)| link.clone())
            .collect();
        if !links.is_empty() {
            self.links_written(task, links, cx);
        }
        if let Some(people) = &mut self.people {
            let joined = written.people.iter().filter(|(at, _)| *at == task);
            for account in joined.map(|(_, account)| *account) {
                people.put(|held| *held == account, Some(account), cx);
            }
        }
        if written.steps.contains(&task) {
            self.rows_rev += 1;
            cx.notify();
        }
    }

    fn links_written(&mut self, task: u32, links: Vec<String>, cx: &mut Context<Self>) {
        let host = cx.host();
        cx.spawn(async move |view, cx| {
            let read = links_of(host, task, links.clone()).await;
            let _ = view.update(cx, |view, cx| view.links_landed(task, &links, read, cx));
        })
        .detach();
    }

    fn links_landed(
        &mut self,
        task: u32,
        links: &[String],
        read: Result<Vec<(String, Option<String>)>, Error>,
        cx: &mut Context<Self>,
    ) {
        let found = match read {
            Ok(found) => found,
            Err(refused) => return cx.log_refused("the links a block wrote", &refused),
        };
        let still_open = self.opened == Some(task);
        let Some(held) = self.links.as_mut().filter(|_| still_open) else {
            return;
        };
        for link in links {
            let row = found.iter().find(|(at, _)| at == link).cloned();
            held.put(|(at, _)| at == link, row, cx);
        }
    }

    pub(crate) fn reread_task(&mut self, cx: &mut Context<Self>) {
        self.reread_head(cx);
        self.reread_brief(cx);
    }

    fn reread_head(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.task,
            |view, cx| read_head(cx.host(), view.opened),
            Self::reread_head,
        );
    }

    fn reread_brief(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.brief,
            |view, cx| read_brief(cx.host(), view.opened),
            Self::reread_brief,
        );
    }

    fn list(&mut self, cx: &mut Context<Self>) {
        if self.sections.is_empty() {
            self.list_sections(cx);
        }
        self.links = None;
        self.unfolded.clear();
        self.people = None;
        self.sessions = sessions::Sessions::default();
        let Some(task) = self.opened else {
            return;
        };
        let host = cx.host();
        self.links = Some(Listed::newest_first(
            move |after| links_page(host.clone(), task, after),
            |link: &(String, Option<String>)| std::cmp::Reverse(link.0.clone()),
            |view: &mut Tasks| view.links.as_mut().map(Listed::pages_mut),
            cx,
        ));
        let host = cx.host();
        self.people = Some(Listed::newest_first(
            move |after| people_page(host.clone(), task, after),
            |account: &u64| std::cmp::Reverse(*account),
            |view: &mut Tasks| view.people.as_mut().map(Listed::pages_mut),
            cx,
        ));
        sessions::stand(self, task, cx);
    }

    fn routed(&mut self, route: &str, cx: &mut Context<Self>) {
        let landing = words::landing_of(route);
        self.open(landing.map(|(task, _)| task), cx);
        if let Some(seq) = landing.and_then(|(_, seq)| seq) {
            self.landing = Some(seq);
        }
    }

    pub(crate) fn open(&mut self, task: Option<u32>, cx: &mut Context<Self>) {
        if self.opened != task {
            self.opened = task;
            self.renaming = (self.renaming.take()).filter(|renaming| Some(renaming.task) == task);
            self.landing = None;
            self.rows_rev += 1;
            *self.task = Loadable::Idle;
            *self.brief = Loadable::Idle;
            self.reread_task(cx);
            self.list(cx);
        }
        self.settle(cx);
        cx.notify();
    }

    pub(crate) fn back(&mut self, cx: &mut Context<Self>) {
        self.visits.replaces();
        self.open(None, cx);
    }

    pub(crate) fn step_back(&mut self, cx: &mut Context<Self>) {
        match self.visits.pops(1) {
            true => self.back(cx),
            false => self.visits.back(cx),
        }
    }

    pub(crate) fn pick_period(&mut self, period: Period, cx: &mut Context<Self>) {
        self.period = period;
        cx.notify();
    }

    pub(crate) fn drag_list(&mut self, dx: f32) {
        let (side, widest) = list_bounds(self.width);
        self.list_w = (list_width(self.list_w, self.width) + dx).clamp(side, widest);
    }

    pub(crate) fn placement(&self) -> Placement {
        match (
            sessions_fit(self.pane_w),
            self.sessions_folded,
            self.sessions_pinned,
        ) {
            (true, false, _) => Placement::Docked,
            (false, _, true) => Placement::Over,
            (true, true, _) | (false, _, false) => Placement::Folded,
        }
    }

    pub(crate) fn toggle_sessions(&mut self, cx: &mut Context<Self>) {
        match sessions_fit(self.pane_w) {
            true => self.sessions_folded = !self.sessions_folded,
            false => self.sessions_pinned = !self.sessions_pinned,
        }
        cx.notify();
    }

    pub(crate) fn drag_sessions(&mut self, dx: f32) {
        let (side, widest) = sessions_bounds(self.pane_w);
        self.sessions_w = (sessions_width(self.sessions_w, self.pane_w) - dx).clamp(side, widest);
    }

    pub(crate) fn toggle_card(&mut self, link: &str, cx: &mut Context<Self>) {
        if !self.unfolded.remove(link) {
            self.unfolded.insert(link.to_owned());
        }
        cx.notify();
    }

    pub(crate) fn toggle_links(&mut self, cx: &mut Context<Self>) {
        self.links_open = !self.links_open;
        cx.notify();
    }

    pub(crate) fn toggle_preamble(&mut self, cx: &mut Context<Self>) {
        self.preamble_open = !self.preamble_open;
        cx.notify();
    }

    fn link_of(&self, task: u32) -> Option<String> {
        let chain = self.chain.as_ref()?;
        let number = task.to_string();
        ducklink::mint(chain, ::task_contract::PROGRAM, &[number.as_str()])
    }

    pub(crate) fn pick(&mut self, task: u32, in_a_new_window: bool, cx: &mut Context<Self>) {
        match in_a_new_window {
            true => self.open_in_a_new_window(task, cx),
            false => self.open(Some(task), cx),
        }
    }

    fn open_in_a_new_window(&mut self, task: u32, cx: &mut Context<Self>) {
        let Some(link) = self.link_of(task) else {
            return;
        };
        let opened = cx.host().ask::<LinkWindow>(link);
        cx.land(opened, |_, opened, cx| {
            if let Err(refusal) = opened {
                cx.log_refused("the task's window", &refusal);
            }
        })
        .detach();
    }

    fn talk_at(&self) -> Option<conversations_contract::Address> {
        let task = ::task_contract::resource(self.opened?);
        Some(conversations_contract::Address::in_thread(task, None))
    }

    pub(crate) fn talk_link(&self) -> Option<String> {
        let chain = self.chain.as_ref()?;
        let path = conversations_contract::link::path(&self.talk_at()?, self.landing);
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        ducklink::mint(chain, conversations_contract::PROGRAM, &path)
    }

    pub(crate) fn open_apart(&mut self, cx: &mut Context<Self>) {
        if let Some(link) = self.opened.and_then(|task| self.link_of(task)) {
            cx.host().open_link_pane(&link);
        }
    }

    pub(crate) fn frame_asked(&mut self, asked: &view::FrameAsked, cx: &mut Context<Self>) {
        if asked.kind == LANDED {
            let landed = conversations_contract::frame::decode::<Landed>(&asked.body);
            let taken = landed.is_some_and(|landed| {
                Some(landed.at) == self.talk_at() && Some(landed.seq) == self.landing
            });
            if taken {
                self.landing = None;
                cx.notify();
            }
            return;
        }
        let Some(ask) = asked.ask else {
            return;
        };
        let host = cx.host();
        if asked.kind == THREAD_OPEN {
            let below = conversations_contract::frame::encode(&ThreadOpened::Below);
            return answer(host, ask, below, cx);
        }
        let rows_ask = match asked.kind == ROWS {
            true => conversations_contract::frame::decode::<RowsAsk>(&asked.body),
            false => None,
        };
        let (Some(task), Some(rows_ask)) = (self.opened, rows_ask) else {
            return answer(host, ask, Vec::new(), cx);
        };
        let read = steps_page(host.clone(), task, rows_ask.after);
        let chain = self.chain.clone();
        cx.spawn(async move |this, cx| {
            let page = read.await;
            let wanted = match &page {
                Ok((steps, _)) => {
                    (this.update(cx, |view, _| view.told.wanted(task, steps))).unwrap_or_default()
                }
                Err(_) => Vec::new(),
            };
            let found = match chain {
                Some(chain) => crate::told::read_all(host, chain, wanted).await,
                None => Vec::new(),
            };
            let _ = this.update(cx, |view, cx| {
                view.told.keep(task, found);
                view.rows_read(ask, task, page, cx)
            });
        })
        .detach();
    }

    fn rows_read(
        &mut self,
        ask: u64,
        task: u32,
        page: Result<(Vec<::task_contract::Step>, Option<Vec<u8>>), Error>,
        cx: &mut Context<Self>,
    ) {
        let rows = match page {
            Ok((steps, next)) => {
                let labels = &self.labels;
                let label = |link: &str| labels.shown(link).to_string();
                self.talk.page(task, steps, next, &label, &self.told)
            }
            Err(_) => Rows::default(),
        };
        answer(
            cx.host(),
            ask,
            conversations_contract::frame::encode(&rows),
            cx,
        );
    }

    pub(crate) fn show_labels(&mut self, cx: &mut Context<Self>) {
        let Some(chain) = self.chain.clone() else {
            return;
        };
        let linked: Vec<String> = held(self.links.as_ref())
            .rows
            .into_iter()
            .map(|(link, _)| link)
            .collect();
        self.labels
            .show(&chain, linked, PAGE, cx, |view: &mut Tasks| {
                &mut view.labels
            });
    }

    pub(crate) fn more_links(&mut self, cx: &mut Context<Self>) {
        if let Some(links) = &mut self.links {
            links.more(cx);
        }
    }

    pub(crate) fn more_people(&mut self, cx: &mut Context<Self>) {
        if let Some(people) = &mut self.people {
            people.more(cx);
        }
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
        let depth = usize::from(self.opened.is_some());
        self.visits.settle(depth, showing.clone().into_bytes(), cx);
        if self.showing.as_ref() != Some(&showing) {
            cx.host().notify::<HostShowing>(showing.clone());
            self.showing = Some(showing);
        }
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
                let read = host
                    .query(identity_contract::ask::Profile { number: account })
                    .await;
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
