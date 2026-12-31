//! Nodes: the connected network, its members and the validators' vote, laid out as Compute is. What is
//! read of the node lives in one entity a subject; the root keeps the pick, the members and the vote.

#[macro_use(as_is, say)]
extern crate view as _;

use std::cell::Ref;

use halo_contract::LOG_ASK;
use halo_role::link::{ADD, MEET};
use identity_role::{Kind, Standing};
use schedule_view::Reader;
use serde::{Deserialize, Serialize};
use setting_view::Setting;
use view::accounts::{Accounts, Holder, Principal};
use view::methods::{GuardHere, Lead};
use view::prelude::*;
use vote_view::ui::COMPUTER;

mod candidates;
mod computers;
mod health;
mod hosting;
mod limits;
mod meet;
mod motions;
mod others;
mod peers;
mod preview;
mod queries;
mod row;
mod running;
mod storage;
mod taking;
mod tip;
mod traffic;
mod ui;
mod voting;
mod watch;
mod whom;
mod words;

use health::{Blocks, History};
use meet::Meet;
use others::Others;
use peers::Peers;
use queries::Node;
use running::Running;
use storage::{Shown, Storage};
use taking::Taking;
use tip::Tip;
use traffic::Traffic;
use view::design::Pages;
use voting::Voting;

const THIS_NODE: &str = "here";
const THIS_COMPUTER: &str = "this-computer";
const NETWORK: &str = "network";
const MEMBER: &str = "member";

#[derive(Serialize, Deserialize, Default)]
pub struct Nodes {
    #[serde(default)]
    pub(crate) tip: Told<Tip>,
    #[serde(default)]
    pub(crate) newest: Told<Blocks>,
    #[serde(default)]
    pub(crate) history: Told<History>,
    pub(crate) nodes: Reread<Vec<Node>>,
    #[serde(default)]
    pub(crate) pick: Pick,
    #[serde(default)]
    pub(crate) opened: bool,
    #[serde(skip)]
    pub(crate) visits: view::Visits,
    #[serde(skip)]
    pub(crate) chain: Option<String>,
    #[serde(skip)]
    pub(crate) reader: Reader,
    /// What the reader's app says leads any device here, none from one that doesn't say.
    #[serde(skip)]
    pub(crate) lead: Option<Lead>,
    #[serde(skip)]
    heads: Option<Task<()>>,
    #[serde(skip)]
    is_hidden: bool,
    #[serde(skip)]
    following: Option<Subscription>,
    #[serde(skip)]
    pub(crate) accounts: Accounts,
    #[serde(skip)]
    pub(crate) voting: Voting,
    #[serde(skip)]
    pub(crate) taking: Option<Taking>,
    #[serde(skip)]
    pub(crate) peers: Told<Peers>,
    #[serde(skip)]
    pub(crate) traffic: Told<Traffic>,
    #[serde(skip)]
    pub(crate) storage: Told<Storage>,
    #[serde(skip)]
    pub(crate) owned: computers::Owned,
    /// How this device checks that the reader is there.
    #[serde(skip)]
    pub(crate) guard: GuardHere,
    #[serde(skip)]
    pub(crate) review: Option<preview::Review>,
    #[serde(skip)]
    halo: String,
    #[serde(skip)]
    pub(crate) others: Others,
    #[serde(skip)]
    pub(crate) setting: Setting,
    #[serde(skip)]
    pub(crate) met: Reread<Meet>,
    #[serde(skip)]
    pub(crate) running: Running,
    #[serde(skip)]
    pub(crate) seats: Seats,
    #[serde(skip)]
    pub(crate) led: Option<Led>,
    #[serde(skip)]
    pub(crate) answers: design::Answers,
}

/// The programs whose screens the pages lead to, by the roles they fill.
#[derive(Default)]
pub(crate) struct Seats {
    /// What runs builds on a computer, where the use of one shows.
    pub(crate) runner: view::Seat,
    pub(crate) identity: view::Seat,
    pub(crate) software: view::Seat,
    /// What counts the validators' votes, where what the whole network agrees on is set.
    pub(crate) votes: view::Seat,
    /// What keeps the contents of files, where it is set which storages have them.
    pub(crate) blobs: view::Seat,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Pick {
    #[default]
    Network,
    /// What the node of a key keeps and is heard to do: a member's, or that of the node the app is
    /// connected to.
    Member(Vec<u8>),
    /// The page of the line that adds a computer.
    Adding,
    /// The computer a key is of, its node's or its halo's, whoever it belongs to.
    Computer(Vec<u8>),
    /// A request for lines of a log on that computer, by its key and the reading's number.
    LogAsk(Vec<u8>, u64),
    /// The servers the network's computers meet at, and its own link.
    Meet,
    /// The computers a program runs on, and running it on one of the reader's.
    Running(String),
}

/// Where a route leads, kept until what it opens is read or something else is opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Led {
    /// The node the app is connected to, once its status says which it is.
    ThisNode,
    /// The computer the app runs on, once it is read as one of the reader's.
    ThisComputer,
    /// The page of the line that adds a computer, once an account reads.
    Adding,
}

impl Pick {
    /// What the window's history keeps of a picked page: a route wherever one leads there.
    fn address(&self) -> String {
        match self {
            Self::Network => NETWORK.to_owned(),
            Self::Member(key) => format!("{MEMBER}/{}", abi::hex(key)),
            Self::Adding => ADD.to_owned(),
            Self::Computer(key) => format!("{COMPUTER}/{}", abi::hex(key)),
            Self::LogAsk(key, ask) => format!("{LOG_ASK}/{}/{ask}", abi::hex(key)),
            Self::Meet => MEET.to_owned(),
            Self::Running(program) => computers_view::runs_at(program).join("/"),
        }
    }

    /// The page an address names outright: every other waits for what it opens (`Led`).
    fn at(address: &str) -> Option<Self> {
        match address {
            NETWORK => return Some(Self::Network),
            MEET => return Some(Self::Meet),
            _ => {}
        }
        let (whose, key) = address.split_once('/')?;
        let runs = Self::Running(key.to_owned());
        if runs.address() == address {
            return Some(runs);
        }
        if whose == LOG_ASK {
            let (key, ask) = key.split_once('/')?;
            return Some(Self::LogAsk(design::unhex(key)?, ask.parse().ok()?));
        }
        let key = design::unhex(key)?;
        match whose {
            COMPUTER => Some(Self::Computer(key)),
            MEMBER => Some(Self::Member(key)),
            _ => None,
        }
    }
}

fn is_a_route(route: &str) -> bool {
    Pick::at(route).is_some() || Led::at(route).is_some()
}

impl Led {
    fn at(route: &str) -> Option<Self> {
        match route {
            ADD => Some(Self::Adding),
            THIS_NODE => Some(Self::ThisNode),
            THIS_COMPUTER => Some(Self::ThisComputer),
            _ => None,
        }
    }

    fn route(self) -> &'static str {
        match self {
            Self::Adding => ADD,
            Self::ThisNode => THIS_NODE,
            Self::ThisComputer => THIS_COMPUTER,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Screen {
    Nodes,
    /// This node, by a link, until its status says which it is.
    Here,
    Picked(Pick),
    /// What a computer's page asks in its place.
    Asked(Pick),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unheard {
    NotVoting,
    NoNetwork,
}

impl View for Nodes {
    const NAME: &'static str = crate::sentences::nodes.english();
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const ICON: &'static str = "icons/server.svg";
    const TINT: Tint = Tint::Blue;
    const GROUP: &'static str = crate::sentences::monitor.english();
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Chain,
        Capability::Program,
        Capability::Op,
        Capability::Host,
        // what was refused goes by itself once it was read
        Capability::Clock,
        Capability::Blob,
        Capability::Link,
        Capability::Clipboard,
        Capability::Invite,
        Capability::Lane,
    ];
    const PLACES: &'static [view::Place] = &[
        view::Place {
            route: THIS_COMPUTER,
            icon: "icons/server.svg",
            name: crate::sentences::this_computer_page.english(),
        },
        view::Place {
            route: THIS_NODE,
            icon: "icons/activity.svg",
            name: crate::sentences::this_node_page.english(),
        },
        view::Place {
            route: ADD,
            icon: "icons/server-plus.svg",
            name: crate::sentences::add_computer.english(),
        },
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(480.);
    const MENUS: &'static [view::MenuRow] = &[
        view::MenuRow {
            menu: view::Menu::Node,
            route: THIS_NODE,
            icon: "icons/activity.svg",
            name: crate::sentences::this_node_row.english(),
            about: crate::sentences::its_storage_and_traffic.english(),
        },
        view::MenuRow {
            menu: view::Menu::Computer,
            route: THIS_COMPUTER,
            icon: "icons/server.svg",
            name: crate::sentences::what_runs_here.english(),
            about: crate::sentences::choose_it_on_this_computers.english(),
        },
    ];

    fn attach(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.accounts = Accounts::follow(cx, |view| &mut view.accounts);
        cx.observe_self(|view, _, cx| view.look_for_whom(cx))
            .detach();
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => view.session_changed(session, cx),
            Err(refusal) => cx.log_refused("the session", &refusal),
        })
        .detach();
        view::Visits::follow_links(
            cx,
            |view| &mut view.visits,
            |route| is_a_route(route).then(|| route.to_owned()),
            |view, route: String, cx| view.go_to(&route, cx),
        );
        self.connect(cx);
        cx.follow_guard(|view| &mut view.guard);
        cx.observe_drawn(Self::drawn).detach();
        self.visits = view::Visits::follow(
            cx,
            self.where_it_stands(),
            |view| &mut view.visits,
            |view, address, cx| {
                view.visits.returned();
                view.go_to(std::str::from_utf8(&address).unwrap_or_default(), cx);
            },
        );
    }
}

impl Render for Nodes {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        ui::render(self, &window.ladder(), cx)
    }
}

pub(crate) fn log_refused(host: &Host, what: &str, refusal: &Error) {
    host.log(format!("{}: {what} refused: {refusal}", Nodes::NAME));
}

pub(crate) fn unread<T: Clone>(slot: &Reread<T>) -> Reread<T> {
    let shown = slot.ready().cloned();
    Reread::from(shown.map_or(Loadable::Idle, Loadable::Ready))
}

pub(crate) fn is_answered<T>(slot: &Loadable<T>) -> bool {
    slot.ready().is_some() | slot.failed().is_some()
}

type Told<T> = Option<Entity<T>>;

pub(crate) fn tell<T: 'static>(
    told: &Told<T>,
    cx: &mut Context<Nodes>,
    act: impl FnOnce(&mut T, &mut Context<T>),
) {
    told.as_ref()
        .expect("what is read of the node is made as the view attaches")
        .update(cx, act);
}

fn read_of<T>(told: &Told<T>) -> Ref<'_, T> {
    told.as_ref()
        .expect("what is read of the node is made as the view attaches")
        .get()
}

impl Nodes {
    pub(crate) fn tip(&self) -> Ref<'_, Tip> {
        read_of(&self.tip)
    }

    pub(crate) fn newest(&self) -> Ref<'_, Blocks> {
        read_of(&self.newest)
    }

    pub(crate) fn history(&self) -> Ref<'_, History> {
        read_of(&self.history)
    }

    pub(crate) fn peers(&self) -> Ref<'_, Peers> {
        read_of(&self.peers)
    }

    pub(crate) fn traffic(&self) -> Ref<'_, Traffic> {
        read_of(&self.traffic)
    }

    pub(crate) fn storage(&self) -> Ref<'_, Storage> {
        read_of(&self.storage)
    }

    pub(crate) fn read(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.nodes,
            |_, cx| queries::nodes(cx.host()),
            Self::read,
            Self::pane_moved,
        );
    }

    pub(crate) fn reads_the_members(&self) -> bool {
        !(is_answered(&self.nodes) & self.tip().is_answered())
    }

    /// Whether the reader's own computers are still being read. They stand over the members in the list,
    /// however many they are.
    pub(crate) fn reads_the_readers(&self) -> bool {
        let read = &self.owned.read;
        let is_told = read.ready().is_some() | read.unread().is_some();
        self.reader.account.is_some() & !is_told
    }

    /// Whether it is known who reads, so that a page for them can be read.
    pub(crate) fn is_told_who_reads(&self) -> bool {
        !self.setting.chain.is_empty()
    }

    pub(crate) fn member(&self, key: &[u8]) -> Option<&Node> {
        self.nodes.ready()?.iter().find(|node| node.is(key))
    }

    /// The key of the node on the computer `key` is of: a member's, or that of the node the app is
    /// connected to.
    pub(crate) fn node_of(&self, key: &[u8]) -> Option<Vec<u8>> {
        if let Some(member) = self.member(key) {
            return Some(member.key.clone());
        }
        let beside = self.owned().and_then(|read| read.node_beside(key));
        let tip = self.tip();
        let mut keys = [Some(key), beside].into_iter().flatten();
        keys.find(|key| tip.is_this(key)).map(<[u8]>::to_vec)
    }

    /// Whether the page picked is that of the computer whose keys are told by `is_its`.
    pub(crate) fn picks(&self, is_its: impl Fn(&[u8]) -> bool) -> bool {
        match &self.pick {
            Pick::Member(key) | Pick::Computer(key) | Pick::LogAsk(key, _) => is_its(key),
            Pick::Network | Pick::Adding | Pick::Meet | Pick::Running(_) => false,
        }
    }

    /// The page the one picked is reached from: what the reader's own computer may do stands over what
    /// its node keeps, and what the whole network has over where its computers meet.
    fn above(&self) -> Option<Pick> {
        let key = match &self.pick {
            Pick::Member(key) => key,
            Pick::LogAsk(key, _) => return Some(Pick::Computer(key.clone())),
            Pick::Meet => return Some(Pick::Network),
            Pick::Network | Pick::Adding | Pick::Computer(_) | Pick::Running(_) => return None,
        };
        let own = self.owned()?.own(key)?;
        Some(Pick::Computer(own))
    }

    pub(crate) fn is_outside(&self, node: &Node) -> bool {
        self.nodes.ready().is_some() & self.member(&node.key).is_none()
    }

    pub(crate) fn pages(&self) -> Pages<Screen> {
        let mut pages = Pages::root(Screen::Nodes);
        let waits_for_this_node = self.led == Some(Led::ThisNode);
        if waits_for_this_node & !self.opened {
            pages.push(Screen::Here);
        }
        if self.opened {
            if let Some(above) = self.above() {
                pages.push(Screen::Picked(above));
            }
            pages.push(Screen::Picked(self.pick.clone()));
        }
        if self.opened & self.owned.asked.is_some() {
            pages.push(Screen::Asked(self.pick.clone()));
        }
        pages
    }

    pub(crate) fn open(&self) -> Option<Vec<u8>> {
        match &self.pick {
            Pick::Member(key) | Pick::Computer(key) | Pick::LogAsk(key, _) if self.opened => {
                Some(key.clone())
            }
            _ => None,
        }
    }

    /// Beside the list a pick only turns the pane; on a page of its own it is a visit.
    pub(crate) fn choose(&mut self, pick: Pick, cx: &mut Context<Self>) {
        let is_beside = !design::one_page(ui::LIST, cx);
        if is_beside {
            self.visits.replaces();
        }
        if self.pick != pick {
            self.close_page();
            self.owned.leaves_the_page();
        }
        self.owned.rows_stand_anew();
        self.led = None;
        self.pick = pick;
        self.opened = true;
        self.pane_moved(cx);
        self.name_the_page(cx);
        cx.notify();
    }

    fn go_to(&mut self, address: &str, cx: &mut Context<Self>) {
        if let Some(pick) = Pick::at(address) {
            return self.choose(pick, cx);
        }
        let Some(led) = Led::at(address) else {
            return self.go_to_the_list(cx);
        };
        self.led = Some(led);
        self.opens_as_led(cx);
        self.name_the_page(cx);
        cx.notify();
    }

    /// Names the picked page to the window's history, or the route that waits for one: a question over it is
    /// the view's own to leave.
    pub(crate) fn name_the_page(&mut self, cx: &mut Context<Self>) {
        self.visits.settle(self.where_it_stands(), cx);
    }

    fn where_it_stands(&self) -> view::Stands {
        let led = self.led.map(|led| led.route().to_owned());
        let page = led.or_else(|| self.opened.then(|| self.pick.address()));
        let is_over_another = self.opened && self.above().is_some();
        let depth = usize::from(page.is_some()) + usize::from(is_over_another);
        view::Stands::page(depth, page.unwrap_or_default())
    }

    pub(crate) fn opens_as_led(&mut self, cx: &mut Context<Self>) {
        let reads = self.reader.account.is_some();
        let pick = match self.led {
            Some(Led::Adding) if reads => {
                self.visits.replaces();
                return self.add_computer(cx);
            }
            Some(Led::ThisNode) => self.tip().this().map(|key| Pick::Member(key.to_vec())),
            Some(Led::ThisComputer) => {
                let read = self.owned();
                let this = read.and_then(computers::Read::this_computer);
                this.map(|key| Pick::Computer(key.to_vec()))
            }
            Some(Led::Adding) | None => None,
        };
        if let Some(pick) = pick {
            self.visits.replaces();
            self.choose(pick, cx);
        }
    }

    /// Whether Back closes something of the page or the page itself, rather than leave the window's visit.
    pub(crate) fn pops(&self) -> bool {
        let asks = !self.voting.confirming.is_empty();
        asks || self.visits.pops(self.pages().depth())
    }

    pub(crate) fn step_back(&mut self, cx: &mut Context<Self>) {
        match self.pops() {
            true => self.back(cx),
            false => self.visits.back(cx),
        }
    }

    /// From a page a link or a return landed on to the list, as a visit of its own: Back returns here.
    pub(crate) fn step_under(&mut self, cx: &mut Context<Self>) {
        self.visits.steps_under();
        self.close(cx);
    }

    /// The list as the view first opens, with nothing picked.
    fn go_to_the_list(&mut self, cx: &mut Context<Self>) {
        self.close_page();
        self.owned.leaves_the_page();
        self.pick = Pick::default();
        self.close(cx);
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.close_page();
        self.pane_moved(cx);
        self.name_the_page(cx);
        cx.notify();
    }

    pub(crate) fn back(&mut self, cx: &mut Context<Self>) {
        match self.voting.confirming.is_empty() {
            false => self.voting.confirming.clear(),
            true if self.owned.asked.is_some() => self.owned.leaves_the_question(),
            true => {
                self.visits.replaces();
                return match self.above() {
                    Some(above) => self.choose(above, cx),
                    None => self.close(cx),
                };
            }
        }
        self.pane_moved(cx);
        cx.notify();
    }

    pub(crate) fn close_page(&mut self) {
        self.led = None;
        if let Pick::LogAsk(node, _) = &self.pick {
            self.review = None;
            self.pick = Pick::Computer(node.clone());
        }
        let Some(page) = self.open() else {
            self.opened = false;
            return;
        };
        self.opened = false;
        let landed_here = matches!(self.voting.outcome, Some(Ok(_)))
            && self.voting.pressed_on.as_ref() == Some(&page);
        if landed_here {
            self.voting.outcome = None;
        }
    }

    /// Whether the page picked is on screen: opened over the list, or beside it.
    pub(crate) fn stands_open(&self, cx: &App) -> bool {
        self.opened || !cx.touch()
    }

    pub(crate) fn computer_shown(&self, cx: &App) -> Option<&[u8]> {
        match &self.pick {
            Pick::Member(key) | Pick::Computer(key) | Pick::LogAsk(key, _)
                if self.stands_open(cx) =>
            {
                Some(key)
            }
            _ => None,
        }
    }

    fn member_shown(&self, cx: &App) -> Option<Vec<u8>> {
        let key = self.computer_shown(cx)?;
        match &self.pick {
            Pick::Computer(_) if self.is_the_readers(key) != Some(false) => None,
            Pick::LogAsk(..) => None,
            Pick::Computer(_) => self.node_of(key),
            _ => Some(key.to_vec()),
        }
    }

    pub(crate) fn pane_moved(&mut self, cx: &mut Context<Self>) {
        self.look_at_the_one_shown(cx);
        self.look_at_the_ask(cx);
        self.look_at_what_runs(cx);
        self.look_at_how_it_is_met(cx);
        let member = self.member_shown(cx);
        let is_this = member.is_some() && member.as_deref() == self.tip().this();
        let is_member = member.is_some();
        let shown = match is_this {
            true => Shown::Pane,
            false => Shown::Meter,
        };
        tell(&self.peers, cx, |peers, cx| peers.stand(is_member, cx));
        tell(&self.traffic, cx, |traffic, cx| traffic.stand(is_this, cx));
        tell(&self.storage, cx, |storage, cx| storage.stand(shown, cx));
    }

    pub(crate) fn validators(&self) -> Option<usize> {
        let nodes = self.nodes.ready()?;
        Some(nodes.iter().filter(|node| node.validator).count())
    }

    pub(crate) fn operator(&self, node: &Node) -> Option<String> {
        let operator = match self.who_operates(&node.key, &node.listed)? {
            Holder::Account(operator) => operator,
            Holder::Nobody => return Some(say!(on_no_account).to_owned()),
            Holder::Coming => return self.accounts.refused().map(words::operator_unread),
        };
        let names = self.accounts.names();
        let operator = names.member(&Principal::Account(operator));
        let is_named = !operator.is_empty();
        is_named.then(|| words::operated_by(&operator, self.account_of_its_own(&node.key)))
    }

    /// What the account a computer's key is on is called, where that is the computer's and no person's.
    fn account_of_its_own(&self, key: &[u8]) -> Option<String> {
        let names = self.accounts.names();
        let Holder::Account(holder) = names.holder(key) else {
            return None;
        };
        let face = names.face(&Principal::Account(holder))?;
        match face.kind()? {
            Kind::Program {
                standing: Standing::Active,
                ..
            } => Some(face.name.clone()),
            Kind::Program {
                standing: Standing::Suspended,
                ..
            } => Some(words::suspended(&face.name)),
            Kind::User | Kind::Program { .. } | Kind::System(_) | Kind::Foreign { .. } => None,
        }
    }
}

export_view!(Nodes);

#[cfg(test)]
mod tests;

view::sentences!();
