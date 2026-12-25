//! Tasks: a section per status, its rows items over bars on one time axis, and the task opened or
//! being made: its head with what a person changes of it, its brief, NOW and every link under its
//! kind, each read in place, over its conversation, where its steps stand as rows.
mod age;
mod detail;
mod event;
mod faces;
mod flight;
mod handover;
mod list;
mod making;
mod notifier;
mod opened;
mod panes;
mod read;
mod rename;
mod river;
mod rows;
mod sections;
mod sessions;
mod stages;
mod steer;
mod steps;
#[cfg(test)]
mod tests;
mod told;
mod ui;
mod waits;
mod whom;
mod words;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use view::accounts::{Accounts, Found};
use view::design::{Moves, Said as Tells};
use view::methods::{
    AnswerItem, ChainHeads, Head as Tip, HostRoute, HostSession, ItemIs, LinkPlace, LinkVisit,
    Session, Visit, WatchCreateAsks, WatchItemAsks, refusal,
};
use view::prelude::*;
use view::{Cards, VisitNumber, Visits, Whose};

use crate::list::{Around, Began, List, Picked};
use crate::making::Making;
pub use crate::notifier::TaskTitles;
use crate::opened::OpenTask;
use crate::panes::{Panes, Placement};
use crate::rename::Renaming;
use crate::whom::Picking;
use crate::words::tab_title;
view::export_notifier!(TaskTitles);

pub const PAGE: u64 = 20;
/// What the app's own New menu asks this view to make.
pub(crate) const TASK: &str = "Task";

/// The list and the task opened beside it, and what a person chose of how they stand.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Tasks {
    pub(crate) opened: Option<u32>,
    list: Option<Entity<List>>,
    pub(crate) list_w: f32,
    pub(crate) links_open: bool,
    pub(crate) preamble_open: bool,
    pub(crate) sessions_folded: bool,
    pub(crate) sessions_pinned: bool,
    pub(crate) sessions_w: f32,
    #[serde(skip)]
    pub(crate) open: OpenTask,
    #[serde(skip)]
    pub(crate) renames: BTreeMap<u32, Renaming>,
    #[serde(skip)]
    pub(crate) making: Option<Making>,
    #[serde(skip)]
    pub(crate) picking: Option<Picking>,
    #[serde(skip)]
    pub(crate) people: Found,
    /// What refused the last change of each task.
    #[serde(skip)]
    pub(crate) refusals: BTreeMap<u32, String>,
    #[serde(skip)]
    pub(crate) owners: Moves<u32, Option<u64>>,
    #[serde(skip)]
    pub(crate) owner_faces: Moves<u32, Option<u64>>,
    #[serde(skip)]
    pub(crate) nows: Moves<u32, String>,
    /// Counted across tasks: the conversation asks for its rows again as this moves.
    #[serde(skip)]
    pub(crate) rows_rev: u64,
    #[serde(skip)]
    pub(crate) now: Option<u64>,
    #[serde(skip)]
    account: Option<u64>,
    #[serde(skip)]
    whose: Whose,
    #[serde(skip)]
    pub(crate) chain: Option<String>,
    #[serde(skip)]
    accounts: Accounts,
    #[serde(skip)]
    pub(crate) visits: Visits,
    pub(crate) visit: VisitNumber,
    #[serde(skip)]
    pub(crate) cards: Cards,
    #[serde(skip)]
    pub(crate) card_refused: Option<stages::Refused>,
    #[serde(skip)]
    pub(crate) told: design::Told,
}

/// One task as the list shows it: its item and what its bar spans.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub id: u32,
    pub title: String,
    pub status: Word,
    pub owner: Option<u64>,
    pub now: String,
    pub opened: u64,
    pub finished: Option<u64>,
    pub updated: u64,
    pub people: Vec<u64>,
    pub wait: Option<Wait>,
}

/// What a waiting task waits on: a link, the account whose own answer there ends it, since when,
/// and whether it ended with no one able to tell its owner.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wait {
    pub link: String,
    pub awaited: Option<u64>,
    pub since: u64,
    pub unwoken: bool,
}

/// A status as the view names and tints it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Word {
    Active,
    Waiting,
    #[default]
    Todo,
    Done,
    Cancelled,
}

/// One task opened: its row as its head shows it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Head {
    pub id: u32,
    pub title: String,
    pub status: Word,
    pub owner: Option<u64>,
    pub requester: Option<u64>,
    pub now: String,
    pub steps: u32,
    pub opened: Said,
    pub updated: u64,
    /// Everything it waits on, the first first.
    pub waits: Vec<Wait>,
    pub stages: Vec<StageRow>,
    /// The stage under way, counted from 0: past the last once all are behind it.
    pub stage: u32,
    /// How much of the way is behind it, from 0 to 1.
    pub share: f32,
}

/// One stage of a task's way, as whoever does it named it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StageRow {
    pub name: String,
    pub icon: Option<String>,
    pub color: Option<u32>,
}

/// One stamp of the task's own (its opening, its brief): what it says, who wrote it and when.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Said {
    pub what: String,
    pub by: u64,
    pub time: u64,
}

impl View for Tasks {
    const NAME: &'static str = "Tasks";
    const DESCRIPTION: &'static str =
        "Every task on one time axis, and each task's NOW over its conversation and its steps.";
    const ICON: &'static str = "icons/list-checks.svg";
    const TINT: Tint = Tint::Green;
    const GROUP: &'static str = "Work";
    const TAKES: &'static [&'static str] = &["ducktape-industries/task/task"];
    const CREATES: &'static [&'static str] = &[TASK];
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
        self.accounts = Accounts::follow(cx, |view| &mut view.accounts);
        self.people = Found::who_answer();
        cx.follow::<HostRoute>((), |view, route, cx| match route {
            Ok(route) => {
                view.visits.routed();
                view.routed(&route, cx);
            }
            Err(refused) => cx.log_refused("the route", &refused),
        })
        .detach();
        Visits::follow(
            cx,
            |view| &mut view.visits,
            |view, place, cx| {
                view.visits.returned();
                view.return_to(words::Visit::at(&place), cx);
            },
        );
        Cards::follow(cx, |view| &mut view.cards);
        cx.follow::<WatchItemAsks>((), |_, ask, cx| match ask {
            Ok(ask) => {
                let item = words::item_of(&ask.route);
                cx.host()
                    .notify::<AnswerItem>(ItemIs { ask: ask.ask, item });
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => cx.log_refused("the host's item asks", &refused),
        })
        .detach();
        cx.follow::<WatchCreateAsks>((), |view, ask, cx| match ask {
            Ok(ask) => view.create_asked(ask, cx),
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => cx.log_refused("the host's create asks", &refused),
        })
        .detach();
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => view.seated(session, cx),
            Err(refused) => cx.log_refused("the session", &refused),
        })
        .detach();
        cx.follow::<ChainHeads>((), |view, head, cx| match head {
            Ok(head) => view.ticked(&head, cx),
            Err(refused) => cx.log_refused("the chain's heads", &refused),
        })
        .detach();
        let list = self.list.get_or_insert_with(|| cx.new(|_| List::default()));
        list.update(cx, List::start);
        cx.subscribe(&*list, |view: &mut Tasks, _, picked: &Picked, cx| {
            view.pick(picked, cx)
        })
        .detach();
        cx.subscribe(&*list, |view: &mut Tasks, _, _: &Began, cx| {
            view.begin_task(None, cx);
        })
        .detach();
        self.show(cx);
        cx.observe_self(Self::settle).detach();
    }
}

export_view!(Tasks);

impl Tasks {
    /// The opened task on screen: a new one being made stands over it.
    pub(crate) fn shown(&self) -> Option<u32> {
        self.opened.filter(|_| self.drafted().is_none())
    }

    pub(crate) fn list(&self) -> &Entity<List> {
        self.list.as_ref().expect("held since the view attached")
    }

    fn seated(&mut self, session: Session, cx: &mut Context<Self>) {
        let somebody_else = self.whose.changes(&session);
        let was_told_one = self.chain.replace(session.chain_id).is_some();
        self.account = session.account;
        if somebody_else {
            self.renames.clear();
            self.refusals.clear();
            self.making = None;
            self.picking = None;
            self.card_refused = None;
            self.read_anew(cx);
            self.list().update(cx, List::read_for_another);
        }
        if !was_told_one {
            sessions::read(self, cx);
        }
        cx.notify();
    }

    /// A block has come: the ages it moves are told, and nothing else hears of it.
    fn ticked(&mut self, tip: &Tip, cx: &mut Context<Self>) {
        self.now = Some(tip.time);
        let a_wait_moved = self.open.sessions.a_wait_moved(tip.height, tip.time);
        let sessions_shown = self.placement(cx) != Placement::Folded;
        if a_wait_moved && sessions_shown {
            cx.notify();
        }
        for waited in &self.open.waited {
            waited.update(cx, |age, cx| age.reach(tip.time, cx));
        }
        self.list().update(cx, |list, cx| list.ticked(tip.time, cx));
    }

    fn routed(&mut self, route: &str, cx: &mut Context<Self>) {
        let landing = words::landing_of(route);
        let seq = landing.and_then(|(_, seq)| seq);
        self.go(landing.map(|(task, _)| task), seq, cx);
        if let Some(seq) = seq {
            self.open.landing = Some(seq);
        }
    }

    fn go(&mut self, task: Option<u32>, seq: Option<u64>, cx: &mut Context<Self>) {
        if task.is_some() {
            let landing = seq.map(|seq| seq.to_string());
            (self.visit).opens(self.opened == task, landing.as_deref());
            self.leave_the_new_one(cx);
        }
        self.open(task, cx);
    }

    fn return_to(&mut self, visit: Option<words::Visit>, cx: &mut Context<Self>) {
        if let Some(visit) = visit {
            self.visit.returned(visit.number);
        }
        self.leave_the_new_one(cx);
        self.open(visit.map(|visit| visit.task), cx);
        self.open.landing = None;
    }

    pub(crate) fn back(&mut self, cx: &mut Context<Self>) {
        self.visits.replaces();
        self.open(None, cx);
    }

    pub(crate) fn step_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.visits.pops(1) {
            true => {
                self.back(cx);
                self.gives_the_list_the_keys(window, cx)
            }
            false => self.visits.back(cx),
        }
    }

    pub(crate) fn gives_the_list_the_keys(&self, window: &mut Window, cx: &App) {
        let walked = self.list().get().walked_last();
        if let Some(rows) = walked.filter(|_| self.draws_the_list(cx)) {
            window.focus(rows);
        }
    }

    fn tells(&self) -> (String, Option<Tells>) {
        if let Some(making) = self.drafted() {
            return ("tasks-told-new".to_owned(), making.tells());
        }
        let Some(task) = self.shown().and_then(|_| self.open.head()) else {
            return ("tasks-told".to_owned(), None);
        };
        let faces = self.accounts.faces();
        let is_named = task.owner.is_none_or(|owner| faces.name(owner).is_some());
        let place = format!("tasks-told-{}-{is_named}", task.id);
        let refused = self.refused_rename(task.id).or(self.refusals.get(&task.id));
        let (word, _) = waits::stands(task.status, task.waits.first());
        let stands = format!("{word}. Owner: {}", self.who(task.owner));
        let said = match refused {
            Some(refused) => Tells::alert(refused.clone()),
            None => Tells::polite(stands),
        };
        (place, Some(said))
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

    fn pick(&mut self, picked: &Picked, cx: &mut Context<Self>) {
        match picked.in_a_new_window {
            true => self.open_in_a_new_window(picked.task, cx),
            false => self.go(Some(picked.task), None, cx),
        }
    }

    fn open_in_a_new_window(&mut self, task: u32, cx: &mut Context<Self>) {
        let Some(link) = self.link_of(task) else {
            return;
        };
        let opened = cx
            .host()
            .ask::<LinkVisit>(Visit::to(link, LinkPlace::Window));
        cx.land(opened, |_, opened, cx| {
            if let Err(refusal) = opened {
                cx.log_refused("the task's window", &refusal);
            }
        })
        .detach();
    }

    pub(crate) fn open_apart(&mut self, cx: &mut Context<Self>) {
        if let Some(link) = self.opened.and_then(|task| self.link_of(task)) {
            cx.host().open_link_beside(&link);
        }
    }

    fn settle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.point_at_the_title(window);
        self.look_for_whom(cx);
        self.say_where(cx);
        self.tell_the_list(cx);
        self.show_linked(cx);
        self.age_the_waits(cx);
        sessions::follow(self, cx);
    }

    fn say_where(&mut self, cx: &mut Context<Self>) {
        let title = match (self.shown(), self.open.head()) {
            (Some(_), Some(task)) => tab_title(task.status, task.id, &task.title),
            (Some(id), None) => format!("T-{id}"),
            (None, _) if self.drafted().is_some() => making::NEW.to_owned(),
            (None, _) => "Tasks".to_owned(),
        };
        cx.set_title(title);
        let showing = self.shown().map(|id| id.to_string()).unwrap_or_default();
        let number = self.visit.shown();
        let visit = self.opened.map(|task| words::Visit { task, number });
        let depth = usize::from(visit.is_some());
        let place = visit.map(words::Visit::place).unwrap_or_default();
        self.visits.settle(depth, place, cx);
        cx.set_showing(showing);
    }

    fn tell_the_list(&mut self, cx: &mut Context<Self>) {
        let around = Around {
            chain: self.chain.clone(),
            account: self.account,
            panes: Panes::of(self),
            opened: self.shown(),
        };
        let faces = self.accounts.faces();
        self.list()
            .update(cx, |list, cx| list.stand(around, faces, cx));
    }

    pub(crate) fn who(&self, account: Option<u64>) -> String {
        faces::who(self.accounts.faces(), account)
    }

    pub(crate) fn face(&self, account: u64) -> view::faces::Wearer {
        self.accounts.faces().of(account)
    }
}
