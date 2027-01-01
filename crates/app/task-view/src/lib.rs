//! Tasks: what waits on the reader, what is under way and who is at it now, what waits, what is not
//! started and what was finished in the last day; and the task opened or being made. An opened one
//! says whose turn it is over one flow of all that was told of it, answered in the same place.

#[macro_use(say)]
extern crate view as _;

mod answering;
mod calls;
mod card;
mod day;
mod detail;
mod effort;
mod event;
mod facts;
mod find;
mod finished;
mod flight;
mod flow;
mod handover;
mod hands;
mod laid;
mod links;
mod list;
mod live;
mod making;
mod measures;
mod notifier;
mod offered;
mod opened;
mod out;
mod panes;
mod read;
mod record;
mod rows;
mod sections;
mod seen;
mod sessions;
mod stages;
mod steer;
mod story;
mod task_row;
#[cfg(test)]
mod tests;
mod told;
mod turns;
mod typed;
mod ui;
mod via;
mod waits;
mod went;
mod whom;
mod words;

use std::collections::BTreeMap;
use view::sentence;

use gallery_view::{FIT, ZOOM_IN, ZOOM_OUT};
use serde::{Deserialize, Serialize};
use view::accounts::{Accounts, Found};
use view::design::{Moves, Said as Tells};
use view::faces::Faces;
use view::methods::{
    AnswerItem, ChainHeads, Head as Tip, HostSession, ItemIs, Session, WatchCreateAsks,
    WatchItemAsks, refusal,
};
use view::prelude::*;
use view::{Cards, VisitNumber, Visits, Whose};
use working_view::{AtWork, Kinds};

use crate::hands::Hands;
use crate::list::{Around, Began, List, Picked, PutAway};
use crate::making::Making;
pub use crate::notifier::TaskTitles;
use crate::opened::OpenTask;
use crate::panes::Panes;
use crate::steer::Changing;
use crate::typed::{Field, Typing};
use crate::whom::Picking;
view::export_notifier!(TaskTitles);

pub const PAGE: u64 = 20;
const ATTACHED: Words = Words::as_is("held since the view attached");

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
enum Opening {
    #[default]
    Browsing,
    Linked,
}

/// The list, the task opened and what a person chose of how they stand.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Tasks {
    pub(crate) opened: Option<u32>,
    opening: Opening,
    list: Option<Entity<List>>,
    pub(crate) list_w: f32,
    pub(crate) details: bool,
    pub(crate) details_w: f32,
    /// Whether a link's card frames it, cut off at the card's edge.
    #[serde(default)]
    pub(crate) in_a_card: bool,
    /// Whether the host has said what frames it. Until it has, nothing is drawn: the whole screen
    /// would take all the height a card may have and give it back.
    #[serde(default)]
    pub(crate) framing_heard: bool,
    #[serde(default)]
    in_summary: bool,
    #[serde(skip)]
    pub(crate) rows_rev: u64,
    #[serde(skip)]
    pub(crate) open: OpenTask,
    #[serde(skip)]
    pub(crate) typed: BTreeMap<(u32, Field), Typing>,
    #[serde(skip)]
    pub(crate) making: Option<Making>,
    #[serde(skip)]
    pub(crate) picking: Option<Picking>,
    #[serde(skip)]
    pub(crate) people: Found,
    /// What refused the last change of each task.
    #[serde(skip)]
    pub(crate) refusals: BTreeMap<u32, String>,
    /// The change of each task that is on its way.
    #[serde(skip)]
    pub(crate) changing: BTreeMap<u32, Changing>,
    #[serde(skip)]
    pub(crate) copied: design::Answers,
    #[serde(skip)]
    pub(crate) owners: Moves<u32, Option<u64>>,
    #[serde(skip)]
    pub(crate) told: design::Told,
    #[serde(skip)]
    at_work: Option<Entity<AtWork>>,
    #[serde(skip)]
    hands: Option<Entity<Hands>>,
    #[serde(skip)]
    account: Option<u64>,
    #[serde(skip)]
    signer: Option<String>,
    #[serde(skip)]
    whose: Whose,
    #[serde(skip)]
    pub(crate) chain: Option<String>,
    pub(crate) talks: view::Seat,
    #[serde(skip)]
    calls: call_view::Calls,
    pub(crate) agents: view::Seat,
    #[serde(skip)]
    kinds: Reread<Kinds>,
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
    spoken: sentence::Spoken,
}

/// One task as the list shows it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub id: u32,
    pub title: String,
    pub status: Word,
    pub owner: Option<u64>,
    pub now: String,
    pub updated: u64,
    pub wait: Option<Wait>,
}

/// What a waiting task waits on: a link, the account whose own answer there ends it, since when and
/// marked at which height, whether it asks that account nothing and only holds the task until they
/// speak, and whether it ended with no one able to tell its owner.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wait {
    pub link: String,
    pub awaited: Option<u64>,
    pub since: u64,
    pub asked: u64,
    pub holds: bool,
    pub unwoken: bool,
}

impl Wait {
    pub(crate) fn asks(&self, account: Option<u64>) -> bool {
        self.awaited.is_some() && self.awaited == account && !self.holds
    }

    pub(crate) fn held_until(&self) -> Option<u64> {
        self.awaited.filter(|_| self.holds)
    }
}

/// A status as the view names it.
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
    pub finished: Option<u64>,
    /// Everything it waits on, the first first.
    pub waits: Vec<Wait>,
    /// What has to be over before anybody finishes it.
    pub open_until: Option<String>,
    pub sizing: Option<::task_contract::Sizing>,
    pub stages: Vec<StageRow>,
    /// The stage under way, counted from 0: past the last once all are behind it.
    pub stage: u32,
}

/// One stage of a task's way, as whoever does it named it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StageRow {
    pub name: String,
    pub icon: Option<String>,
    pub color: Option<u32>,
}

/// One stamp of the task's own (its opening, its brief): what it says, who wrote it, when and at
/// which block.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Said {
    pub what: String,
    pub by: u64,
    pub time: u64,
    pub height: u64,
}

impl View for Tasks {
    const NAME: &'static str = crate::sentences::tasks.english();
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const ICON: &'static str = "icons/list-checks.svg";
    const TINT: Tint = Tint::Green;
    const TAKES: &'static [&'static str] = &["ducktape-industries/task/task"];
    const CREATES: &'static [&'static str] = &[crate::sentences::task.english()];
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Program,
        Capability::Chain,
        Capability::Link,
        Capability::Store,
        Capability::Blob,
        Capability::File,
        Capability::Op,
        Capability::Clipboard,
    ];
    const SHORTCUTS: &'static [view::Shortcut] = &[ZOOM_IN, ZOOM_OUT, FIT];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(320.);

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.accounts = Accounts::follow(cx, |view| &mut view.accounts);
        self.people = Found::who_answer();
        cx.follow_seat(
            self,
            messaging_trait::NAME,
            |view| &mut view.talks,
            |_, _| {},
        );
        cx.follow_seat(self, agents_trait::NAME, |view| &mut view.agents, |_, _| {});
        Kinds::follow(self, |view| &mut view.kinds, cx, |_, _| {});
        Visits::follow_links(
            cx,
            |view| &mut view.visits,
            |route| words::landing_of(route).map(Some),
            Self::routed,
        );
        self.visits = Visits::follow(
            cx,
            self.where_it_stands(),
            |view| &mut view.visits,
            |view, place, cx| {
                view.visits.returned();
                view.return_to(words::Visit::at(&place), cx);
            },
        );
        Cards::follow(cx, |view| &mut view.cards);
        cx.follow_framing(|view, framing, cx| match framing {
            Ok(framing) => {
                view.in_a_card = view::Given::of(&framing.given).inline;
                view.in_summary =
                    framing.layout == view::methods::FrameLayout::Fit && !view.in_a_card;
                view.framing_heard = true;
                cx.notify();
            }
            Err(refused) => {
                cx.log_refused("what the embed hands", &refused);
                view.in_summary = false;
                view.framing_heard = true;
                cx.notify();
            }
        })
        .detach();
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
        let at_work = cx.new(|_| AtWork::default());
        let hands = cx.new(|cx| Hands::of(&at_work, cx));
        let list = self.list.get_or_insert_with(|| cx.new(|_| List::default()));
        list.update(cx, |list, cx| list.start(hands.clone(), cx));
        cx.subscribe(&*list, |view: &mut Tasks, _, picked: &Picked, cx| {
            if view.is_summary() {
                if let Some(link) = view.link_of(picked.task) {
                    cx.host().open_link_beside(&link);
                }
            } else {
                view.picked(picked.task, picked.title.clone(), cx);
            }
        })
        .detach();
        cx.subscribe(&*list, |view: &mut Tasks, _, _: &Began, cx| {
            view.begin_task(None, cx);
        })
        .detach();
        cx.subscribe(&*list, |view: &mut Tasks, _, _: &PutAway, cx| {
            view.visits.puts_nowhere_away(cx);
        })
        .detach();
        self.at_work = Some(at_work);
        self.hands = Some(hands);
        self.show(cx);
        cx.observe_self(Self::settle).detach();
    }
}

export_view!(Tasks);

pub(crate) fn task_link(chain: &str, task: u32) -> Option<String> {
    ducklink::mint(chain, ::task_contract::PROGRAM, &[&task.to_string()])
}

impl Tasks {
    /// The opened task on screen: a new one being made stands over it.
    pub(crate) fn shown(&self) -> Option<u32> {
        self.opened.filter(|_| self.drafted().is_none())
    }

    pub(crate) fn list(&self) -> &Entity<List> {
        self.list.as_ref().expect(&ATTACHED)
    }

    /// What each program keeps, by the roles filled here.
    pub(crate) fn kinds(&self) -> &Kinds {
        Kinds::now(&self.kinds)
    }

    pub(crate) fn at_work(&self) -> &Entity<AtWork> {
        self.at_work.as_ref().expect(&ATTACHED)
    }

    pub(crate) fn hands(&self) -> &Entity<Hands> {
        self.hands.as_ref().expect(&ATTACHED)
    }

    fn seated(&mut self, session: Session, cx: &mut Context<Self>) {
        let somebody_else = self.whose.changes(&session);
        let was_told_one = self.chain.replace(session.chain_id).is_some();
        let changed_key = self.signer.as_ref() != Some(&session.signer);
        self.signer = Some(session.signer);
        let changed_store = changed_key || somebody_else;
        if changed_store {
            self.list().update(cx, List::read_folds);
        }
        self.account = session.account;
        if somebody_else {
            self.typed.clear();
            self.refusals.clear();
            self.changing.clear();
            self.making = None;
            self.picking = None;
            self.card_refused = None;
            self.read_anew(cx);
            self.list().update(cx, List::read_for_another);
        }
        if !was_told_one {
            self.read_sessions(cx);
            self.read_asked_in(cx);
        }
        cx.notify();
    }

    fn ticked(&mut self, tip: &Tip, cx: &mut Context<Self>) {
        cx.time_is(tip.time);
        self.list().update(cx, |list, cx| list.ticked(tip.time, cx));
    }

    fn routed(&mut self, landing: Option<(u32, Option<u64>)>, cx: &mut Context<Self>) {
        let Some((task, seq)) = landing else {
            self.open(None, Opening::Browsing, cx);
            return;
        };
        self.go(task, Opening::Linked, seq, cx);
        if let Some(seq) = seq {
            self.land_on(seq, cx);
        }
    }

    fn picked(&mut self, task: u32, title: String, cx: &mut Context<Self>) {
        self.go(task, Opening::Browsing, None, cx);
        self.open.called = Some(title);
    }

    fn go(&mut self, task: u32, opening: Opening, seq: Option<u64>, cx: &mut Context<Self>) {
        let landing = seq.map(|seq| seq.to_string());
        (self.visit).opens(self.opened == Some(task), landing.as_deref());
        self.leave_the_new_one(cx);
        self.open(Some(task), opening, cx);
    }

    fn return_to(&mut self, visit: Option<words::Visit>, cx: &mut Context<Self>) {
        if let Some(visit) = visit {
            self.visit.returned(visit.number);
        }
        self.leave_the_new_one(cx);
        let opening = visit.map(|visit| visit.opening).unwrap_or_default();
        self.open(visit.map(|visit| visit.task), opening, cx);
        self.open.landing = None;
        self.open.named = None;
    }

    pub(crate) fn back(&mut self, cx: &mut Context<Self>) {
        self.visits.replaces();
        self.open(None, Opening::Browsing, cx);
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

    /// From a task a link or a return landed on to the list, as a visit of its own: Back returns here.
    pub(crate) fn step_under(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.visits.steps_under();
        self.back(cx);
        self.gives_the_list_the_keys(window, cx);
    }

    pub(crate) fn gives_the_list_the_keys(&self, window: &mut Window, cx: &App) {
        let has_items = self.list().get().laid.count() > 0;
        let takes_them = has_items && self.draws_the_list(cx);
        if takes_them {
            window.focus(ui::LIST);
        }
    }

    fn tells(&self) -> (String, Option<Tells>) {
        if let Some(making) = self.drafted() {
            return ("tasks-told-new".to_owned(), making.tells());
        }
        let Some(task) = self.shown().and_then(|_| self.open.head()) else {
            return ("tasks-told".to_owned(), None);
        };
        let owner = task.owner.map(|owner| self.faces().name(owner).is_some());
        let place = format!("tasks-told-{}-{}", task.id, owner.unwrap_or(true));
        let refused = self.refused_typing(task.id).or(self.refusals.get(&task.id));
        let word = read::status_word(task.status);
        let said = match refused {
            Some(refused) => Tells::alert(refused.clone()),
            None => Tells::polite(say!(word_owner_owner, word, owner = self.who(task.owner))),
        };
        (place, Some(said))
    }

    pub(crate) fn link_of(&self, task: u32) -> Option<String> {
        task_link(self.chain.as_ref()?, task)
    }

    pub(crate) fn open_apart(&mut self, cx: &mut Context<Self>) {
        if let Some(link) = self.opened.and_then(|task| self.link_of(task)) {
            cx.host().open_link_beside(&link);
        }
    }

    fn settle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settle_spoken(cx);
        self.settle_summary(cx);
        self.point_at_the_title(window);
        self.look_for_whom(cx);
        self.say_where(cx);
        self.see_who_works(cx);
        self.tell_the_list(cx);
        self.count_steps(cx);
        self.lay_the_record();
        self.show_linked(cx);
        self.settle_card(cx);
        self.settle_calls(cx);
    }

    fn settle_spoken(&mut self, cx: &mut Context<Self>) {
        let spoken = sentence::spoken();
        if std::mem::replace(&mut self.spoken, spoken) == spoken {
            return;
        }
        self.ask_rows_again(cx);
        self.at_work().update(cx, |_, cx| cx.notify());
        self.list().update(cx, |_, cx| cx.notify());
    }

    fn say_where(&mut self, cx: &mut Context<Self>) {
        let title = match (self.shown(), self.open.head()) {
            (Some(_), Some(task)) => {
                ::task_contract::listed_title(task.status.into(), task.id, &task.title)
            }
            (Some(id), None) => format!("T-{id}"),
            (None, _) if self.drafted().is_some() => making::NEW.to_owned(),
            (None, _) => say!(tasks).to_owned(),
        };
        cx.set_title(title);
        let showing = self.shown().map(|id| id.to_string()).unwrap_or_default();
        self.visits.settle(self.where_it_stands(), cx);
        cx.set_showing(showing);
    }

    fn where_it_stands(&self) -> view::Stands {
        let Some(task) = self.opened else {
            return view::Stands::root();
        };
        words::Visit {
            task,
            number: self.visit.shown(),
            opening: self.opening,
        }
        .stands()
    }

    fn see_who_works(&mut self, cx: &mut Context<Self>) {
        if let Some(chain) = &self.chain {
            self.at_work().update(cx, |work, cx| work.follow(chain, cx));
        }
    }

    fn is_summary(&self) -> bool {
        self.in_summary && self.shown().is_none()
    }

    fn tell_the_list(&mut self, cx: &mut Context<Self>) {
        let panes = Panes::of(self);
        let stands = self.framing_heard && panes.have_a_list();
        let around = Around {
            in_summary: stands.then(|| self.is_summary()),
            chain: self.chain.clone(),
            account: self.account,
            has_no_reader: self.has_no_reader(),
            panes,
            opened: self.shown(),
            nowhere: self.visits.nowhere().map(str::to_owned),
            kinds: self.kinds().clone(),
        };
        let faces = self.accounts.faces();
        self.list()
            .update(cx, |list, cx| list.stand(around, faces, cx));
    }

    pub(crate) fn who(&self, account: Option<u64>) -> String {
        words::who(self.accounts.faces(), account)
    }

    pub(crate) fn faces(&self) -> &Faces {
        self.accounts.faces()
    }

    /// No account of this network reads here. A view just opened is drawn before the app has told who
    /// does, and that is no answer yet.
    pub(crate) fn has_no_reader(&self) -> bool {
        self.chain.is_some() & self.account.is_none()
    }

    pub(crate) fn account(&self) -> Option<u64> {
        self.account
    }

    pub(crate) fn is_mine(&self, wait: &Wait) -> bool {
        wait.asks(self.account) && !wait.unwoken
    }

    pub(crate) fn face(&self, account: u64) -> view::faces::Wearer {
        self.accounts.faces().of(account)
    }
}

view::sentences!();
