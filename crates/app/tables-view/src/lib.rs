//! Tables: every table of the network, and the one that is open, a list to type in, filter, sort and
//! group, beside its rows' fields, comments and history. The way in and out for a file is here too.
#[macro_use(say)]
extern crate view as _;

mod across;
mod against;
mod arranged;
mod asks;
mod at;
mod board;
mod calls;
mod card;
mod carry;
mod file;
mod form;
mod fresh;
mod held;
mod leaves;
mod month;
mod offered;
mod offers;
mod pasted;
mod present;
mod sends;
mod tabs;
#[cfg(test)]
mod tests;
mod ui;
mod words;

use messaging_trait::NAME as MESSAGING;
use serde::{Deserialize, Serialize};
use tables_contract::day::Day;
use tables_contract::{Address, Listed, Op, PROGRAM, PageRequest, ask};
use view::Paged;
use view::accounts::{Accounts, Found};
use view::methods::{AnswerItem, ChainHeads, ItemIs, WatchItemAsks};
use view::prelude::*;

use file::{Coming, Going};
use held::Open;
use json_render::Surfaces;
use offers::Over;
use sends::Sends;

const PAGE: u64 = 50;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Route {
    #[default]
    List,
    Table(u64),
    /// A saved view of a table.
    View(u64, u64),
    /// A row of a table.
    Row(u64, u64),
}

impl Route {
    pub(crate) fn address(self) -> Option<Address> {
        match self {
            Route::List => None,
            Route::Table(table) => Some(Address::Table(table)),
            Route::View(table, view) => Some(Address::View { table, view }),
            Route::Row(table, row) => Some(Address::Row { table, row }),
        }
    }

    fn place(self) -> String {
        self.address()
            .map(Address::path)
            .unwrap_or_default()
            .join("/")
    }

    pub(crate) fn depth(self) -> usize {
        match self {
            Route::List => 0,
            Route::Table(_) | Route::View(..) => 1,
            Route::Row(..) => 2,
        }
    }

    pub(crate) fn table(self) -> Option<u64> {
        self.address().map(Address::table)
    }

    pub(crate) fn row(self) -> Option<u64> {
        match self {
            Route::Row(_, row) => Some(row),
            _ => None,
        }
    }
}

/// The page a path opens.
pub(crate) fn route_of(path: &str) -> Option<Route> {
    let steps = path.split('/').filter(|step| !step.is_empty());
    let steps: Vec<String> = steps.map(str::to_owned).collect();
    if steps.is_empty() {
        return Some(Route::List);
    }
    Some(match Address::read(&steps)? {
        Address::Table(table) | Address::Dates { table, .. } => Route::Table(table),
        Address::View { table, view } => Route::View(table, view),
        Address::Row { table, row } | Address::Cell { table, row, .. } => Route::Row(table, row),
    })
}

/// What came of something a person did, said at the foot of the page until the next thing they do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Said {
    pub(crate) words: String,
    pub(crate) is_refusal: bool,
    /// The table and the changes of it that one press takes back.
    pub(crate) back: Option<(u64, Vec<u64>)>,
    /// What it takes back undid something, which is then done again.
    pub(crate) redoes: bool,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Tables {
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
    /// The id tables runs under on this network, which its links are named by.
    #[serde(skip)]
    runs_as: String,
    /// Whether Tab can be taken from the way through the page.
    #[serde(skip)]
    gives_up_tab: bool,
    /// The day it is where the reader is.
    #[serde(skip)]
    today: i32,
    #[serde(skip)]
    tables: Option<Paged<Listed, Tables>>,
    #[serde(skip)]
    removed: Option<Paged<Listed, Tables>>,
    #[serde(skip)]
    shows_removed: bool,
    open: Open,
    #[serde(skip)]
    sends: Sends,
    #[serde(skip)]
    over: Option<Over>,
    /// A file that was read and is looked over before its rows are added.
    #[serde(skip)]
    coming: Option<Coming>,
    /// Rows of a file on their way into a table.
    #[serde(skip)]
    going: Option<Going>,
    #[serde(skip)]
    said: Option<Said>,
    #[serde(skip)]
    is_on_screen: bool,
    #[serde(skip)]
    talks: view::Seat,
    #[serde(skip)]
    calls: call_view::Calls,
    #[serde(skip)]
    people: Found,
    #[serde(skip)]
    card: card::InItsCard,
    /// What draws the screens somebody made, with what each asks.
    #[serde(skip)]
    screens: Surfaces,
}

impl View for Tables {
    const NAME: &'static str = crate::sentences::tables.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const ICON: &'static str = "icons/table.svg";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Chain,
        Capability::Program,
        Capability::Op,
        // a cell that holds a link, and the page a value is from
        Capability::Link,
        // the pictures of the people in a table
        Capability::Blob,
        // a spreadsheet brought in and taken out
        Capability::File,
        // cells copied from a sheet
        Capability::Clipboard,
        // the cell each person is writing in
        Capability::Live,
        // what a press on a screen somebody made has sent already
        Capability::Store,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(320.);

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let hosted = cx.host().hosted();
        cx.hear(hosted, |view, hosted, _| {
            view.gives_up_tab = hosted.is_some_and(|hosted| hosted.gives_up_tab());
        })
        .detach();
        self.hears_what_frames_it(cx);
        self.screens = Surfaces::new(cx);
        self.accounts = Accounts::follow_then(
            cx,
            |view| &mut view.accounts,
            |view, cx| view.screens.wear(view.accounts.faces(), cx),
        );
        cx.follow::<WatchItemAsks>((), |_, asked, cx| match asked {
            Ok(ask) => {
                let table = route_of(&ask.route).and_then(Route::table);
                let item = table.map(|table| table.to_string()).unwrap_or_default();
                cx.host()
                    .notify::<AnswerItem>(ItemIs { ask: ask.ask, item });
            }
            Err(refused) => cx.log_refused("the host's item asks", &refused),
        })
        .detach();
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
        cx.follow::<ChainHeads>((), |view, head, cx| match head {
            Ok(head) => view.it_is(head.time, cx),
            Err(refused) => cx.log_refused("the chain's heads", &refused),
        })
        .detach();
        cx.follow::<HostVisible>((), |view, visible, cx| match visible {
            Ok(visible) => view.seen_on_screen(visible, cx),
            Err(refused) => cx.log_refused("whether the page is on screen", &refused),
        })
        .detach();
        cx.follow_seat(self, MESSAGING, |view| &mut view.talks, |_, _| {});
        cx.observe_self(|view, window, cx| {
            view.begins_in_the_first_cell(window, cx);
            view.look_for_whom(window, cx);
            view.settle_card(cx);
            if view.card.is_a_page() {
                let title = view.open.table().map(tables_contract::Table::title);
                cx.set_showing(view.route.place());
                cx.set_title(title.unwrap_or_default());
            }
            view.settles_calls(cx);
            view.settles_lights();
            view.settles_who_writes(cx);
            view.holds_the_file_against_the_rows(cx);
        })
        .detach();
        self.opens_route(cx);
    }
}

export_view!(Tables);

/// The tables there are, or those that were removed, the one made last first.
fn listed(
    removed: bool,
    at: fn(&mut Tables) -> Option<&mut Paged<Listed, Tables>>,
    cx: &mut Context<Tables>,
) -> Paged<Listed, Tables> {
    Paged::new(
        move |reading, after| {
            let page = PageRequest::resume(after, PAGE);
            let removed = Some(removed);
            let tables = reading.host().query(ask::Tables { removed, page });
            async move {
                let tables = tables.await?;
                let read = tables.items.iter().filter_map(|table| table.read());
                Ok((read.collect(), tables.next))
            }
        },
        at,
        cx,
    )
}

impl Tables {
    pub(crate) fn read_tables(&mut self, cx: &mut Context<Self>) {
        self.tables = Some(listed(false, |view| view.tables.as_mut(), cx));
        self.removed = Some(listed(true, |view| view.removed.as_mut(), cx));
    }

    /// What a page of its own shows beyond what the card of a link does: every table, and every row of
    /// the one that is open.
    pub(crate) fn reads_as_a_page(&mut self, cx: &mut Context<Self>) {
        if self.tables.is_none() {
            self.read_tables(cx);
        }
        self.read_rows(cx);
    }

    fn it_is(&mut self, time: u64, cx: &mut Context<Self>) {
        cx.time_is(time);
        let today = Day::of_ms(design::local(time) as i64).day;
        if today != self.today {
            self.today = today;
            self.rearrange(cx);
        }
    }

    fn seated(&mut self, session: Session, cx: &mut Context<Self>) {
        if self.whose.changes(&session) {
            self.said = None;
            self.over = None;
            self.coming = None;
            self.going = None;
            self.sends = Sends::default();
            self.open.forgets_what_was_typed();
            self.open.present = present::Present::default();
            self.rearrange(cx);
        }
        self.runs_as = session.runs_as(PROGRAM).to_owned();
        self.chain = Some(session.chain_id);
        self.account = session.account;
        cx.notify();
    }

    /// A day of the month a calendar shows.
    pub(crate) fn day_shown(&self) -> i32 {
        self.open.turned_to.unwrap_or(self.today)
    }

    /// The link of a row, which its card stands for.
    pub(crate) fn row_link(&self, row: u64) -> Option<String> {
        let table = self.route.table()?;
        let path = Address::Row { table, row }.path();
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        ducklink::mint(self.chain.as_ref()?, &self.runs_as, &path)
    }

    /// The day it is here, as an op and a question say it.
    pub(crate) fn date_here(&self) -> Option<String> {
        (self.today != 0).then(|| Day::from(self.today).to_string())
    }

    /// Whether whoever reads this has an account that can write here.
    pub(crate) fn may_write(&self) -> bool {
        self.account.is_some()
    }

    pub(crate) fn go(&mut self, route: Route, cx: &mut Context<Self>) {
        if route.table() != self.route.table() {
            self.open = Open::default();
        }
        if route != self.route {
            self.said = None;
        }
        self.over = None;
        self.coming = None;
        self.route = route;
        self.opens_route(cx);
        self.visits.settle(self.where_it_stands(), cx);
        cx.notify();
    }

    fn opens_route(&mut self, cx: &mut Context<Self>) {
        match self.route {
            Route::List => {}
            Route::Table(_) => self.shows_view(None, cx),
            Route::View(_, view) => self.shows_view(Some(view), cx),
            Route::Row(_, row) => self.shows_row(row, cx),
        }
        self.read_table(cx);
    }

    fn return_to(&mut self, place: &[u8], cx: &mut Context<Self>) {
        self.visits.returned();
        let route = std::str::from_utf8(place).ok().and_then(route_of);
        self.go(route.unwrap_or_default(), cx);
    }

    fn where_it_stands(&self) -> view::Stands {
        let page = |route: Route| view::Stands::page(route.depth(), route.place());
        match self.route {
            Route::View(table, _) => page(Route::Table(table)).on(self.route.place()),
            route => page(route),
        }
    }

    /// The page a row was opened over: its table, in the view that was open.
    pub(crate) fn table_route(&self) -> Route {
        match (self.route.table(), self.open.asks.view) {
            (Some(table), Some(view)) => Route::View(table, view),
            (Some(table), None) => Route::Table(table),
            (None, _) => Route::List,
        }
    }

    fn under(&self) -> Route {
        match self.route {
            Route::Row(..) => self.table_route(),
            _ => Route::List,
        }
    }

    pub(crate) fn step_back(&mut self, cx: &mut Context<Self>) {
        if self.over.take().is_some() {
            return cx.notify();
        }
        if self.coming.take().is_some() {
            return cx.notify();
        }
        let shows_a_side = self.open.side.is_some() & self.route.row().is_none();
        if shows_a_side {
            self.open.side = None;
            return cx.notify();
        }
        match self.visits.pops(self.route.depth()) {
            true => {
                self.visits.replaces();
                self.go(self.under(), cx);
            }
            false => self.visits.back(cx),
        }
    }

    pub(crate) fn step_under(&mut self, cx: &mut Context<Self>) {
        self.visits.steps_under();
        self.go(self.under(), cx);
    }

    /// The conversation about a table or one of its rows.
    pub(crate) fn talk_link(&self, table: u64, row: Option<u64>) -> Option<String> {
        let place = self.talked_about_at(table, row);
        view::talk::link_to(self.chain.as_ref()?, self.talks.program()?, &place, None)
    }

    /// Where people talk about a table or one of its rows.
    fn talked_about_at(&self, table: u64, row: Option<u64>) -> messaging_trait::Address {
        use messaging_trait::{Address as Place, Part, Resource};
        let resource = Resource {
            program: self.runs_as.clone(),
            kind: tables_contract::address::TABLE.to_owned(),
            id: table.to_string(),
        };
        let mut place = Place::of(resource);
        place.anchor.extend(row.map(|row| Part {
            kind: tables_contract::address::ROW.to_owned(),
            id: row.to_string(),
        }));
        place
    }

    pub(crate) fn named(&self, account: u64) -> String {
        let name = self.accounts.faces().name(account);
        words::account(account, name)
    }

    pub(crate) fn says(&mut self, words: impl Into<String>, back: Option<(u64, u64)>) {
        self.said = Some(Said {
            words: words.into(),
            is_refusal: false,
            back: back.map(|(table, change)| (table, vec![change])),
            redoes: false,
        });
    }

    pub(crate) fn refuses(&mut self, why: impl Into<String>) {
        self.said = Some(Said {
            words: why.into(),
            is_refusal: true,
            back: None,
            redoes: false,
        });
    }

    /// Takes changes back, which `redoes` what they undid where they undid something.
    pub(crate) fn take_back(
        &mut self,
        table: u64,
        changes: Vec<u64>,
        redoes: bool,
        cx: &mut Context<Self>,
    ) {
        self.said = None;
        let op = Op::TakeBack {
            table,
            changes,
            from: None,
        };
        let then = match redoes {
            true => sends::Then::Redid,
            false => sends::Then::Undid,
        };
        self.act(op, then, cx);
    }
}

impl Render for Tables {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        ui::render(self, window, cx)
    }
}

view::sentences!();
