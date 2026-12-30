//! Promises: what this network agreed to keep, how each stands, who has it where one broke, and the
//! way to another: a sentence, which an agent finds a measure for and proposes.
#[macro_use(as_is, say)]
extern crate view as _;

mod act;
mod agent;
mod open;
mod pick;
#[cfg(test)]
mod tests;
mod ui;
mod words;

use std::collections::BTreeMap;
use std::future::Future;

use agents_trait::AskableAgent;
use futures::future::try_join_all;
use promises_contract::{
    BREAK, BreakOf, Card, PROGRAM, PageRequest, PromiseId, TaskAt, TaskId, ask,
};
use question_view::Asking;
use serde::{Deserialize, Serialize};
use tasks_trait::Stands;
use view::Paged;
use view::accounts::Accounts;
use view::methods::ChainHeads;
use view::prelude::*;

use agent::AskedOf;
use open::Open;
use pick::Picking;

pub(crate) const PAGE: u64 = 50;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Route {
    #[default]
    List,
    New,
    Promise(PromiseId),
    /// Another promise in place of this one, to be proposed.
    Change(PromiseId),
    Talk(PromiseId),
}

impl Route {
    fn path(self) -> String {
        match self {
            Route::List => String::new(),
            Route::New => "new".to_owned(),
            Route::Promise(promise) => promise.to_string(),
            Route::Change(promise) => format!("{promise}/change"),
            Route::Talk(promise) => format!("{promise}/talk"),
        }
    }

    pub(crate) fn depth(self) -> usize {
        match self {
            Route::List => 0,
            Route::New | Route::Promise(_) => 1,
            Route::Change(_) | Route::Talk(_) => 2,
        }
    }

    pub(crate) fn promise(self) -> Option<PromiseId> {
        match self {
            Route::List | Route::New => None,
            Route::Promise(promise) | Route::Change(promise) | Route::Talk(promise) => {
                Some(promise)
            }
        }
    }

    /// Whether what stands open is a sentence to hand to an agent.
    pub(crate) fn asks(self) -> bool {
        matches!(self, Route::New | Route::Change(_))
    }

    /// The page this one was opened from.
    pub(crate) fn under(self) -> Route {
        match self {
            Route::List | Route::New | Route::Promise(_) => Route::List,
            Route::Change(promise) | Route::Talk(promise) => Route::Promise(promise),
        }
    }
}

/// The page a path opens, none where it names none. A time a promise broke stands on the promise's own.
pub(crate) fn route_of(route: &str) -> Option<Route> {
    let steps: Vec<&str> = route.split('/').filter(|step| !step.is_empty()).collect();
    let numbered = |step: &str| ducklink::number(step);
    match steps.as_slice() {
        [] => Some(Route::List),
        ["new"] => Some(Route::New),
        [promise] => numbered(promise).map(Route::Promise),
        [promise, "change"] => numbered(promise).map(Route::Change),
        [promise, "talk"] => numbered(promise).map(Route::Talk),
        [promise, step, _] if *step == BREAK => numbered(promise).map(Route::Promise),
        _ => None,
    }
}

/// A task at the program it was opened at, which goes on keeping it once another fills the role.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct KeptAt {
    pub(crate) kept_by: String,
    pub(crate) number: TaskId,
}

/// The task of a break.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Kept {
    of: BreakOf,
    at: KeptAt,
}

impl Kept {
    fn at(task: TaskAt) -> Option<Kept> {
        let (kept_by, tail) = ducklink::parts(&task.address)?;
        let [number] = &tail[..] else {
            return None;
        };
        let number = number.parse().ok()?;
        Some(Kept {
            of: task.of,
            at: KeptAt { kept_by, number },
        })
    }
}

/// How each task shown stands, as the program that keeps it says.
#[derive(Default)]
struct Standings {
    of: Vec<KeptAt>,
    read: BTreeMap<KeptAt, Stands>,
    reading: Option<Task<()>>,
}

/// One whose program answers nothing of the tasks of others is left out.
async fn standings(host: Host, tasks: Vec<KeptAt>) -> Result<BTreeMap<KeptAt, Stands>, Error> {
    let each = tasks.into_iter().map(|at| {
        let asked = tasks_trait::ask::Stands { task: at.number };
        let answer = host.query_of(&at.kept_by, asked);
        async move {
            match answer.await {
                Err(refusal) if refusal.code == error::code::UNSUPPORTED => Ok(None),
                stands => stands.map(|stands| Some((at, stands?))),
            }
        }
    });
    let each = try_join_all(each).await?;
    Ok(each.into_iter().flatten().collect())
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Promises {
    route: Route,
    whose: view::Whose,
    /// What is to stay true, as typed.
    typed: TextField,
    /// A question to an agent on its way, held until it is known whether it was posted.
    asking: Asking,
    asked: Option<AskedOf>,
    #[serde(skip)]
    visits: view::Visits,
    #[serde(skip)]
    chain: Option<String>,
    #[serde(skip)]
    account: Option<u64>,
    #[serde(skip)]
    accounts: Accounts,
    /// What keeps this network's conversations.
    pub(crate) talks: view::Seat,
    /// What opens a conversation for a question to an agent.
    questions: view::Seat,
    /// The id promises runs under on this network, which its links and conversations are named by.
    #[serde(skip)]
    runs_as: String,
    /// What keeps this network's tasks.
    keeps_tasks: view::Seat,
    #[serde(skip)]
    promises: Option<Paged<Card, Promises>>,
    #[serde(skip)]
    stand: design::Stand,
    #[serde(skip)]
    tasks_at: Reread<Vec<Kept>>,
    #[serde(skip)]
    standings: Standings,
    #[serde(skip)]
    open: Open,
    /// The group whose members agree, where the network named one.
    #[serde(skip)]
    owners: Reread<Option<u64>>,
    #[serde(skip)]
    members: Reread<Vec<u64>>,
    #[serde(skip)]
    owns: Reread<bool>,
    #[serde(skip)]
    picking: Option<Picking>,
    /// The first agents that may be asked, and those a text typed finds.
    #[serde(skip)]
    offered: Reread<Vec<AskableAgent>>,
    #[serde(skip)]
    found: Reread<pick::Found>,
    #[serde(skip)]
    out: Option<Task<()>>,
    #[serde(skip)]
    refused: Option<String>,
}

impl View for Promises {
    const NAME: &'static str = crate::sentences::promises.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const ICON: &'static str = "icons/handshake.svg";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Chain,
        Capability::Program,
        Capability::Op,
        // a task, what was counted, and a promise's conversation
        Capability::Link,
        // the picture of who is on it, or is asked for one
        Capability::Blob,
    ];
    const PLACES: &'static [view::Place] = &[view::Place {
        route: "new",
        icon: "icons/handshake.svg",
        name: crate::sentences::new_promise.english(),
    }];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(320.);

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.accounts = Accounts::follow(cx, |view| &mut view.accounts);
        view::Visits::follow_links(cx, |view| &mut view.visits, route_of, Self::go);
        self.visits = view::Visits::follow(
            cx,
            self.where_it_stands(),
            |view| &mut view.visits,
            |view, place, cx| view.return_to(&place, cx),
        );
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => view.seated(session, cx),
            Err(refused) => cx.log_refused("the session", &refused),
        })
        .detach();
        cx.follow_seat(
            self,
            messaging_trait::NAME,
            |view| &mut view.talks,
            |_, _| {},
        );
        cx.follow::<ChainHeads>((), |_, head, cx| match head {
            Ok(head) => cx.time_is(head.time),
            Err(refused) => cx.log_refused("the chain's heads", &refused),
        })
        .detach();
        cx.follow_seat(
            self,
            questions_trait::NAME,
            |view| &mut view.questions,
            |_, _| {},
        );
        cx.follow_seat(
            self,
            tasks_trait::NAME,
            |view| &mut view.keeps_tasks,
            |_, _| {},
        );
        cx.stand(
            self,
            |view| &mut view.owners,
            ownership_contract::ask::Owners,
            |owners| owners,
            |_, _| {},
        );
        cx.observe_self(|view, window, cx| {
            view.read_where_tasks_are(cx);
            view.read_who_has_each_task(cx);
            view.read_owners(cx);
            view.name_what_was_counted(cx);
            view.look_for_agents(window, cx);
        })
        .detach();
        self.promises = Some(Self::every_promise(cx));
        self.read_open(cx);
    }
}

export_view!(Promises);

impl Promises {
    fn every_promise(cx: &mut Context<Self>) -> Paged<Card, Promises> {
        Paged::new(
            |reading, after| {
                let page = PageRequest::resume(after, PAGE);
                let promises = reading.host().query(ask::Promises { page });
                async move {
                    let promises = promises.await?;
                    let read = promises.items.iter().filter_map(|card| card.read());
                    Ok((read.collect(), promises.next))
                }
            },
            |view: &mut Self| view.promises.as_mut(),
            cx,
        )
    }

    pub(crate) fn listed(&self) -> &[Card] {
        let listed = self.promises.as_ref().map(Paged::rows);
        listed.unwrap_or_default()
    }

    fn breaks_whose_task_is_shown(&self) -> Vec<BreakOf> {
        let listed = self.listed().iter().map(|card| &card.promise);
        let broken = listed.filter(|promise| promise.broken.is_some());
        let promises = broken.chain(self.open.promise());
        let with_a_task = promises.filter(|promise| promise.task.is_some());
        let breaks = with_a_task.map(open::break_whose_task_is_open);
        let mut breaks: Vec<BreakOf> = breaks.chain(self.open.breaks_with_a_task()).collect();
        breaks.sort_unstable();
        breaks.dedup();
        breaks
    }

    fn read_where_tasks_are(&mut self, cx: &mut Context<Self>) {
        let breaks = self.breaks_whose_task_is_shown();
        if breaks.is_empty() {
            return;
        }
        let page = PageRequest::resume(None, breaks.len() as u64);
        cx.stand(
            self,
            |view| &mut view.tasks_at,
            ask::Tasks { breaks, page },
            |tasks| {
                let tasks = tasks.items.iter().filter_map(|task| task.read());
                tasks.filter_map(Kept::at).collect()
            },
            |_, _| {},
        );
    }

    fn read_who_has_each_task(&mut self, cx: &mut Context<Self>) {
        let kept = self.tasks_at.ready().into_iter().flatten();
        let mut tasks: Vec<KeptAt> = kept.map(|kept| kept.at.clone()).collect();
        tasks.sort_unstable();
        tasks.dedup();
        if tasks == self.standings.of {
            return;
        }
        let asked = tasks.clone();
        let reading = cx.keep(
            move |_, reading| standings(reading.host(), asked.clone()),
            |view: &mut Self, read, cx| match read {
                Ok(read) => {
                    view.standings.read = read;
                    cx.notify();
                }
                Err(refused) => cx.log_refused("how the tasks stand", &refused),
            },
        );
        self.standings.of = tasks;
        self.standings.reading = Some(reading);
    }

    pub(crate) fn task_of(&self, of: BreakOf) -> Option<&KeptAt> {
        let mut kept = self.tasks_at.ready()?.iter();
        kept.find(|kept| kept.of == of).map(|kept| &kept.at)
    }

    pub(crate) fn standing_of(&self, of: BreakOf) -> Option<&Stands> {
        self.standings.read.get(self.task_of(of)?)
    }

    pub(crate) fn does_no_program_keep_tasks(&self) -> bool {
        self.keeps_tasks.stands_empty()
    }

    fn read_owners(&mut self, cx: &mut Context<Self>) {
        let Some(Some(group)) = self.owners.ready().copied() else {
            return;
        };
        let members = ownership_contract::ask::Members {
            group,
            page: PageRequest::resume(None, PAGE),
        };
        cx.stand(
            self,
            |view| &mut view.members,
            members,
            |members| members.items,
            |_, _| {},
        );
        if let Some(account) = self.account {
            let owns = ownership_contract::ask::InGroup { group, account };
            cx.stand(self, |view| &mut view.owns, owns, |owns| owns, |_, _| {});
        }
    }

    pub(crate) fn may_agree(&self) -> bool {
        self.account.is_some() && self.owns.ready() == Some(&true)
    }

    fn seated(&mut self, session: Session, cx: &mut Context<Self>) {
        if self.whose.changes(&session) {
            self.typed.reset("");
            (self.asking, self.asked) = (Asking::default(), None);
            (self.picking, self.refused) = (None, None);
            (self.owns, self.offered) = (Reread::default(), Reread::default());
        }
        self.runs_as = session.runs_as(PROGRAM).to_owned();
        self.chain = Some(session.chain_id);
        self.account = session.account;
        self.look_whether_it_was_asked(cx);
        cx.notify();
    }

    pub(crate) fn go(&mut self, route: Route, cx: &mut Context<Self>) {
        if let Some(promise) = route.promise() {
            self.stand = self.stand.goes_to(promise.to_string(), self.stand.at());
        }
        if route.promise() != self.route.promise() {
            self.open = Open::default();
        }
        if route != self.route {
            (self.picking, self.refused) = (None, None);
            self.open.is_ending = false;
            if route.asks() {
                self.asks_anew(route);
            }
            self.route = route;
        }
        self.read_open(cx);
        self.name_place(cx);
        cx.notify();
    }

    fn return_to(&mut self, place: &[u8], cx: &mut Context<Self>) {
        self.visits.returned();
        let route = std::str::from_utf8(place).ok().and_then(route_of);
        self.go(route.unwrap_or_default(), cx);
    }

    fn name_place(&mut self, cx: &mut Context<Self>) {
        self.visits.settle(self.where_it_stands(), cx);
    }

    fn where_it_stands(&self) -> (usize, Vec<u8>) {
        (self.route.depth(), self.route.path().into_bytes())
    }

    pub(crate) fn step_back(&mut self, cx: &mut Context<Self>) {
        match self.visits.pops(self.route.depth()) {
            true => {
                self.visits.replaces();
                self.go(self.route.under(), cx);
            }
            false => self.visits.back(cx),
        }
    }

    pub(crate) fn step_under(&mut self, cx: &mut Context<Self>) {
        self.visits.steps_under();
        self.go(self.route.under(), cx);
    }

    /// Runs one thing the person asked for, one at a time, and says why where it did not go through.
    fn act(
        &mut self,
        work: impl Future<Output = Result<(), String>> + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.out.is_some() {
            return;
        }
        self.refused = None;
        let from = self.route.promise();
        let of = self.open.promise().map(|open| open.terms.words.clone());
        self.out = Some(cx.hear(work, move |view, ended, cx| {
            let Err(said) = ended else {
                view.out = Some(cx.once_read_anew(Self::lets_go));
                return;
            };
            view.lets_go(cx);
            let is_seen_there = view.route.promise() == from;
            view.refused = Some(match of.filter(|_| !is_seen_there) {
                Some(of) => words::refused_of(&of, &said),
                None => said,
            });
        }));
        cx.notify();
    }

    fn lets_go(&mut self, cx: &mut Context<Self>) {
        self.out = None;
        self.open.is_ending = false;
        cx.notify();
    }

    pub(crate) fn is_busy(&self) -> bool {
        self.out.is_some()
    }

    /// A page of this program.
    pub(crate) fn link_to(&self, route: Route) -> Option<String> {
        let path = route.path();
        let tail: Vec<&str> = path.split('/').collect();
        ducklink::mint(self.chain.as_ref()?, &self.runs_as, &tail)
    }

    pub(crate) fn link_to_task(&self, of: BreakOf) -> Option<String> {
        let task = self.task_of(of)?;
        let number = task.number.to_string();
        ducklink::mint(self.chain.as_ref()?, &task.kept_by, &[&number])
    }

    /// The conversation about a promise.
    pub(crate) fn talk_link(&self, promise: PromiseId) -> Option<String> {
        let at = messaging_trait::Address::of(promises_contract::resource(&self.runs_as, promise));
        view::talk::link_to(self.chain.as_ref()?, self.talks.program()?, &at, None)
    }

    pub(crate) fn named(&self, account: u64) -> String {
        let name = self.accounts.faces().name(account);
        words::account(account, name)
    }
}

impl Render for Promises {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        ui::render(self, window, cx)
    }
}

view::sentences!();
