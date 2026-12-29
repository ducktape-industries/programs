//! Triggers: the limits set on this network's figures, how each stands, who has it where one is met,
//! and each time one was met with what it was found to be.
#[macro_use(say)]
extern crate view as _;

mod amount;
mod open;
#[cfg(test)]
mod tests;
mod ui;
mod words;

use std::future::Future;

use serde::{Deserialize, Serialize};
use triggers_contract::{
    Card, Firing, PROGRAM, PageRequest, TriggerId, ask, firing_named, firing_step,
};
use view::Paged;
use view::accounts::Accounts;
use view::methods::ChainHeads;
use view::prelude::*;

use open::Open;

const PAGE: u64 = 50;
const TALK: &str = "talk";

/// One time a trigger was met: which trigger, and which time.
pub(crate) type Time = (TriggerId, u64);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Route {
    #[default]
    List,
    Trigger(TriggerId),
    Firing(Time),
    Talk(Time),
}

impl Route {
    fn path(self) -> String {
        match self {
            Route::List => String::new(),
            Route::Trigger(trigger) => trigger.to_string(),
            Route::Firing((trigger, n)) => firing_step(trigger, n),
            Route::Talk((trigger, n)) => format!("{}/{TALK}", firing_step(trigger, n)),
        }
    }

    pub(crate) fn depth(self) -> usize {
        match self {
            Route::List => 0,
            Route::Trigger(_) => 1,
            Route::Firing(_) => 2,
            Route::Talk(_) => 3,
        }
    }

    pub(crate) fn trigger(self) -> Option<TriggerId> {
        match self {
            Route::List => None,
            Route::Trigger(trigger) | Route::Firing((trigger, _)) | Route::Talk((trigger, _)) => {
                Some(trigger)
            }
        }
    }

    pub(crate) fn time(self) -> Option<Time> {
        match self {
            Route::List | Route::Trigger(_) => None,
            Route::Firing(time) | Route::Talk(time) => Some(time),
        }
    }

    /// The page this one was opened from.
    pub(crate) fn under(self) -> Route {
        match self {
            Route::List | Route::Trigger(_) => Route::List,
            Route::Firing((trigger, _)) => Route::Trigger(trigger),
            Route::Talk(time) => Route::Firing(time),
        }
    }
}

/// The page a path opens, none where it names none.
pub(crate) fn route_of(route: &str) -> Option<Route> {
    let steps: Vec<&str> = route.split('/').filter(|step| !step.is_empty()).collect();
    match steps.as_slice() {
        [] => Some(Route::List),
        [step] => {
            let time = firing_named(step).map(Route::Firing);
            time.or_else(|| ducklink::number(step).map(Route::Trigger))
        }
        [step, TALK] => firing_named(step).map(Route::Talk),
        _ => None,
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Triggers {
    route: Route,
    whose: view::Whose,
    #[serde(skip)]
    visits: view::Visits,
    #[serde(skip)]
    chain: Option<String>,
    #[serde(skip)]
    account: Option<u64>,
    #[serde(skip)]
    accounts: Accounts,
    /// The id triggers runs under on this network, which its links and conversations are named by.
    #[serde(skip)]
    runs_as: String,
    #[serde(skip)]
    triggers: Option<Paged<Card, Triggers>>,
    #[serde(skip)]
    stand: design::Stand,
    #[serde(skip)]
    open: Open,
    /// The group whose members own this network, where it named one.
    #[serde(skip)]
    owners: Reread<Option<u64>>,
    #[serde(skip)]
    owns: Reread<bool>,
    #[serde(skip)]
    out: Option<Task<()>>,
    #[serde(skip)]
    refused: Option<String>,
}

impl View for Triggers {
    const NAME: &'static str = crate::sentences::triggers.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const ICON: &'static str = "icons/siren.svg";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Chain,
        Capability::Program,
        Capability::Op,
        // the conversation about one time a trigger was met
        Capability::Link,
        // the picture of whom a trigger wakes
        Capability::Blob,
    ];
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
        cx.follow::<ChainHeads>((), |_, head, cx| match head {
            Ok(head) => cx.time_is(head.time),
            Err(refused) => cx.log_refused("the chain's heads", &refused),
        })
        .detach();
        cx.stand(
            self,
            |view| &mut view.owners,
            ownership_contract::ask::Owners,
            |owners| owners,
            |_, _| {},
        );
        cx.observe_self(|view, _, cx| view.read_whether_it_owns(cx))
            .detach();
        self.triggers = Some(Self::every_trigger(cx));
        self.read_open(cx);
    }
}

export_view!(Triggers);

impl Triggers {
    fn every_trigger(cx: &mut Context<Self>) -> Paged<Card, Triggers> {
        Paged::new(
            |reading, after| {
                let page = PageRequest::resume(after, PAGE);
                let triggers = reading.host().query(ask::Triggers { page });
                async move {
                    let triggers = triggers.await?;
                    let read = triggers.items.iter().filter_map(|card| card.read());
                    Ok((read.collect(), triggers.next))
                }
            },
            |view: &mut Self| view.triggers.as_mut(),
            cx,
        )
    }

    fn read_whether_it_owns(&mut self, cx: &mut Context<Self>) {
        let group = self.owners.ready().copied().flatten();
        if let Some((group, account)) = group.zip(self.account) {
            let owns = ownership_contract::ask::InGroup { group, account };
            cx.stand(self, |view| &mut view.owns, owns, |owns| owns, |_, _| {});
        }
    }

    /// Whoever set it, whom it wakes, and an owner of the network.
    pub(crate) fn may_end(&self) -> bool {
        let is_an_owner = self.owns.ready() == Some(&true);
        let Some((trigger, account)) = self.open.trigger().zip(self.account) else {
            return false;
        };
        let is_theirs = trigger.set.by == account || trigger.terms.wake.contains(&account);
        let stands = trigger.ended.is_none();
        stands && (is_theirs || is_an_owner)
    }

    fn seated(&mut self, session: Session, cx: &mut Context<Self>) {
        if self.whose.changes(&session) {
            self.refused = None;
            self.owns = Reread::default();
        }
        self.runs_as = session.runs_as(PROGRAM).to_owned();
        self.chain = Some(session.chain_id);
        self.account = session.account;
        cx.notify();
    }

    pub(crate) fn go(&mut self, route: Route, cx: &mut Context<Self>) {
        if let Some(trigger) = route.trigger() {
            self.stand = self.stand.goes_to(trigger.to_string(), self.stand.at());
        }
        if route.trigger() != self.route.trigger() {
            self.open = Open::default();
        }
        if route != self.route {
            self.refused = None;
            self.open.leaves_for(route);
            self.route = route;
        }
        self.read_open(cx);
        self.visits.settle(self.where_it_stands(), cx);
        cx.notify();
    }

    fn return_to(&mut self, place: &[u8], cx: &mut Context<Self>) {
        self.visits.returned();
        let route = std::str::from_utf8(place).ok().and_then(route_of);
        self.go(route.unwrap_or_default(), cx);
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
    pub(crate) fn act(
        &mut self,
        work: impl Future<Output = Result<(), String>> + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.out.is_some() {
            return;
        }
        self.refused = None;
        let from = self.route.trigger();
        let of = self.open.trigger().map(|open| open.terms.words.clone());
        self.out = Some(cx.hear(work, move |view, ended, cx| {
            let Err(said) = ended else {
                view.out = Some(cx.once_read_anew(Self::lets_go));
                return;
            };
            view.lets_go(cx);
            let is_seen_there = view.route.trigger() == from;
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

    /// The conversation about one time a trigger was met.
    pub(crate) fn talk_link(&self, (trigger, n): Time) -> Option<String> {
        let at = conversations_contract::Address {
            resource: triggers_contract::resource(&self.runs_as, trigger, n),
            anchor: Vec::new(),
        };
        let path = conversations_contract::link::path(&at, None);
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        let conversations = conversations_contract::PROGRAM;
        ducklink::mint(self.chain.as_ref()?, conversations, &path)
    }

    pub(crate) fn named(&self, account: u64) -> String {
        let name = self.accounts.faces().name(account);
        words::account(account, name)
    }

    /// Who has one time a trigger was met.
    pub(crate) fn holder(&self, firing: &Firing) -> String {
        self.named(firing.holder)
    }
}

impl Render for Triggers {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        ui::render(self, window, cx)
    }
}

view::sentences!();
