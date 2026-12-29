//! Feeds: the services outside this network that are followed from here, what came of each, and the
//! way to follow another: an address pasted, read once by a computer of the network, and each part
//! of what it lists said to be right on real things.

#[macro_use(say)]
extern crate view as _;

mod act;
mod agent;
mod check;
mod open;
mod pick;
#[cfg(test)]
mod tests;
mod ui;
mod words;

use std::future::Future;

use feeds_contract::{Card, FeedId, PROGRAM, PageRequest, ask};
use harness_contract::AskableAgent;
use quickchat_ask::Asking;
use serde::{Deserialize, Serialize};
use view::accounts::{Accounts, Principal};
use view::methods::ChainHeads;
use view::prelude::*;
use view::{Paged, Running};

use agent::AskedOf;
use open::Open;
use pick::Picking;

pub(crate) const PAGE: u64 = 50;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Route {
    #[default]
    List,
    New,
    Feed(FeedId),
    Settings(FeedId),
    Thing(FeedId, u64),
}

impl Route {
    fn path(self) -> String {
        match self {
            Route::List => String::new(),
            Route::New => "new".to_owned(),
            Route::Feed(feed) => feed.to_string(),
            Route::Settings(feed) => format!("{feed}/settings"),
            Route::Thing(feed, n) => format!("{feed}/{n}"),
        }
    }

    pub(crate) fn depth(self) -> usize {
        match self {
            Route::List => 0,
            Route::New | Route::Feed(_) => 1,
            Route::Settings(_) | Route::Thing(..) => 2,
        }
    }

    pub(crate) fn feed(self) -> Option<FeedId> {
        match self {
            Route::List | Route::New => None,
            Route::Feed(feed) | Route::Settings(feed) | Route::Thing(feed, _) => Some(feed),
        }
    }

    /// The page this one was opened from.
    pub(crate) fn under(self) -> Route {
        match self {
            Route::List | Route::New | Route::Feed(_) => Route::List,
            Route::Settings(feed) | Route::Thing(feed, _) => Route::Feed(feed),
        }
    }
}

pub(crate) fn route_of(route: &str) -> Option<Route> {
    let steps: Vec<&str> = route.split('/').filter(|step| !step.is_empty()).collect();
    match steps.as_slice() {
        [] => Some(Route::List),
        ["new"] => Some(Route::New),
        [feed] => feed.parse().ok().map(Route::Feed),
        [feed, "settings"] => feed.parse().ok().map(Route::Settings),
        [feed, n] => {
            let numbers = feed.parse().ok().zip(n.parse().ok());
            numbers.map(|(feed, n)| Route::Thing(feed, n))
        }
        _ => None,
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Feeds {
    route: Route,
    whose: view::Whose,
    /// The address typed for a new feed.
    address: TextField,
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
    #[serde(skip)]
    chat: Running,
    #[serde(skip)]
    quickchat: Running,
    #[serde(skip)]
    quickchat_runs_as: String,
    #[serde(skip)]
    feeds: Option<Paged<Card, Feeds>>,
    #[serde(skip)]
    stand: design::Stand,
    #[serde(skip)]
    open: Open,
    #[serde(skip)]
    picking: Option<Picking>,
    #[serde(skip)]
    rooms: Reread<pick::Found<chat_contract::RoomName>>,
    #[serde(skip)]
    agents: Reread<pick::Found<AskableAgent>>,
    #[serde(skip)]
    out: Option<Task<()>>,
    #[serde(skip)]
    refused: Option<String>,
}

impl View for Feeds {
    const NAME: &'static str = crate::sentences::feeds.english();
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const ICON: &'static str = "icons/rss.svg";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Chain,
        Capability::Program,
        Capability::Op,
        // a thing opened at its service, and the conversation with an agent asked about one
        Capability::Link,
    ];
    const PLACES: &'static [view::Place] = &[view::Place {
        route: "new",
        icon: "icons/rss.svg",
        name: crate::sentences::new_feed.english(),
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
        cx.follow::<ChainHeads>((), |_, head, cx| match head {
            Ok(head) => cx.time_is(head.time),
            Err(refused) => cx.log_refused("the chain's heads", &refused),
        })
        .detach();
        cx.follow_running(
            self,
            chat_contract::PROGRAM,
            |view| &mut view.chat,
            Self::read_tells,
        );
        cx.follow_running(
            self,
            quickchat_contract::PROGRAM,
            |view| &mut view.quickchat,
            |_, _| {},
        );
        cx.observe_self(|view, window, cx| view.look_for(window, cx))
            .detach();
        self.feeds = Some(Self::every_feed(cx));
        self.read_open(cx);
    }
}

export_view!(Feeds);

impl Feeds {
    fn every_feed(cx: &mut Context<Self>) -> Paged<Card, Feeds> {
        Paged::new(
            |reading, after| {
                let page = PageRequest::resume(after, PAGE);
                let feeds = reading.host().query(ask::Feeds { page });
                async move {
                    let feeds = feeds.await?;
                    let read = feeds.items.iter().filter_map(|card| card.read());
                    Ok((read.collect(), feeds.next))
                }
            },
            |view: &mut Self| view.feeds.as_mut(),
            cx,
        )
    }

    fn seated(&mut self, session: Session, cx: &mut Context<Self>) {
        if self.whose.changes(&session) {
            self.address.reset("");
            self.open.forgets_what_was_typed();
            (self.asking, self.asked) = (Asking::default(), None);
            (self.picking, self.refused) = (None, None);
        }
        self.quickchat_runs_as = session.runs_as(quickchat_contract::PROGRAM).to_owned();
        self.chain = Some(session.chain_id);
        self.account = session.account;
        self.look_whether_it_was_asked(cx);
        self.drafts(cx);
        cx.notify();
    }

    pub(crate) fn go(&mut self, route: Route, cx: &mut Context<Self>) {
        if let Some(feed) = route.feed() {
            self.stand = self.stand.goes_to(feed.to_string(), self.stand.at());
        }
        if route.feed() != self.route.feed() {
            self.open = Open::default();
        }
        if route != self.route {
            (self.picking, self.refused) = (None, None);
            self.route = route;
            self.open.turned_to(route);
        }
        self.read_open(cx);
        self.drafts(cx);
        self.name_place(cx);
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
    fn act<T: 'static>(
        &mut self,
        work: impl Future<Output = Result<T, String>> + 'static,
        done: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.out.is_some() {
            return;
        }
        self.refused = None;
        let (from, of) = (self.route, self.called());
        self.out = Some(cx.hear(work, move |view, ended, cx| {
            match ended {
                Ok(came) => {
                    done(view, came, cx);
                    view.out = Some(cx.once_read_anew(|view, cx| {
                        view.out = None;
                        cx.notify();
                    }));
                }
                Err(said) => {
                    view.out = None;
                    let is_seen_there = view.route.feed() == from.feed();
                    view.refused = Some(match is_seen_there {
                        true => said,
                        false => words::refused_of(&of, &said),
                    });
                }
            }
            cx.notify();
        }));
        cx.notify();
    }

    /// What the page open is about, by name.
    fn called(&self) -> String {
        let feed = self.open.feed().map(|feed| feed.name.clone());
        feed.unwrap_or_else(|| say!(new_feed).to_owned())
    }

    pub(crate) fn is_busy(&self) -> bool {
        self.out.is_some()
    }

    pub(crate) fn read_it(&mut self, cx: &mut Context<Self>) {
        let address = self.address.text().trim().to_owned();
        if address.is_empty() {
            return;
        }
        let work = act::try_an_address(cx.host(), address);
        self.act(
            work,
            |view, feed, cx| {
                view.address.reset("");
                if view.route == Route::New {
                    view.visits.replaces();
                    view.go(Route::Feed(feed), cx);
                }
            },
            cx,
        );
    }

    /// A page of this program: a feed, or a thing of one.
    pub(crate) fn link_to(&self, route: Route) -> Option<String> {
        let path = route.path();
        let tail: Vec<&str> = path.split('/').collect();
        ducklink::mint(self.chain.as_ref()?, PROGRAM, &tail)
    }

    pub(crate) fn named(&self, account: u64) -> String {
        let names = self.accounts.names();
        let name = names.name(&Principal::Account(account));
        words::account(account, name)
    }
}

impl Render for Feeds {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        ui::render(self, window, cx)
    }
}

view::sentences!();
