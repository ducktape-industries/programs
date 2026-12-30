//! Policies: who may change what people made here, as the ownership program keeps it. The reader's own policies and
//! what their new items start on stand first (`mine`), and a link opens one policy with all that lies under it
//! (`policy`) or one team (`team`).
#[macro_use(say)]
extern crate view as _;

mod called;
mod edit;
mod kinds;
mod mine;
mod policy;
mod team;
#[cfg(test)]
mod tests;
mod ui;
mod words;

use ownership_contract::{PROGRAM, Party};
use ownership_role::link::Place;
use policy_view::Screens;
use serde::{Deserialize, Serialize};
use view::accounts::Accounts;
use view::design::Pages;
use view::prelude::*;

use edit::OpenSheet;
use mine::Mine;
use policy::OpenPolicy;
use team::OpenTeam;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Page {
    /// The reader's own policies.
    #[default]
    Mine,
    Team(u64),
    Policy(u64),
}

impl Page {
    fn way(self) -> Vec<String> {
        match self {
            Page::Mine => Vec::new(),
            Page::Team(id) => Place::Group(id).way(),
            Page::Policy(id) => Place::Policy(id).way(),
        }
    }

    fn at(route: &str) -> Option<Page> {
        let steps: Vec<&str> = route.split('/').filter(|step| !step.is_empty()).collect();
        if steps.is_empty() {
            return Some(Page::Mine);
        }
        Place::at(&steps).map(|place| match place {
            Place::Group(id) => Page::Team(id),
            Place::Policy(id) => Page::Policy(id),
        })
    }
}

/// What the page on top reads, begun as it comes on top.
#[derive(Default)]
pub(crate) enum Open {
    /// `Policies::mine`, which outlives the pages over it
    #[default]
    Mine,
    Team(Entity<OpenTeam>),
    Policy(Entity<OpenPolicy>),
}

impl Open {
    fn begin(page: Page, cx: &mut App) -> Open {
        match page {
            Page::Mine => Open::Mine,
            Page::Team(id) => Open::Team(OpenTeam::open(id, cx)),
            Page::Policy(id) => Open::Policy(OpenPolicy::open(id, cx)),
        }
    }
}

static NOWHERE: Screens = Screens {
    people: None,
    sharing: None,
};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Policies {
    pages: Pages<Page>,
    whose: view::Whose,
    mine: Reread<Mine>,
    /// The sheet over the reader's own policies.
    sheet: Option<Entity<OpenSheet>>,
    #[serde(skip)]
    open: Open,
    #[serde(skip)]
    session: Session,
    #[serde(skip)]
    accounts: Accounts,
    /// Where people, teams and policies have their pages here.
    #[serde(skip)]
    screens: Reread<Screens>,
    #[serde(skip)]
    results: design::Results,
    #[serde(skip)]
    visits: view::Visits,
}

impl View for Policies {
    const NAME: &'static str = crate::sentences::policies.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const ICON: &'static str = "icons/shield.svg";
    /// Where a person looks for what is theirs, their account's menu.
    const MENUS: &'static [view::MenuRow] = &[view::MenuRow {
        menu: view::Menu::Account,
        route: "",
        icon: "icons/lock.svg",
        name: crate::sentences::policies.english(),
        about: crate::sentences::who_may_write_what_you.english(),
    }];
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Chain,
        Capability::Program,
        Capability::Op,
        Capability::Blob,
        Capability::Link,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = design::rem(320.);

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.accounts = Accounts::follow(cx, |view| &mut view.accounts);
        view::Visits::follow_links(cx, |view| &mut view.visits, Page::at, Self::land);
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
        self.read_screens(cx);
        self.open = Open::begin(*self.pages.top(), cx);
    }
}

export_view!(Policies);

impl Policies {
    fn read_screens(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.screens,
            |_, reading| {
                let host = reading.host();
                async move { Screens::here(&host).await }
            },
            Self::read_screens,
        );
    }

    pub(crate) fn screens(&self) -> &Screens {
        self.screens.ready().unwrap_or(&NOWHERE)
    }

    fn seated(&mut self, session: Session, cx: &mut Context<Self>) {
        if self.whose.changes(&session) {
            self.mine = Reread::default();
            self.sheet = None;
        }
        let is_another = self.session.account != session.account;
        self.session = session;
        if is_another {
            self.read_mine(cx);
        }
        cx.notify();
    }

    pub(crate) fn reader(&self) -> Option<Party> {
        self.session.account.map(Party::Account)
    }

    /// A step to a page over this one.
    pub(crate) fn open(&mut self, page: Page, cx: &mut Context<Self>) {
        if *self.pages.top() != page {
            self.pages.push(page);
            self.moved(cx);
        }
    }

    fn land(&mut self, page: Page, cx: &mut Context<Self>) {
        match page {
            Page::Mine => self.pages = Pages::root(Page::Mine),
            page if *self.pages.top() != page => self.pages.push(page),
            _ => {}
        }
        self.moved(cx);
    }

    fn return_to(&mut self, place: &[u8], cx: &mut Context<Self>) {
        self.visits.returned();
        self.pages = Pages::root(Page::Mine);
        let page = std::str::from_utf8(place).ok().and_then(Page::at);
        if let Some(page) = page.filter(|page| *page != Page::Mine) {
            self.pages.push(page);
        }
        self.moved(cx);
    }

    pub(crate) fn show_mine(&mut self, cx: &mut Context<Self>) {
        self.visits.steps_under();
        self.pages = Pages::root(Page::Mine);
        self.moved(cx);
    }

    /// Back: the open sheet first, then the page this one was opened from.
    pub(crate) fn step_back(&mut self, cx: &mut Context<Self>) {
        if self.shown_sheet().is_some() {
            return self.close_sheet(cx);
        }
        match self.visits.pops(self.pages.depth()) {
            true => {
                self.pages.pop();
                self.visits.replaces();
                self.moved(cx);
            }
            false => self.visits.back(cx),
        }
    }

    fn moved(&mut self, cx: &mut Context<Self>) {
        self.open = Open::begin(*self.pages.top(), cx);
        self.visits.settle(self.where_it_stands(), cx);
        cx.notify();
    }

    fn where_it_stands(&self) -> view::Stands {
        let place = self.pages.top().way().join("/");
        view::Stands::page(self.pages.depth(), place)
    }

    /// A page of this program.
    pub(crate) fn link_to(&self, page: Page) -> Option<String> {
        let way = page.way();
        let way: Vec<&str> = way.iter().map(String::as_str).collect();
        ducklink::mint(&self.session.chain_id, self.session.runs_as(PROGRAM), &way)
    }
}

impl Render for Policies {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        ui::render(self, window, cx)
    }
}

view::sentences!();
