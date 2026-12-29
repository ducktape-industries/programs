//! Nodes: the connected network, its members and the validators' vote, laid out as Compute is. What is
//! read of the node lives in one entity a subject; the root keeps the pick, the members and the vote.

#[macro_use(as_is, say)]
extern crate view as _;

use std::cell::Ref;

use identity_contract::{Kind, Standing};
use serde::{Deserialize, Serialize};
use view::accounts::{Accounts, Holder, Principal};
use view::methods;
use view::prelude::*;
use vote_view::ui::COMPUTER;

mod computers;
mod health;
mod motions;
mod peers;
mod queries;
mod row;
mod storage;
mod storages;
mod stowed;
mod taking;
mod tip;
mod traffic;
mod ui;
mod voting;
mod watch;
mod whom;
mod words;

use health::{Blocks, History};
use peers::Peers;
use queries::Node;
use storage::{Shown, Storage};
use stowed::Stowed;
use taking::Taking;
use tip::Tip;
use traffic::Traffic;
use view::design::Pages;
use voting::Voting;

const ADD: &str = "add";
const THIS_NODE: &str = "here";
const THIS_COMPUTER: &str = "this-computer";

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
    pub(crate) chain: Option<String>,
    #[serde(skip)]
    heads: Option<Task<()>>,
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
    pub(crate) storages: storages::Storages,
    #[serde(skip)]
    pub(crate) owned: computers::Owned,
    #[serde(skip)]
    pub(crate) stowed: Told<Stowed>,
    #[serde(skip)]
    pub(crate) led: Option<Led>,
    #[serde(skip)]
    pub(crate) answers: design::Answers,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Pick {
    #[default]
    Network,
    Member(Vec<u8>),
    /// The page of the line that adds a computer.
    Adding,
    /// A computer of the reader's, or one that asks to be, by its halo's key.
    Computer(Vec<u8>),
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Screen {
    Nodes,
    /// This node, by a link, until its status says which it is.
    Here,
    Picked(Pick),
    /// What a computer's page asks in its place.
    Asked(Pick),
    Storage(storages::Page),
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
    ];
    const PLACES: &'static [view::Place] = &[view::Place {
        route: THIS_COMPUTER,
        icon: "icons/server.svg",
        name: crate::sentences::this_computer_page.english(),
    }];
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
        cx.follow::<methods::HostRoute>((), |view, route, cx| match route {
            Ok(route) => view.route_to(&route, cx),
            Err(refusal) => cx.log_refused("the route", &refusal),
        })
        .detach();
        self.connect(cx);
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

    pub(crate) fn stowed(&self) -> Ref<'_, Stowed> {
        read_of(&self.stowed)
    }

    pub(crate) fn read(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.nodes,
            |_, cx| queries::nodes(cx.host()),
            Self::read,
        );
    }

    pub(crate) fn reads_the_members(&self) -> bool {
        !(is_answered(&self.nodes) & self.tip().is_answered())
    }

    pub(crate) fn member(&self, key: &[u8]) -> Option<&Node> {
        self.nodes.ready()?.iter().find(|node| node.key == key)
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
            pages.push(Screen::Picked(self.pick.clone()));
        }
        if self.opened & self.owned.asked.is_some() {
            pages.push(Screen::Asked(self.pick.clone()));
        }
        let page = &self.storages.page;
        if self.opened && self.pick == Pick::Network && *page != storages::Page::List {
            pages.push(Screen::Storage(page.clone()));
        }
        pages
    }

    pub(crate) fn open(&self) -> Option<Vec<u8>> {
        match (&self.pick, self.opened) {
            (Pick::Member(key), true) => Some(key.clone()),
            _ => None,
        }
    }

    pub(crate) fn choose(&mut self, pick: Pick, cx: &mut Context<Self>) {
        if self.pick != pick {
            self.close_page();
            self.owned.leaves_the_page();
        }
        self.led = None;
        self.pick = pick;
        self.opened = true;
        self.pane_moved(cx);
        cx.notify();
    }

    pub(crate) fn route_to(&mut self, route: &str, cx: &mut Context<Self>) {
        let member = route.strip_prefix(COMPUTER);
        let member = member.and_then(|key| design::unhex(key.strip_prefix('/')?));
        if let Some(key) = member {
            return self.choose(Pick::Member(key), cx);
        }
        self.led = match route {
            ADD => Some(Led::Adding),
            THIS_NODE => Some(Led::ThisNode),
            THIS_COMPUTER => Some(Led::ThisComputer),
            _ => None,
        };
        self.opens_as_led(cx);
        cx.notify();
    }

    pub(crate) fn opens_as_led(&mut self, cx: &mut Context<Self>) {
        let reads = self.storages.reader.is_some();
        let pick = match self.led {
            Some(Led::Adding) if reads => return self.add_computer(false, cx),
            Some(Led::ThisNode) => self.tip().this().map(|key| Pick::Member(key.to_vec())),
            Some(Led::ThisComputer) => {
                let read = self.owned();
                let this = read.and_then(computers::Read::this_computer);
                this.map(|key| Pick::Computer(key.to_vec()))
            }
            Some(Led::Adding) | None => None,
        };
        if let Some(pick) = pick {
            self.choose(pick, cx);
        }
    }

    pub(crate) fn back(&mut self, cx: &mut Context<Self>) {
        let on_the_network = self.pick == Pick::Network;
        match self.voting.confirming.is_empty() {
            false => self.voting.confirming.clear(),
            true if self.owned.asked.is_some() => self.owned.leaves_the_question(),
            true if on_the_network && self.storages_back(cx) => return,
            true => self.close_page(),
        }
        self.pane_moved(cx);
        cx.notify();
    }

    pub(crate) fn close_page(&mut self) {
        self.led = None;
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

    fn member_shown(&self, cx: &App) -> Option<&[u8]> {
        let stands = self.opened || !cx.touch();
        match &self.pick {
            Pick::Member(key) if stands => Some(key),
            _ => None,
        }
    }

    pub(crate) fn pane_moved(&mut self, cx: &mut Context<Self>) {
        let member = self.member_shown(cx).map(<[u8]>::to_vec);
        let is_this = member.is_some() && member.as_deref() == self.tip().this();
        let is_member = member.is_some();
        let lists_storages = self.storages.page == storages::Page::List;
        let shown = match (is_member, is_this, lists_storages) {
            (true, true, _) => Shown::Pane,
            (false, _, false) => Shown::Room,
            _ => Shown::Meter,
        };
        let this = self.tip().this().map(<[u8]>::to_vec);
        tell(&self.peers, cx, |peers, cx| peers.stand(is_member, cx));
        tell(&self.traffic, cx, |traffic, cx| traffic.stand(is_this, cx));
        tell(&self.storage, cx, |storage, cx| storage.stand(shown, cx));
        tell(&self.stowed, cx, |stowed, cx| stowed.told_by(this, cx));
    }

    pub(crate) fn validators(&self) -> Option<usize> {
        let nodes = self.nodes.ready()?;
        Some(nodes.iter().filter(|node| node.validator).count())
    }

    pub(crate) fn operator(&self, node: &Node) -> Option<String> {
        let names = self.accounts.names();
        let holder = match names.holder(&node.key) {
            Holder::Account(holder) => holder,
            Holder::Nobody => return Some(say!(on_no_account).to_owned()),
            Holder::Coming => return self.accounts.refused().map(words::operator_unread),
        };
        let face = names.face(&Principal::Account(holder))?;
        let (operator, computer) = match face.kind {
            Kind::User => (holder, None),
            Kind::Program {
                manager,
                standing: Standing::Active,
                ..
            } => (manager, Some(face.name.clone())),
            Kind::Program {
                manager,
                standing: Standing::Suspended,
                ..
            } => (manager, Some(words::suspended(&face.name))),
            Kind::Program { .. } | Kind::System(_) | Kind::Foreign { .. } => return None,
        };
        let operator = names.member(&Principal::Account(operator));
        let is_named = !operator.is_empty();
        is_named.then(|| words::operated_by(&operator, computer))
    }
}

export_view!(Nodes);

#[cfg(test)]
mod tests;

view::sentences!();
