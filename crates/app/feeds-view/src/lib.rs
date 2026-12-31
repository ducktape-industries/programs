//! Feeds: the pages outside this network that are looked at by themselves, how each is read, what came
//! of it, and the way to follow another or to change one. And each thing outside that something here links,
//! on a page of its own that no list of feeds leads to.
#[macro_use(say)]
extern crate view as _;

mod act;
mod card;
mod open;
#[cfg(test)]
mod tests;
mod ui;
mod when;
mod words;

use feeds_contract::{Feed, PROGRAM, PageRequest, Path, ask, web};
use ownership_role::ask::GroupWith;
use ownership_role::{WhichGroup, lists_any};
use serde::{Deserialize, Serialize};
use view::Paged;
use view::accounts::Accounts;
use view::methods::ChainHeads;
use view::prelude::*;

use act::Form;
use open::Open;

const PAGE: u64 = 50;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Route {
    #[default]
    List,
    /// A feed, or a path above several.
    Feed(String),
    /// An entry of a feed, by its number.
    Entry(String, u64),
    /// What stands outside the network and is linked here, by the path of its link.
    Thing(String),
}

impl Route {
    pub(crate) fn path(&self) -> String {
        match self {
            Route::List => String::new(),
            Route::Feed(name) => name.clone(),
            Route::Entry(name, n) => format!("{name}/{n}"),
            Route::Thing(path) => path.clone(),
        }
    }

    pub(crate) fn depth(&self) -> usize {
        match self {
            Route::List => 0,
            Route::Feed(_) | Route::Thing(_) => 1,
            Route::Entry(..) => 2,
        }
    }

    pub(crate) fn name(&self) -> Option<&str> {
        match self {
            Route::List | Route::Thing(_) => None,
            Route::Feed(name) | Route::Entry(name, _) => Some(name),
        }
    }

    pub(crate) fn is_a_thing(&self) -> bool {
        matches!(self, Route::Thing(_))
    }

    /// Whether what is open for one page serves the other.
    fn is_of_what(&self, other: &Route) -> bool {
        match (self, other) {
            (Route::Thing(path), Route::Thing(other)) => path == other,
            _ => self.name() == other.name() && self.is_a_thing() == other.is_a_thing(),
        }
    }

    /// The page this one was opened from.
    pub(crate) fn under(&self) -> Route {
        match self {
            Route::List | Route::Feed(_) | Route::Thing(_) => Route::List,
            Route::Entry(name, _) => Route::Feed(name.clone()),
        }
    }
}

/// The page a path opens.
pub(crate) fn route_of(path: &str) -> Option<Route> {
    let steps: Vec<&str> = path.split('/').filter(|step| !step.is_empty()).collect();
    match Path::read(&steps) {
        Path::Feeds => Some(Route::List),
        Path::Thing(path) => Some(Route::Thing(path)),
        Path::Feed(name) => Some(Route::Feed(name)),
        Path::Entry { feed, .. } if feed.is_empty() => None,
        Path::Entry { feed, n } => Some(Route::Entry(feed, n)),
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Feeds {
    route: Route,
    whose: view::Whose,
    /// What is typed to follow a feed or to change one, over the page it was begun on.
    form: Option<Form>,
    #[serde(skip)]
    visits: view::Visits,
    #[serde(skip)]
    chain: Option<String>,
    #[serde(skip)]
    account: Option<u64>,
    #[serde(skip)]
    accounts: Accounts,
    /// The id feeds runs under on this network, which its links are named by.
    #[serde(skip)]
    runs_as: String,
    #[serde(skip)]
    feeds: Option<Paged<Feed, Feeds>>,
    #[serde(skip)]
    stand: design::Stand,
    #[serde(skip)]
    open: Open,
    /// Whether the reader is one of those who own this network.
    #[serde(skip)]
    owns: Reread<bool>,
    #[serde(skip)]
    out: Option<Task<()>>,
    #[serde(skip)]
    refused: Option<String>,
    /// What keeps this network's conversations.
    talks: view::Seat,
    card: view::CardOpens,
    #[serde(skip)]
    in_a_card: bool,
    #[serde(skip)]
    framing_heard: bool,
}

impl View for Feeds {
    const NAME: &'static str = crate::sentences::feeds.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const ICON: &'static str = "icons/rss.svg";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Chain,
        Capability::Program,
        Capability::Op,
        // an entry opened where it was published
        Capability::Link,
        // the picture a page outside has for itself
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
        cx.follow_seat(
            self,
            messaging_trait::NAME,
            |view| &mut view.talks,
            |_, _| {},
        );
        self.hear_what_frames_it(cx);
        cx.observe_self(|view, _, cx| {
            view.read_whether_it_owns(cx);
            view.settle_card(cx);
        })
        .detach();
        self.feeds = Some(Self::feeds_under(None, |view| view.feeds.as_mut(), cx));
        self.read_open(cx);
    }
}

export_view!(Feeds);

impl Feeds {
    /// The feeds at or below a path, or every one there is.
    fn feeds_under(
        under: Option<String>,
        held: fn(&mut Self) -> Option<&mut Paged<Feed, Feeds>>,
        cx: &mut Context<Self>,
    ) -> Paged<Feed, Feeds> {
        Paged::new(
            move |reading, after| {
                let page = PageRequest::resume(after, PAGE);
                let under = under.clone();
                let feeds = reading.host().query(ask::Feeds { under, page });
                async move {
                    let feeds = feeds.await?;
                    let read = feeds.items.iter().filter_map(|feed| feed.read());
                    Ok((read.collect(), feeds.next))
                }
            },
            held,
            cx,
        )
    }

    fn read_whether_it_owns(&mut self, cx: &mut Context<Self>) {
        if let Some(account) = self.account {
            let owns = GroupWith::listing(WhichGroup::Owners, account);
            cx.stand(self, |view| &mut view.owns, owns, lists_any, |_, _| {});
        }
    }

    /// Whoever followed it, and an owner of the network.
    pub(crate) fn may_change(&self, feed: &Feed) -> bool {
        let is_an_owner = self.owns.ready() == Some(&true);
        self.account == Some(feed.by) || is_an_owner
    }

    fn seated(&mut self, session: Session, cx: &mut Context<Self>) {
        if self.whose.changes(&session) {
            self.refused = None;
            self.form = None;
            self.owns = Reread::default();
        }
        self.runs_as = session.runs_as(PROGRAM).to_owned();
        self.chain = Some(session.chain_id);
        self.account = session.account;
        self.read_open(cx);
        cx.notify();
    }

    pub(crate) fn go(&mut self, route: Route, cx: &mut Context<Self>) {
        if let Some(name) = route.name() {
            self.stand = self.stand.goes_to(name.to_owned(), self.stand.at());
        }
        if !route.is_of_what(&self.route) {
            self.open = Open::default();
        }
        self.form = None;
        if route != self.route {
            self.refused = None;
            self.open.leaves_for(&route);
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

    fn where_it_stands(&self) -> view::Stands {
        view::Stands::page(self.route.depth(), self.route.path())
    }

    pub(crate) fn step_back(&mut self, cx: &mut Context<Self>) {
        if self.form.is_some() {
            return self.close_form(cx);
        }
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

    /// A page of this program.
    pub(crate) fn link_to(&self, route: &Route) -> Option<String> {
        let path = route.path();
        let tail: Vec<&str> = path.split('/').filter(|step| !step.is_empty()).collect();
        ducklink::mint(self.chain.as_ref()?, &self.runs_as, &tail)
    }

    /// Where people talk about a thing.
    pub(crate) fn talk_link(&self, talk: &str) -> Option<String> {
        let at = messaging_trait::Address::of(web(&self.runs_as, talk));
        view::talk::link_to(self.chain.as_ref()?, self.talks.program()?, &at, None)
    }

    /// The link of an address of this network, which names none.
    pub(crate) fn link_here(&self, address: &str) -> Option<String> {
        ducklink::on_chain(self.chain.as_ref()?, address)
    }

    pub(crate) fn named(&self, account: u64) -> String {
        let name = self.accounts.faces().name(account);
        words::account(account, name)
    }
}

impl Render for Feeds {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        ui::render(self, window, cx)
    }
}

view::sentences!();
