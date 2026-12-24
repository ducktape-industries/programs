//! Approval requests as their reader meets them. Opened alone: what waits for the reader, alike
//! requests as one row, to read one or answer many at once, and the answers the reader gave.
//! Opened from a request's link: that request's card, whose ops the reader's own app sends.
mod alike;
mod batch;
mod describe;
mod gather;
mod lists;
mod read;
mod send;
mod signature;
#[cfg(test)]
mod tests;
mod ui;
mod words;

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use serde::{Deserialize, Serialize};
use view::Given;
use view::accounts::{Accounts, Names};
use view::methods::{ChainHeads, Framing, HostRoute};
use view::prelude::*;

pub(crate) use batch::Batch;
use lists::History;
pub(crate) use read::{Asked, Shown, Waiting};
use read::{Held, Source};
use send::{Sent, Stands, Stop};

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
            Tab::Waiting => words::WAITING,
            Tab::History => words::HISTORY,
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
    reader: Option<u64>,
    #[serde(skip)]
    titled: bool,
    #[serde(skip)]
    framed: bool,
    #[serde(skip)]
    accounts: Accounts,
    #[serde(skip)]
    held: Rc<RefCell<Held>>,
    #[serde(skip)]
    request: Reread<Option<Shown>>,
    #[serde(skip)]
    listed: Option<u64>,
    #[serde(skip)]
    waiting: Reread<Waiting>,
    #[serde(skip)]
    history: Option<History>,
    #[serde(skip)]
    heads: Option<Task<()>>,
    #[serde(skip)]
    now: Option<u64>,
    #[serde(skip)]
    ticked: BTreeSet<u64>,
    #[serde(skip)]
    batch: Option<Batch>,
    #[serde(skip)]
    steps: design::Moves<u64, Option<design::Step>>,
    #[serde(skip)]
    signed: design::Moves<u64, bool>,
    #[serde(skip)]
    acting: Option<(u64, usize, Task<()>)>,
    #[serde(skip)]
    stopped: BTreeMap<u64, Stop>,
    #[serde(skip)]
    copied: Option<u64>,
}

impl View for Requests {
    const NAME: &'static str = "Approval";
    const DESCRIPTION: &'static str = "The requests that wait for you, to approve or decline one by one or many at once, and the answers you gave.";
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
        cx.follow::<HostRoute>((), |view, route, cx| match route {
            Ok(route) => {
                view.visits.routed();
                let screen = words::route_of(&route).map_or(Screen::Lists, Screen::Linked);
                view.go(screen, cx)
            }
            Err(refused) => cx.log_refused("the route", &refused),
        })
        .detach();
        view::Visits::follow(
            cx,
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
                view.framed = framing != Framing::default();
                cx.notify();
            }
            Err(refused) => cx.log_refused("what the embedder hands", &refused),
        })
        .detach();
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => {
                view.chain = Some(session.chain_id);
                if view.reader != session.account {
                    view.reader = session.account;
                    view.reread(cx);
                    view.list(cx);
                }
                cx.notify();
            }
            Err(refused) => cx.log_refused("the session", &refused),
        })
        .detach();
        self.reread(cx);
        self.name_place(cx);
    }
}

export_view!(Requests);

impl Requests {
    fn source(&self, reading: &Reading) -> Source {
        Source::new(reading, self.held.clone())
    }

    pub(crate) fn names(&self) -> &Names {
        self.accounts.names()
    }

    fn reread(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.request,
            |view, reading| {
                view.source(reading)
                    .shown(view.screen.request(), view.reader)
            },
            Self::reread,
        );
    }

    fn read_waiting(&mut self, cx: &mut Context<Self>) {
        let Some(reader) = self.listed else {
            return;
        };
        cx.reread_then(
            self,
            |view| &mut view.waiting,
            |view, reading| view.source(reading).waiting(reader),
            Self::read_waiting,
            Self::waited,
        );
    }

    fn waited(&mut self, cx: &mut Context<Self>) {
        let Some(waiting) = self.waits() else {
            return;
        };
        let still: BTreeSet<u64> = waiting.asked.iter().map(|asked| asked.n).collect();
        self.ticked.retain(|n| still.contains(n));
        self.stopped.retain(|n, stop| {
            let ran = stop.stands == Stands::Unrecorded;
            ran || still.contains(n)
        });
        let nothing_gathered = self.screen == Screen::Gathered && !self.gathers();
        if nothing_gathered {
            self.back(cx);
        }
    }

    pub(crate) fn read_again(&mut self, cx: &mut Context<Self>) {
        self.reread(cx);
        self.read_waiting(cx);
        if let Some(history) = &mut self.history {
            history.reread(cx);
        }
    }

    fn list(&mut self, cx: &mut Context<Self>) {
        let reader = match (self.screen, self.listed) {
            (Screen::Linked(_), None) => None,
            _ => self.reader,
        };
        if self.listed == reader {
            return;
        }
        self.listed = reader;
        self.waiting = Reread::default();
        self.ticked.clear();
        self.stopped.clear();
        self.batch = None;
        self.history = reader.map(|reader| History::read(reader, self.held.clone(), cx));
        self.heads = reader.map(|_| {
            cx.follow::<ChainHeads>((), |view, head, cx| match head {
                Ok(head) => view.ticks(head.time, cx),
                Err(refused) => cx.log_refused("the chain's heads", &refused),
            })
        });
        self.read_waiting(cx);
    }

    fn ticks(&mut self, time: u64, cx: &mut Context<Self>) {
        let drawn = self.now;
        let reads_otherwise = drawn.is_none_or(|drawn| {
            let aged = |at: u64| design::ago(drawn, at) != design::ago(time, at);
            let mut asked = self.waits().into_iter().flat_map(|waiting| &waiting.asked);
            asked.any(|asked| asked.at.is_some_and(aged)) || design::day(drawn) != design::day(time)
        });
        if reads_otherwise {
            self.now = Some(time);
            self.sort_history();
            cx.notify();
        }
    }

    pub(crate) fn sort_history(&mut self) {
        let now = self.now;
        if let Some(history) = &mut self.history {
            history.sort(self.accounts.names(), now);
        }
    }

    pub(crate) fn waits(&self) -> Option<&Waiting> {
        self.waiting.ready()
    }

    pub(crate) fn gathers(&self) -> bool {
        self.batch.is_some() || !self.ticked.is_empty()
    }

    pub(crate) fn go(&mut self, screen: Screen, cx: &mut Context<Self>) {
        let nothing_gathered = screen == Screen::Gathered && !self.gathers();
        let screen = match nothing_gathered {
            true => Screen::Lists,
            false => screen,
        };
        let other_request = self.screen.request() != screen.request();
        self.screen = screen;
        if other_request {
            self.copied = None;
            self.request = Reread::default();
            self.reread(cx);
        }
        self.list(cx);
        self.name_place(cx);
        cx.notify();
    }

    fn name_place(&mut self, cx: &mut Context<Self>) {
        let depth = usize::from(self.screen != Screen::Lists);
        let place = self.screen.place().into_bytes();
        self.visits.settle(depth, place, cx);
    }

    fn back(&mut self, cx: &mut Context<Self>) {
        self.visits.replaces();
        self.go(Screen::Lists, cx);
    }

    pub(crate) fn step_back(&mut self, cx: &mut Context<Self>) {
        match self.visits.pops(1) {
            true => self.back(cx),
            false => self.visits.back(cx),
        }
    }

    pub(crate) fn pick_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.tab = tab;
        cx.notify();
    }

    pub(crate) fn tick(&mut self, every: &[u64], cx: &mut Context<Self>) {
        if self.is_sending() {
            return;
        }
        self.put_away();
        let all = every.iter().all(|n| self.ticked.contains(n));
        for n in every {
            match all {
                true => self.ticked.remove(n),
                false => self.ticked.insert(*n),
            };
        }
        match self.screen {
            Screen::Lists => cx.notify(),
            _ => self.go(Screen::Gathered, cx),
        }
    }

    pub(crate) fn gather(&mut self, every: &[u64], cx: &mut Context<Self>) {
        if !self.is_sending() {
            self.put_away();
            self.ticked.extend(every);
        }
        self.go(Screen::Gathered, cx);
    }

    pub(crate) fn clear(&mut self, cx: &mut Context<Self>) {
        self.ticked.clear();
        match self.screen {
            Screen::Gathered => self.step_back(cx),
            _ => cx.notify(),
        }
    }

    pub(crate) fn shown(&self) -> Option<&Shown> {
        self.request.ready()?.as_ref()
    }

    pub(crate) fn acting(&self) -> Option<usize> {
        let (n, at, _) = self.acting.as_ref()?;
        let shown = self.screen.request() == Some(*n);
        shown.then_some(*at)
    }

    pub(crate) fn link(&self) -> Option<String> {
        let chain = self.chain.as_deref()?;
        let n = self.shown()?.asked.n;
        Some(words::link(chain, approvals_contract::PROGRAM, n))
    }

    pub(crate) fn open_whole(&mut self, cx: &mut Context<Self>) {
        if let Some(link) = self.link() {
            cx.host().open_link_pane(&link);
        }
    }

    pub(crate) fn act(&mut self, at: usize, cx: &mut Context<Self>) {
        if self.is_sending() {
            return;
        }
        let Some(shown) = self.shown() else {
            return;
        };
        let n = shown.asked.n;
        let Some(action) = shown.actions.get(at).cloned() else {
            return;
        };
        let held = self.stopped.remove(&n);
        let approves = action.label == approvals_contract::APPROVE;
        let host = cx.host();
        let acting = cx.land(
            async move { Ok(send::act(&host, &action, held.as_ref()).await) },
            move |view, sent, cx| view.acted(n, approves, sent, cx),
        );
        self.acting = Some((n, at, acting));
        cx.notify();
    }

    fn acted(&mut self, n: u64, approves: bool, sent: Result<Sent, Error>, cx: &mut Context<Self>) {
        self.acting = None;
        let stop = match sent {
            Ok(sent) => sent.err(),
            Err(refused) => Some(Stop::refused(&refused)),
        };
        let is_approved = approves && stop.is_none();
        if is_approved {
            cx.haptic(Haptic::Done);
        }
        self.stopped.extend(stop.map(|stop| (n, stop)));
        cx.notify();
    }
}

impl Render for Requests {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = &design::ladder(window.touch());
        let history = self.history.as_ref();
        if history.is_some_and(|history| !history.is_sorted_by(self.names())) {
            self.sort_history();
        }
        let linked = matches!(self.screen, Screen::Linked(_));
        let pops = !linked && self.visits.pops(1) && self.screen != Screen::Lists;
        let back = cx.listener(|view: &mut Requests, _: &BackEvent, _, cx| view.back(cx));
        let fills_a_phone = ladder.touch && !self.framed;
        let card_alone = linked && !fills_a_phone;
        let body = match (linked, fills_a_phone) {
            (true, false) => ui::showing(self, ladder, &theme, cx),
            (true, true) => ui::linked(self, ladder, &theme, cx),
            (false, _) => ui::screen(self, ladder, &theme, cx),
        };
        div()
            .id("approvals")
            .size_full()
            .flex()
            .flex_col()
            .when(!card_alone, |root| root.bg(theme.background))
            .text_color(theme.foreground)
            .text_size(design::text::BODY)
            .when(pops, |root| root.on_back(back))
            .child(body)
    }
}
