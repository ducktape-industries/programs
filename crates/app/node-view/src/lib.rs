//! Nodes: the connected network, its members and the validators' vote, laid out as Compute is.
use programs_contract::Contract as Programs;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use valset_contract::Contract as Valset;
use view::methods;
use view::prelude::*;

mod health;
mod motions;
mod queries;
mod row;
mod storage;
mod traffic;
mod ui;
mod voting;
mod watch;
mod words;

use queries::Node;
use row::Row;
use view::design::Pages;
use voting::Voting;

#[derive(Serialize, Deserialize, Default)]
pub struct Nodes {
    #[serde(default)]
    pub(crate) health: health::History,
    #[serde(skip)]
    pub(crate) generation: u64,
    pub(crate) status: Loadable<NodeStatus>,
    pub(crate) nodes: Reread<Vec<Node>>,
    pub(crate) network: Loadable<NetworkStatus>,
    #[serde(default)]
    pub(crate) pick: Pick,
    #[serde(default)]
    pub(crate) opened: bool,
    #[serde(skip)]
    pub(crate) chain: Option<String>,
    #[serde(skip)]
    pub(crate) heads_error: Option<Error>,
    #[serde(skip)]
    pub(crate) heads: Option<Task<()>>,
    #[serde(skip)]
    pub(crate) asking: Asking,
    #[serde(skip)]
    pub(crate) reader: String,
    #[serde(skip)]
    pub(crate) reader_account: Option<u64>,
    #[serde(skip)]
    pub(crate) reading_reader: Option<Task<()>>,
    #[serde(skip)]
    pub(crate) voting: Voting,
    #[serde(skip)]
    pub(crate) traffic: traffic::Traffic,
    #[serde(skip)]
    pub(crate) storage: storage::Storage,
    #[serde(skip)]
    pub(crate) plots: HashMap<String, Bounds<Pixels>>,
    #[serde(skip)]
    pub(crate) here: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Pick {
    #[default]
    Network,
    Member(Vec<u8>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Screen {
    Nodes,
    Picked(Pick),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unheard {
    NotVoting,
    NoNetwork,
}

#[derive(Default)]
pub(crate) struct Asking {
    status: Read,
    network: Read,
}

#[derive(Clone, Copy, Default)]
enum Read {
    #[default]
    Idle,
    Pending,
    PendingAgain,
}

impl View for Nodes {
    const NAME: &'static str = "Nodes";
    const DESCRIPTION: &'static str = "The network this app talks to: its height and history, every member, with how far each validator's signature is from the tip, this node's storage and traffic, and the validators' vote.";
    const ICON: &'static str = "icons/server.svg";
    const TINT: Tint = Tint::Blue;
    const GROUP: &'static str = "Monitor";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Chain,
        Capability::Program,
        Capability::Op,
        Capability::Host,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(480.);

    fn attach(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        cx.follow::<Changes<Valset>>((), |view, head, cx| match head {
            Ok(_) => {
                view.read(cx);
                view.read_voices(cx);
            }
            Err(refusal) => cx.log_refused("valset's live heads", &refusal),
        })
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
        cx.follow::<Changes<Programs>>((), |view, head, cx| match head {
            Ok(_) => view.read_programs(cx),
            Err(refusal) => cx.log_refused("the programs role's live heads", &refusal),
        })
        .detach();
        self.watch_heads(cx);
        self.read(cx);
        self.read_status(cx);
        self.read_network(cx);
        self.read_traffic(cx);
        self.read_storage(true, cx);
    }
}

impl Render for Nodes {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        ui::render(self, window.touch(), cx)
    }
}

impl Nodes {
    pub(crate) fn read(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.nodes,
            |_, cx| queries::nodes(cx.host()),
            Self::read,
        );
    }

    pub(crate) fn read_status(&mut self, cx: &mut Context<Self>) {
        match std::mem::replace(&mut self.asking.status, Read::Pending) {
            Read::Idle => {}
            Read::Pending | Read::PendingAgain => {
                self.asking.status = Read::PendingAgain;
                return;
            }
        }
        let generation = self.generation;
        let ask = cx.host().ask::<ChainStatus>(());
        cx.land(ask, move |view, answer, cx| {
            if view.generation == generation {
                view.status_landed(answer, cx);
            }
        })
        .detach();
    }

    fn status_landed(&mut self, answer: Result<NodeStatus, Error>, cx: &mut Context<Self>) {
        let pending = std::mem::replace(&mut self.asking.status, Read::Idle);
        match answer {
            Err(refusal) if self.status.ready().is_some() => {
                cx.log_refused("the node's status", &refusal);
            }
            answer => {
                if self.status.arrived(answer) {
                    cx.notify();
                }
                if self.status.ready().is_some() {
                    self.read_health(cx);
                    self.pick_here(cx);
                }
            }
        }
        match pending {
            Read::PendingAgain => self.read_status(cx),
            Read::Idle | Read::Pending => {}
        }
    }

    pub(crate) fn read_network(&mut self, cx: &mut Context<Self>) {
        match std::mem::replace(&mut self.asking.network, Read::Pending) {
            Read::Idle => {}
            Read::Pending | Read::PendingAgain => {
                self.asking.network = Read::PendingAgain;
                return;
            }
        }
        let generation = self.generation;
        let ask = cx.host().ask::<ChainNetwork>(());
        cx.land(ask, move |view, answer, cx| {
            if view.generation != generation {
                return;
            }
            let pending = std::mem::replace(&mut view.asking.network, Read::Idle);
            let unserved = |refusal: &Error| refusal.code == methods::refusal::UNKNOWN_REQUEST;
            match answer {
                Err(refusal) if !unserved(&refusal) => {
                    cx.log_refused("the validators' votes", &refusal)
                }
                answer => {
                    let refused = answer.as_ref().err().cloned();
                    let unlogged = view.network.failed().is_none();
                    if let Some(refusal) = refused.filter(|_| unlogged) {
                        cx.log_refused("the validators' votes", &refusal);
                    }
                    if view.network.arrived(answer) {
                        cx.notify();
                    }
                }
            }
            match pending {
                Read::PendingAgain => view.read_network(cx),
                Read::Idle | Read::Pending => {}
            }
        })
        .detach();
    }

    pub(crate) fn pages(&self) -> Pages<Screen> {
        let mut pages = Pages::root(Screen::Nodes);
        if self.opened {
            pages.push(Screen::Picked(self.pick.clone()));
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
        }
        self.pick = pick;
        self.opened = true;
        cx.notify();
    }

    pub(crate) fn route_to(&mut self, route: &str, cx: &mut Context<Self>) {
        self.here = route == "here";
        self.pick_here(cx);
    }

    fn pick_here(&mut self, cx: &mut Context<Self>) {
        let here = self.status.ready().filter(|_| self.here);
        let Some(key) = here.map(|status| status.identity.clone()) else {
            return;
        };
        self.here = false;
        self.choose(Pick::Member(key), cx);
    }

    pub(crate) fn back(&mut self, cx: &mut Context<Self>) {
        match self.voting.confirming.is_some() {
            true => self.voting.confirming = None,
            false => self.close_page(),
        }
        cx.notify();
    }

    pub(crate) fn close_page(&mut self) {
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

    pub(crate) fn answering(&self) -> bool {
        self.status.ready().is_some() && self.heads_error.is_none()
    }

    pub(crate) fn heard(&self) -> Option<&NetworkStatus> {
        let this = self.status.ready().map(|status| status.identity.as_slice());
        self.network.ready().filter(|network| {
            network
                .members
                .iter()
                .any(|peer| this == Some(peer.key.as_slice()) && peer.signed.is_some())
        })
    }

    pub(crate) fn cells(&self, node: &Node) -> Row {
        self.heard()
            .map_or(row::BLANK, |network| row::synced(node, network))
    }

    pub(crate) fn is_this(&self, node: &Node) -> bool {
        self.status
            .ready()
            .is_some_and(|status| status.identity == node.key)
    }

    pub(crate) fn shows_a_member(&self) -> bool {
        matches!(self.pick, Pick::Member(_))
    }

    pub(crate) fn shows_this(&self) -> bool {
        let this = self.status.ready().map(|status| &status.identity);
        matches!(&self.pick, Pick::Member(key) if Some(key) == this)
    }

    pub(crate) fn scheduled_ahead(&self) -> Option<Vec<&programs_contract::Pending>> {
        let schedule = self.voting.scheduled.ready()?;
        let tip = self.status.ready().map_or(0, |status| status.height);
        let ahead = schedule.changes.iter().filter(|change| change.height > tip);
        Some(ahead.collect())
    }

    pub(crate) fn follow(&mut self, cx: &mut Context<Self>) {
        self.read_traffic(cx);
        self.read_storage(false, cx);
    }

    pub(crate) fn pick_moment(&mut self, picked: Option<u64>, cx: &mut Context<Self>) {
        let points = self
            .health
            .data
            .ready()
            .map(|window| window.points.as_slice());
        let height = picked.zip(points).and_then(|(picked, points)| {
            points
                .iter()
                .min_by_key(|point| point.height.abs_diff(picked))
                .map(|point| point.height)
        });
        if self.health.pointed == height {
            return;
        }
        self.health.pointed = height;
        if height.is_some() {
            self.health.selected = height;
        }
        cx.notify();
    }

    pub(crate) fn plotted(&mut self, plot: String, bounds: Bounds<Pixels>, cx: &mut Context<Self>) {
        let drawn_alike = self
            .plots
            .get(&plot)
            .is_some_and(|known| known.size == bounds.size && known.origin.x == bounds.origin.x);
        self.plots.insert(plot, bounds);
        if !drawn_alike {
            cx.notify();
        }
    }

    pub(crate) fn retry_status(&mut self, cx: &mut Context<Self>) {
        self.status = Loadable::Idle;
        self.watch_heads(cx);
        self.health.wanted = None;
        self.health.data = Loadable::Idle;
        self.read_status(cx);
        self.read_network(cx);
        self.follow(cx);
        cx.notify();
    }

    pub(crate) fn unheard(&self) -> Option<Unheard> {
        match &self.network {
            Loadable::Failed(_) => Some(Unheard::NoNetwork),
            network if network.ready().is_some() && self.heard().is_none() => {
                Some(Unheard::NotVoting)
            }
            _ => None,
        }
    }
}

export_view!(Nodes);

#[cfg(test)]
mod tests;
