//! Approval requests as their reader meets them: what waits for the reader, alike requests as one
//! row, to read one or answer many at once, the answers the reader gave, and one request's card,
//! whose ops the reader's own app sends. Drawn in another view it is that card alone.

#[macro_use(as_is, say)]
extern crate view as _;

mod alike;
mod answering;
mod batch;
mod card;
mod decision;
mod describe;
mod difference;
mod gather;
mod guarded;
mod items;
mod lists;
mod read;
mod send;
mod sheet;
mod signature;
#[cfg(test)]
mod tests;
mod ui;
mod words;

use std::cell::{Ref, RefCell};
use std::rc::Rc;

use serde::{Deserialize, Serialize};
use view::accounts::{Accounts, Names, Principal};
use view::design::wanted::Wanted;
use view::design::{Said, Stand};
use view::labels::{Labels, Standings};
use view::methods::{AnswerItem, Framing, ItemIs, KeyState, WatchItemAsks, WatchKey, refusal};
use view::nobody::Nobody;
use view::prelude::*;
use view::{CardOpens, Given, Linked};

use answering::Answering;
use card::{Card, CardRead};
use lists::Lists;
use read::Held;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Tab {
    #[default]
    Waiting,
    History,
}

impl Tab {
    pub(crate) const ALL: [Tab; 2] = [Tab::Waiting, Tab::History];

    pub(crate) fn id(self) -> &'static str {
        match self {
            Tab::Waiting => "approval-tab-waiting",
            Tab::History => "approval-tab-history",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Tab::Waiting => say!(waiting),
            Tab::History => say!(history),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Screen {
    #[default]
    Lists,
    Linked(u64),
    Picked(u64),
    Gathered,
    Answered(u64),
}

const PICKED: &str = "/picked";
const ANSWERED: &str = "/answered";
const GATHERED: &str = "selected";

impl Screen {
    fn request(self) -> Option<u64> {
        match self {
            Screen::Linked(n) | Screen::Picked(n) => Some(n),
            Screen::Lists | Screen::Gathered | Screen::Answered(_) => None,
        }
    }

    fn place(self) -> String {
        match self {
            Screen::Lists => String::new(),
            Screen::Linked(n) => n.to_string(),
            Screen::Picked(n) => format!("{n}{PICKED}"),
            Screen::Gathered => GATHERED.to_owned(),
            Screen::Answered(n) => format!("{n}{ANSWERED}"),
        }
    }

    fn at(place: &str) -> Screen {
        let numbered = |n: Option<&str>| n.and_then(words::route_of);
        if let Some(n) = numbered(place.strip_suffix(PICKED)) {
            return Screen::Picked(n);
        }
        if let Some(n) = numbered(place.strip_suffix(ANSWERED)) {
            return Screen::Answered(n);
        }
        match place {
            GATHERED => Screen::Gathered,
            _ => words::route_of(place).map_or(Screen::Lists, Screen::Linked),
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
pub struct Requests {
    #[serde(default)]
    screen: Screen,
    #[serde(default)]
    tab: Tab,
    #[serde(skip)]
    visits: view::Visits,
    #[serde(skip)]
    chain: Option<String>,
    #[serde(skip)]
    whose: view::Whose,
    #[serde(skip)]
    reader: Option<u64>,
    #[serde(skip)]
    key: Option<KeyState>,
    #[serde(skip)]
    titled: bool,
    #[serde(skip)]
    opens: CardOpens,
    #[serde(skip)]
    framed: Option<bool>,
    #[serde(skip)]
    arrives: bool,
    #[serde(skip)]
    accounts: Accounts,
    /// The program with everyone's accounts, whose screen lists whom the reader agreed ahead to.
    #[serde(skip)]
    accounts_kept: view::Seat,
    #[serde(skip)]
    held: Rc<RefCell<Held>>,
    #[serde(skip)]
    origins: Labels,
    #[serde(skip)]
    standings: Standings,
    #[serde(skip)]
    card: Option<Entity<Card>>,
    #[serde(skip)]
    hearing_card: Option<Subscription>,
    #[serde(skip)]
    lists_wanted: Wanted<bool>,
    #[serde(skip)]
    lists: Option<Entity<Lists>>,
    #[serde(skip)]
    hearing: Option<Subscription>,
    #[serde(skip)]
    waiting_stand: Stand,
    #[serde(skip)]
    history_stand: Stand,
    #[serde(skip)]
    answering: Answering,
    #[serde(skip)]
    choices: decision::Choices,
    #[serde(skip)]
    guarded: guarded::Guarded,
    #[serde(skip)]
    copied: design::Answers,
    #[serde(skip)]
    told: design::Told,
}

impl View for Requests {
    const NAME: &'static str = crate::sentences::approvals.english();
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const ICON: &'static str = "icons/circle-check.svg";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Program,
        Capability::Op,
        Capability::Link,
        Capability::Chain,
        Capability::Blob,
        Capability::Clipboard,
        Capability::Store,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(320.);

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.accounts = Accounts::follow(cx, |view| &mut view.accounts);
        cx.follow_guard(|view| &mut view.guarded.here);
        cx.follow_seat(
            self,
            abi::role::IDENTITY,
            |view| &mut view.accounts_kept,
            |_, _| {},
        );
        let linked = |route: &str| words::route_of(route).map(Screen::Linked);
        view::Visits::follow_links(cx, |view| &mut view.visits, linked, Self::arrive);
        self.visits = view::Visits::follow(
            cx,
            self.where_it_stands(),
            |view| &mut view.visits,
            |view, place, cx| {
                view.visits.returned();
                let place = std::str::from_utf8(&place).unwrap_or_default();
                view.go(Screen::at(place), cx)
            },
        );
        cx.follow_framing(|view, framing, cx| match framing {
            Ok(framing) => {
                view.titled = Given::of(&framing.given).titled;
                view.framed = Some(framing != Framing::default());
                cx.notify();
            }
            Err(refused) => {
                view.framed = Some(false);
                cx.log_refused("what the embedder hands", &refused);
                cx.notify();
            }
        })
        .detach();
        cx.follow::<WatchItemAsks>((), |_, asked, cx| match asked {
            Ok(asked) => {
                let no_item = String::new();
                let (ask, item) = (asked.ask, no_item);
                cx.host().notify::<AnswerItem>(ItemIs { ask, item });
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => cx.log_refused("the host's item asks", &refused),
        })
        .detach();
        let wanted = self.lists_wanted.clone();
        cx.heed(&wanted, |view, _, cx| view.list(cx)).detach();
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => {
                if view.whose.changes(&session) {
                    view.answering = Answering::default();
                }
                view.chain = Some(session.chain_id);
                if view.reader != session.account {
                    view.read_as(session.account, cx);
                }
                view.name_origins(cx);
                cx.notify();
            }
            Err(refused) => cx.log_refused("the session", &refused),
        })
        .detach();
        cx.follow::<WatchKey>((), |view, key, cx| match key {
            Ok(key) => {
                view.key = Some(key);
                cx.notify();
            }
            Err(refused) => cx.log_refused("this device's key", &refused),
        })
        .detach();
        self.open_card(cx);
        cx.observe_self(Self::settle).detach();
    }
}

export_view!(Requests);

impl Requests {
    pub(crate) fn once_named<E: Styled>(
        &self,
        line: E,
        accounts: impl IntoIterator<Item = u64>,
    ) -> E {
        let accounts = accounts.into_iter().map(Principal::Account);
        let names: Vec<String> = accounts.map(|who| self.names().member(&who)).collect();
        self.accounts
            .once_named(line, names.iter().map(String::as_str))
    }

    pub(crate) fn names(&self) -> &Names {
        self.accounts.names()
    }

    fn nobody(&self) -> Option<Nobody> {
        Nobody::of(self.chain.as_deref()?, self.reader, self.key.as_ref())
    }

    fn read_as(&mut self, reader: Option<u64>, cx: &mut Context<Self>) {
        self.reader = reader;
        self.choices = decision::Choices::default();
        self.names().want(reader);
        self.read_guards(cx);
        if let Some(card) = &self.card {
            card.update(cx, |card, cx| card.read_as(reader, cx));
        }
        self.lists = None;
        self.hearing = None;
    }

    fn open_card(&mut self, cx: &mut Context<Self>) {
        self.choices = decision::Choices::default();
        self.copied.rest();
        self.opens = CardOpens::default();
        if let Some(left) = self.card.take() {
            self.answering.leaves(left.get().n);
        }
        let (reader, held) = (self.reader, self.held.clone());
        let request = self.screen.request();
        let lists = self.lists.as_ref();
        self.card = request.map(|n| {
            let by_its_row = lists.and_then(|lists| lists.get().told(n));
            cx.new(|cx| Card::open(n, reader, held, by_its_row, cx))
        });
        let card = self.card.as_ref();
        self.hearing_card = card.map(|card| cx.subscribe(card, Self::card_was_read));
        self.name_origins(cx);
    }

    fn card_was_read(&mut self, card: Entity<Card>, _: &CardRead, cx: &mut Context<Self>) {
        let read = card.read(|card| (!card.read.is_behind()).then_some(card.n));
        if let Some(n) = read {
            self.answering.card_tells_of(n);
        }
        self.name_origins(cx);
        self.arrive_in_its_tab(cx);
        cx.notify();
    }

    pub(crate) fn name_origins(&mut self, cx: &mut Context<Self>) {
        let Some(chain) = self.chain.clone() else {
            return;
        };
        let links = self.origins_to_name();
        self.origins
            .show(&chain, links, store::LISTED, cx, |view: &mut Requests| {
                &mut view.origins
            });
        let link = self.origin_of_the_card();
        self.standings
            .show(&chain, link, store::LISTED, cx, |view: &mut Requests| {
                &mut view.standings
            });
    }

    fn origin_of_the_card(&self) -> Option<String> {
        let card = self.card.as_ref().map(Entity::get)?;
        card.drawn()?.asked.from.clone()
    }

    fn origins_to_name(&self) -> Vec<String> {
        let card = self.card.as_ref().map(Entity::get);
        let shown = card.as_deref().and_then(Card::drawn);
        let lists = self.lists.as_ref().map(Entity::get);
        let waiting = lists.as_deref().and_then(Lists::waits);
        let batch = self.answering.batch();
        let asked = (shown.into_iter().map(|shown| &shown.asked))
            .chain(waiting.into_iter().flat_map(|waiting| &waiting.asked))
            .chain((batch.into_iter()).flat_map(|batch| batch.each.iter().map(|each| &each.asked)));
        asked.filter_map(|asked| asked.from.clone()).collect()
    }

    pub(crate) fn toggle_details(&mut self, cx: &mut Context<Self>) {
        if let Some(card) = &self.card {
            card.update(cx, Card::toggle_details);
        }
    }

    pub(crate) fn toggle_origin(&mut self, cx: &mut Context<Self>) {
        if let Some(card) = &self.card {
            card.update(cx, Card::toggle_origin);
        }
    }

    fn tab_it_is_in(&self) -> Option<Tab> {
        let reader = self.reader?;
        let card = self.card.as_ref()?.get();
        let shown = card.shown()?;
        let answered = shown.answers.iter().any(|reply| reply.by == reader);
        Some(match (answered, shown.waits) {
            (true, _) => Tab::History,
            (false, true) => Tab::Waiting,
            (false, false) => self.tab,
        })
    }

    fn arrive(&mut self, screen: Screen, cx: &mut Context<Self>) {
        self.go(screen, cx);
        self.arrives = screen != Screen::Lists;
        self.arrive_in_its_tab(cx);
    }

    fn arrive_in_its_tab(&mut self, cx: &mut Context<Self>) {
        let tab = self.tab_it_is_in().filter(|_| self.arrives);
        if let Some(tab) = tab {
            self.pick_tab(tab, cx);
        }
    }

    pub(crate) fn read_again(&mut self, cx: &mut Context<Self>) {
        if let Some(card) = &self.card {
            card.update(cx, Card::reread);
        }
        if let Some(lists) = &self.lists {
            lists.update(cx, Lists::reread);
        }
        cx.notify();
    }

    pub(crate) fn listed(&self) -> Option<Ref<'_, Lists>> {
        let lists = self.lists.as_ref().map(Entity::get);
        let lacks_them = lists.is_none() && self.reader.is_some();
        if lacks_them {
            self.lists_wanted
                .note(|wanted| !std::mem::replace(wanted, true));
        }
        lists
    }

    fn list(&mut self, cx: &mut Context<Self>) {
        let lists = self.reader.map(|reader| {
            let (names, held) = (self.names().clone(), self.held.clone());
            cx.new(|cx| Lists::read(reader, names, held, cx))
        });
        self.hearing = lists
            .as_ref()
            .map(|lists| cx.subscribe(lists, Self::waited));
        self.lists = lists;
        cx.notify();
    }

    fn settle(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(lists) = &self.lists {
            let names = self.accounts.names();
            lists.update(cx, |lists, cx| lists.call_by(names, cx));
        }
        let request = self.screen.request();
        cx.set_showing(request.map(|n| n.to_string()).unwrap_or_default());
        self.settle_card(cx);
    }

    fn settle_card(&mut self, cx: &mut Context<Self>) {
        let card = self.card.as_ref().filter(|_| self.titled).map(Entity::get);
        let Some(card) = card else {
            return;
        };
        let linked = match (card.shown(), card.is_being_read()) {
            (Some(_), _) => Linked::Read,
            (None, true) => Linked::ToBeRead,
            (None, false) => Linked::Missing,
        };
        drop(card);
        (self.opens).settle(linked, |view: &mut Self| Some(&mut view.opens), cx);
    }

    fn in_its_card(&self, shown: AnyElement) -> AnyElement {
        match self.titled {
            true => self.opens.shows("approvals-card-to-come", shown),
            false => shown,
        }
    }

    pub(crate) fn go(&mut self, screen: Screen, cx: &mut Context<Self>) {
        let nothing_gathered = screen == Screen::Gathered && !self.answering.gathers();
        let screen = match nothing_gathered {
            true => Screen::Lists,
            false => screen,
        };
        let other_request = self.screen.request() != screen.request();
        self.screen = screen;
        if other_request {
            self.arrives = false;
            self.open_card(cx);
        }
        self.visits.settle(self.where_it_stands(), cx);
        cx.notify();
    }

    fn where_it_stands(&self) -> view::Stands {
        let place = self.screen.place();
        match (self.screen, self.screen.request()) {
            (Screen::Lists, _) => view::Stands::root(),
            (_, Some(n)) => view::Stands::page(1, n.to_string()).on(place),
            (_, None) => view::Stands::page(1, place),
        }
    }

    fn back(&mut self, cx: &mut Context<Self>) {
        self.visits.replaces();
        self.go(Screen::Lists, cx);
    }

    pub(crate) fn step_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.visits.pops(1) {
            true => {
                self.back(cx);
                self.gives_the_list_the_keys(window)
            }
            false => self.visits.back(cx),
        }
    }

    pub(crate) fn gives_the_list_the_keys(&self, window: &mut Window) {
        let lists = self.lists.as_ref().map(Entity::get);
        if let Some(rows) = lists.and_then(|lists| lists.walked_in(self.tab)) {
            window.focus(rows);
        }
    }

    fn tells(&self) -> (String, Option<Said>) {
        let Some(n) = self.screen.request() else {
            return ("approvals-told".to_owned(), self.answering.tells());
        };
        let card = self.card.as_ref().map(Entity::get);
        let shown = card.as_ref().and_then(|card| card.shown());
        let Some(shown) = shown else {
            return (format!("approvals-told-{n}-reading"), None);
        };
        let names = self.names();
        let stop = self.answering.stop_of(n);
        let said = match (self.answering.acting_on(n), stop) {
            (Some(_), _) => Some(Said::polite(say!(sending))),
            (None, Some(stop)) => {
                let why = words::stopped(names, stop, &shown.asked.asks);
                Some(Said::alert(why))
            }
            (None, None) => {
                let spoken = |by: u64| names.spoken(&Principal::Account(by));
                let answered = shown.answers.last();
                let answered =
                    answered.map(|reply| words::answered_by(&reply.answered, &spoken(reply.by)));
                let passed = shown.passed_on.last();
                let passed = passed.map(|by| words::passed_on_by(&spoken(*by)));
                let came = (shown.answers.len() + shown.passed_on.len()) as u64;
                let said = answered.or(passed);
                said.map(|said| Said::polite(design::capital(&said)).numbered(came))
            }
        };
        (format!("approvals-told-{n}"), said)
    }

    pub(crate) fn show_lists(&mut self, cx: &mut Context<Self>) {
        self.visits.steps_under();
        self.go(Screen::Lists, cx);
    }

    pub(crate) fn pick_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.arrives = false;
        self.tab = tab;
        cx.notify();
    }

    pub(crate) fn link(&self) -> Option<String> {
        let card = self.card.as_ref()?.get();
        self.link_of(card.drawn()?.asked.n)
    }

    pub(crate) fn link_of(&self, n: u64) -> Option<String> {
        let chain = self.chain.as_deref()?;
        ducklink::mint(chain, approvals_contract::PROGRAM, &[&n.to_string()])
    }

    /// Where whom the reader agreed ahead to is listed, and taken off that list.
    pub(crate) fn agreements_link(&self) -> Option<String> {
        let way = [identity_role::link::APPROVALS];
        self.accounts_kept.mint(self.chain.as_deref()?, &way)
    }

    pub(crate) fn copy_link(&mut self, cx: &mut Context<Self>) {
        if let Some(link) = self.link() {
            design::copies(link, ui::COPY, |view: &mut Self| &mut view.copied, cx);
        }
    }
}

impl Render for Requests {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(framed) = self.framed else {
            return div().id("approvals-unframed").w_full().into_any_element();
        };
        let theme = *cx.global::<Theme>();
        let ladder = &window.ladder();
        let card_alone = framed & matches!(self.screen, Screen::Linked(_));
        let pops = !card_alone && self.visits.pops(1) && self.screen != Screen::Lists;
        let back = cx.listener(|view: &mut Requests, _: &BackEvent, _, cx| view.back(cx));
        let body = match card_alone {
            true => self.in_its_card(ui::showing(self, ladder, &theme, cx)),
            false => ui::screen(self, ladder, &theme, cx),
        };
        let (place, said) = self.tells();
        let root = match card_alone {
            true => div().w_full(),
            false => div().size_full().bg(theme.background),
        };
        root.id("approvals")
            .relative()
            .flex()
            .flex_col()
            .text_color(theme.foreground)
            .text_type(design::text::BODY)
            .when(pops, |root| root.on_back(back))
            .child(body)
            .child(self.told.tells(place, said, cx))
            .into_any_element()
    }
}

view::sentences!();
