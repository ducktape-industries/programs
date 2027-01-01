//! Calendar: the days of everybody on the network with what they meet for, what agents do and what
//! is due, beside the dates that other programs keep, and the event that is open with all that
//! belongs to it.
#[macro_use(as_is, say)]
extern crate view as _;

mod card;
mod days;
mod drawn;
mod endless;
mod finding;
mod form;
mod held;
mod laid;
mod lifts;
mod moves;
mod offers;
mod pasting;
mod places;
mod plans;
mod private;
mod proposals;
mod sends;
mod sweep;
#[cfg(test)]
mod tests;
mod ui;
mod whom;
mod words;
mod zones;

use abi::AccountNumber;
use calendar_contract::{Address, EventId, Goes, List, PROGRAM, Time};
use messaging_trait::NAME as MESSAGING;
use serde::{Deserialize, Serialize};
use view::Paged;
use view::accounts::{Accounts, Found};
use view::design::wanted::Wanted;
use view::labels::{Glances, Labels};
use view::methods::ChainHeads;
use view::prelude::*;

use days::{Day, Minute};
use endless::Rows;
use form::{Busy, Form};
use held::{Held, Kept, Of, Open, Span};
use moves::{Along, Answers, Drag, Ground};
use offers::Over;
use pasting::Pasting;
use private::Private;
use sends::{Said, Sends};
use whom::{Everybody, Only};
use zones::Clocks;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Route {
    /// The days that hold today.
    #[default]
    Now,
    Day(Day),
    /// An event, and which of its times: its rule and number. Without one, the time that is on or
    /// comes next.
    Event(EventId, Option<(u32, u32)>),
    /// One time of an event with where somebody proposes to move it, until it is opened (`proposals.rs`).
    #[serde(skip)]
    To(EventId, Time, Goes),
    /// The form that makes an event, with this in it by its address.
    New(Option<String>),
}

impl Route {
    pub(crate) fn at(event: EventId, time: Time) -> Route {
        Route::Event(event, Some((time.rule, time.n)))
    }

    pub(crate) fn tail(&self) -> Vec<String> {
        let address = match self {
            Route::Now => return Vec::new(),
            Route::Day(day) => Address::Day(days::written(*day)),
            Route::Event(event, None) => Address::Event(*event),
            Route::Event(event, Some((rule, n))) => Address::Time {
                event: *event,
                time: Time { rule: *rule, n: *n },
            },
            Route::To(event, time, goes) => Address::To {
                event: *event,
                time: *time,
                goes: goes.clone(),
            },
            Route::New(thing) => Address::New(thing.clone()),
        };
        address.path()
    }

    pub(crate) fn depth(&self) -> usize {
        match self {
            Route::Now | Route::Day(_) => 0,
            Route::Event(..) | Route::To(..) | Route::New(_) => 1,
        }
    }

    pub(crate) fn event(&self) -> Option<EventId> {
        match self {
            Route::Event(event, _) | Route::To(event, ..) => Some(*event),
            _ => None,
        }
    }
}

/// The page a path opens, each of its steps as the app read it out of a link.
pub(crate) fn route_of(path: &str) -> Option<Route> {
    if path.is_empty() {
        return Some(Route::Now);
    }
    let steps: Vec<String> = path.split('/').map(str::to_owned).collect();
    Some(match Address::read(&steps)? {
        Address::Event(event) => Route::Event(event, None),
        Address::Time { event, time } => Route::at(event, time),
        Address::To { event, time, goes } => Route::To(event, time, goes),
        Address::Day(day) => Route::Day(days::At::read(&day)?.day),
        Address::New(thing) => Route::New(thing),
    })
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Calendar {
    route: Route,
    /// The day that is looked at: its week, its month.
    at: Option<Day>,
    whose: view::Whose,
    #[serde(skip)]
    visits: view::Visits,
    #[serde(skip)]
    chain: Option<String>,
    #[serde(skip)]
    account: Option<AccountNumber>,
    #[serde(skip)]
    accounts: Accounts,
    /// The id calendar runs under on this network, which its links are named by.
    #[serde(skip)]
    runs_as: String,
    /// When it is (Unix ms), and what the clock the reader goes by says then.
    #[serde(skip)]
    now: u64,
    #[serde(skip)]
    today: Day,
    #[serde(skip)]
    minute: Minute,
    #[serde(skip)]
    clocks: Clocks,
    #[serde(skip)]
    kept: Option<Kept>,
    #[serde(skip)]
    everybody: Everybody,
    #[serde(skip)]
    only: Only,
    #[serde(skip)]
    lists: Option<Paged<List, Calendar>>,
    #[serde(skip)]
    held: Held,
    #[serde(skip)]
    rows: Rows,
    #[serde(skip)]
    open: Open,
    /// Where the link that opened the event proposes to move it.
    #[serde(skip)]
    proposed: Option<Goes>,
    #[serde(skip)]
    labels: Labels,
    #[serde(skip)]
    glances: Glances,
    #[serde(skip)]
    sends: Sends,
    #[serde(skip)]
    over: Option<Over>,
    #[serde(skip)]
    pasting: Pasting,
    #[serde(skip)]
    private: Private,
    /// Which program keeps the keys of private events, where this network has any.
    #[serde(skip)]
    keys: view::Seat,
    #[serde(skip)]
    form: Option<Form>,
    #[serde(skip)]
    busy: Busy,
    #[serde(skip)]
    drag: Option<Drag>,
    /// Where the days of a list lie, while a finger has something over them.
    #[serde(skip)]
    lies: lifts::Lies,
    #[serde(skip)]
    sweep: sweep::Sweep,
    #[serde(skip)]
    along: Along,
    /// How the days stand under a hand that moves something over them.
    #[serde(skip)]
    hour_grid: Ground,
    #[serde(skip)]
    month_grid: Ground,
    #[serde(skip)]
    plan_grid: Ground,
    #[serde(skip)]
    answers: Answers,
    #[serde(skip)]
    said: Option<Said>,
    #[serde(skip)]
    talks: view::Seat,
    #[serde(skip)]
    people: Found,
    /// One page at a time, as it was drawn last: a finger, or a pane too narrow for hours.
    #[serde(skip)]
    alone: bool,
    /// Noted by the draw that changed it, since a list shows other days than a week does and a draw
    /// asks for nothing.
    #[serde(skip)]
    relaid: Wanted<bool>,
    #[serde(skip)]
    card: card::InItsCard,
    /// The form a link asked for, with the thing it is about, until it opens.
    #[serde(skip)]
    asked: Option<Option<String>>,
}

impl View for Calendar {
    const NAME: &'static str = crate::sentences::calendar.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const ICON: &'static str = "icons/calendar.svg";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Chain,
        Capability::Program,
        Capability::Op,
        // what an event is about, and the room its call is in
        Capability::Link,
        // the pictures of the people in an event
        Capability::Blob,
        // the link of an event, copied
        Capability::Clipboard,
        // which clock a reader goes by, and whose days they look at
        Capability::Store,
        // the words of private events, which the code of the program that keeps their keys opens
        Capability::Device,
        // how long a line over the page stands
        Capability::Clock,
    ];
    const SHORTCUTS: &'static [view::Shortcut] = &[view::Shortcut::FIND];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(320.);

    fn attach(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.hears_what_frames_it(cx);
        self.clocks.country = places::country_of(&window.locale());
        self.hears_the_rows(cx);
        self.accounts = Accounts::follow(cx, |view| &mut view.accounts);
        self.people = Found::who_answer();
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
        cx.follow_seat(self, MESSAGING, |view| &mut view.talks, |_, _| {});
        cx.follow_seat(
            self,
            encryption_role::ROLE,
            |view| &mut view.keys,
            |_, _| {},
        );
        let relaid = self.relaid.clone();
        cx.heed(&relaid, |view, _, cx| {
            view.drag = None;
            view.read_days(cx);
        })
        .detach();
        cx.observe_self(|view, _, cx| {
            view.look_for_whom(cx);
            view.settle_card(cx);
        })
        .detach();
        self.opens_route(cx);
    }
}

export_view!(Calendar);

impl Calendar {
    /// The clock went on: what is drawn by it is drawn again once it says another minute.
    fn it_is(&mut self, now: u64, cx: &mut Context<Self>) {
        cx.time_is(now);
        self.now = now;
        let was = (self.today, self.minute);
        let ahead = (design::local(now) as i64 - now as i64) / 60_000;
        let is_another_clock = self.hears_the_clock(ahead as i32);
        self.reads_the_clock();
        if is_another_clock {
            return self.goes_by_another_clock(cx);
        }
        if self.today != was.0 {
            self.finds_its_place();
            self.read_days(cx);
        }
        if (self.today, self.minute) != was {
            cx.notify();
        }
    }

    fn seated(&mut self, session: Session, cx: &mut Context<Self>) {
        if self.whose.changes(&session) {
            self.said = None;
            self.over = None;
            self.form = None;
            self.drag = None;
            self.sends = Sends::default();
            self.held = Held::default();
            self.open = Open::default();
            self.answers = Answers::default();
            self.busy = Busy::default();
            self.pasting = Pasting::default();
            self.only = Only::default();
            self.kept = None;
            self.private = Private::default();
        }
        self.runs_as = session.runs_as(PROGRAM).to_owned();
        self.chain = Some(session.chain_id);
        self.account = session.account;
        if self.kept.is_none() {
            self.reads_what_is_kept(cx);
            self.reads_drafts(cx);
        }
        self.read_days(cx);
        self.read_open(cx);
        cx.notify();
    }

    /// What a page of its own shows beyond what the card of a link does.
    pub(crate) fn reads_as_a_page(&mut self, cx: &mut Context<Self>) {
        self.read_everybody(cx);
        if self.lists.is_none() {
            self.read_lists(cx);
        }
        self.read_days(cx);
        self.opens_the_proposal(cx);
    }

    /// Whether an event can be made that only its people read.
    pub(crate) fn has_private_events(&self) -> bool {
        self.keys.program().is_some()
    }

    /// Whether whoever reads this has an account that can make an event here.
    pub(crate) fn may_write(&self) -> bool {
        self.account.is_some()
    }

    /// The day that is looked at.
    pub(crate) fn day(&self) -> Day {
        self.at.unwrap_or(self.today)
    }

    pub(crate) fn go(&mut self, route: Route, cx: &mut Context<Self>) {
        self.go_from(route, None, cx);
    }

    pub(crate) fn go_from(
        &mut self,
        route: Route,
        pressed: Option<(Day, Option<Of>)>,
        cx: &mut Context<Self>,
    ) {
        let route = self.takes_what_is_proposed(route);
        if route != self.route {
            self.open = Open::default();
            self.said = None;
        }
        if let Some((day, of)) = pressed {
            self.open.is_found = true;
            self.held.sight.pressed(day, of);
        }
        self.closes_over(cx);
        self.drag = None;
        self.route = route;
        self.opens_route(cx);
        self.opens_the_proposal(cx);
        self.visits.settle(self.where_it_stands(), cx);
        cx.notify();
    }

    /// The days are one page, whichever of them are looked at.
    fn opens_route(&mut self, cx: &mut Context<Self>) {
        match self.route.clone() {
            Route::Now => {}
            Route::Day(day) => {
                self.route = Route::Now;
                self.looks_at(day, cx);
            }
            Route::Event(..) | Route::To(..) => self.read_open(cx),
            Route::New(thing) => {
                self.asked = Some(thing);
                self.begins_asked(cx);
            }
        }
    }

    fn return_to(&mut self, place: &[u8], cx: &mut Context<Self>) {
        self.visits.returned();
        let route = std::str::from_utf8(place).ok().and_then(route_of);
        self.go(route.unwrap_or_default(), cx);
    }

    fn where_it_stands(&self) -> view::Stands {
        let place = |route: &Route| route.tail().join("/").into_bytes();
        match self.route.depth() {
            0 => view::Stands::root().on(place(&Route::Day(self.day()))),
            depth => view::Stands::page(depth, place(&self.proposal_route())),
        }
    }

    /// The link says more of what is open than it did, and leads to the same place.
    pub(crate) fn stands_here(&mut self, cx: &mut Context<Self>) {
        self.visits.replaces();
        self.visits.settle(self.where_it_stands(), cx);
    }

    /// Takes away the last thing that came over the days: a menu, the form, the event.
    pub(crate) fn step_back(&mut self, cx: &mut Context<Self>) {
        if self.over.is_some() {
            return self.closes_over(cx);
        }
        if self.form.take().is_some() {
            if matches!(self.route, Route::New(_)) {
                self.go(Route::Now, cx);
            }
            return cx.notify();
        }
        match self.visits.pops(self.route.depth()) {
            true => {
                self.visits.replaces();
                self.go(Route::Now, cx);
            }
            false => self.visits.back(cx),
        }
    }

    pub(crate) fn step_under(&mut self, cx: &mut Context<Self>) {
        self.visits.steps_under();
        self.go(Route::Now, cx);
    }

    /// Shows the days that hold this one.
    pub(crate) fn looks_at(&mut self, day: Day, cx: &mut Context<Self>) {
        let was = self.window();
        self.at = Some(day).filter(|day| *day != self.today);
        if self.endless().is_some() {
            self.begins_with(day);
        }
        if self.window() == was {
            self.held.hour = None;
            self.held.sight.bring(days::At::whole(day), None);
        } else {
            self.held.is_turned();
        }
        self.read_days(cx);
        self.visits.settle(self.where_it_stands(), cx);
        cx.notify();
    }

    /// Shows the days before these or after them.
    pub(crate) fn turns(&mut self, ahead: bool, cx: &mut Context<Self>) {
        let to = self.span().turned(self.day_in_sight(), ahead, self.alone);
        self.looks_at(to, cx);
    }

    /// Whether a day has a page of its own, beside the one that shows it among others.
    pub(crate) fn has_days_to_open(&self) -> bool {
        match self.span() {
            Span::Day => false,
            Span::Week => !self.alone,
            Span::Month | Span::Plan => true,
        }
    }

    pub(crate) fn shows_day(&mut self, day: Day, cx: &mut Context<Self>) {
        self.at = Some(day).filter(|day| *day != self.today);
        self.shows_span(Span::Day, cx);
    }

    /// Opens what stands on a day: an event beside the days, and what another program keeps where that
    /// program shows it.
    pub(crate) fn opens(&mut self, of: &Of, day: Day, cx: &mut Context<Self>) {
        match of {
            Of::Event(event, time) => {
                let pressed = Some((day, Some(of.clone())));
                self.go_from(Route::at(*event, *time), pressed, cx);
            }
            Of::Listed(address, _) => {
                if let Some(link) = self.link_of(address) {
                    cx.host().open_link(&link);
                }
            }
        }
    }

    pub(crate) fn shows_span(&mut self, span: Span, cx: &mut Context<Self>) {
        self.keeps(|kept| kept.span = span, cx);
        self.held.is_turned();
        self.over = None;
        self.drag = None;
        self.finds_its_place();
        self.read_days(cx);
        cx.notify();
    }

    /// The conversation about one time of an event.
    pub(crate) fn talk_link(&self, event: EventId, time: Time) -> Option<String> {
        let place = self.talk_of(event, time);
        view::talk::link_to(self.chain.as_ref()?, self.talks.program()?, &place, None)
    }

    pub(crate) fn talk_of(&self, event: EventId, time: Time) -> messaging_trait::Address {
        messaging_trait::Address::of(messaging_trait::Resource {
            program: self.runs_as.clone(),
            kind: calendar_contract::TIME.to_owned(),
            id: calendar_contract::id_of(event, time),
        })
    }

    /// The whole link of an address here: what an app opens, and what the label of a thing is asked
    /// by.
    pub(crate) fn link_of(&self, address: &str) -> Option<String> {
        ducklink::on_chain(self.chain.as_ref()?, address)
    }

    pub(crate) fn named(&self, account: AccountNumber) -> String {
        match self.accounts.faces().name(account) {
            Some(name) => name.to_owned(),
            None if self.accounts.names().holds(account) | self.accounts.refused().is_some() => {
                say!(name_unknown).to_owned()
            }
            None => as_is!("…").to_owned(),
        }
    }

    /// Several of them by name, the first few and how many others.
    pub(crate) fn all_named(&self, accounts: &[AccountNumber], of: usize) -> String {
        let names: Vec<String> = accounts
            .iter()
            .take(3)
            .map(|one| self.named(*one))
            .collect();
        words::together(names, of.saturating_sub(accounts.len().min(3)))
    }
}

impl Render for Calendar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        ui::render(self, window, cx)
    }
}

view::sentences!();
