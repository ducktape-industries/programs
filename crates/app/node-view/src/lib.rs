//! Nodes health, members and voting for the connected network.
use programs::Programs;
use serde::{Deserialize, Serialize};
use valset::Valset;
use view::methods;
use view::prelude::*;

mod health;
mod motions;
mod queries;
mod recent;
mod row;
mod storage;
mod table;
mod traffic;
mod ui;
mod voting;
mod watch;
mod words;

use queries::Node;
use recent::Recent;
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
    pub(crate) recent: Recent,
    pub(crate) open: Option<Vec<u8>>,
    #[serde(skip)]
    pub(crate) door: bool,
    #[serde(skip)]
    pub(crate) chain: Option<String>,
    #[serde(skip)]
    pub(crate) heads_error: Option<Error>,
    #[serde(skip)]
    pub(crate) heads: Option<Task<()>>,
    #[serde(skip)]
    pub(crate) last_block: Option<u64>,
    #[serde(skip)]
    pub(crate) width: f32,
    #[serde(skip)]
    pub(crate) rem: f32,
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
    pub(crate) section: Section,
    #[serde(skip)]
    pub(crate) traffic: traffic::Traffic,
    #[serde(skip)]
    pub(crate) storage: storage::Storage,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Section {
    #[default]
    Health,
    Network,
    Storage,
}

impl Section {
    pub(crate) const ALL: [Section; 3] = [Section::Health, Section::Network, Section::Storage];

    pub(crate) fn id(self) -> &'static str {
        match self {
            Section::Health => "nodes-section-health",
            Section::Network => "nodes-section-network",
            Section::Storage => "nodes-section-storage",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Section::Health => "Health",
            Section::Network => "Network",
            Section::Storage => "Storage",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Screen {
    Nodes,
    Node(Vec<u8>),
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
    blocks: bool,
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
    const DESCRIPTION: &'static str = "The network this app talks to: its height and epoch, every member, with how far each validator's signature is from the tip, and the validators' vote.";
    const ICON: &'static str = "icons/server.svg";
    const TINT: Tint = Tint::Blue;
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
        cx.follow::<Changes<Programs>>((), |view, head, cx| match head {
            Ok(_) => view.read_programs(cx),
            Err(refusal) => cx.log_refused("the programs role's live heads", &refusal),
        })
        .detach();
        self.watch_heads(cx);
        self.read(cx);
        self.read_status(cx);
        self.read_network(cx);
    }
}

impl Render for Nodes {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.width = window.viewport_size().width.into();
        self.rem = window.rem_size().into();
        if window.touch() {
            ui::phone::render(self, cx).into_any_element()
        } else {
            ui::render(self, cx).into_any_element()
        }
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
            Ok(status) => {
                self.status = Loadable::Ready(status);
                self.read_health(cx);
                self.pull(cx);
            }
            Err(refusal) => self.status = Loadable::Failed(refusal),
        }
        match pending {
            Read::PendingAgain => self.read_status(cx),
            Read::Idle | Read::Pending => {}
        }
        cx.notify();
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
            match answer {
                Ok(network) => view.network = Loadable::Ready(network),
                Err(refusal) if refusal.code == methods::refusal::UNKNOWN_REQUEST => {
                    if view.network.failed().is_none() {
                        cx.log_refused("the validators' votes", &refusal);
                    }
                    view.network = Loadable::Failed(refusal);
                }
                Err(refusal) => cx.log_refused("the validators' votes", &refusal),
            }
            match pending {
                Read::PendingAgain => view.read_network(cx),
                Read::Idle | Read::Pending => {}
            }
            cx.notify();
        })
        .detach();
    }

    fn pull(&mut self, cx: &mut Context<Self>) {
        let Some(head) = self.status.ready().map(|status| status.height) else {
            return;
        };
        if self.asking.blocks {
            return;
        }
        let Some(page) = self.recent.next(head) else {
            return;
        };
        self.asking.blocks = true;
        let generation = self.generation;
        let ask = cx.host().ask::<ChainBlocks>(page.clone());
        cx.land(ask, move |view, answer, cx| {
            if view.generation != generation {
                return;
            }
            view.asking.blocks = false;
            match answer {
                Ok(blocks) => {
                    view.recent.land(head, blocks);
                    let wanted = page.before.map_or(head, |before| before - 1);
                    if view.recent.led.contains_key(&wanted) {
                        view.pull(cx);
                    }
                }
                Err(refusal) => cx.log_refused("the recent blocks", &refusal),
            }
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn pages(&self) -> Pages<Screen> {
        let mut pages = Pages::root(Screen::Nodes);
        if let Some(key) = &self.open {
            pages.push(Screen::Node(key.clone()));
        }
        pages
    }

    pub(crate) fn back(&mut self, cx: &mut Context<Self>) {
        if self.voting.confirming.is_some() {
            self.voting.confirming = None;
        } else if self.door {
            self.door = false;
        } else {
            self.close_page();
        }
        cx.notify();
    }

    pub(crate) fn close_page(&mut self) {
        let Some(page) = self.open.take() else {
            return;
        };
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

    pub(crate) fn address_line(&self, node: &Node) -> String {
        let address = node.shown_address();
        match self.is_this(node) {
            true => format!("{address} · {}", words::THIS_NODE),
            false => address.to_owned(),
        }
    }

    pub(crate) fn scheduled_ahead(&self) -> Option<Vec<&programs::Pending>> {
        let schedule = self.voting.scheduled.ready()?;
        let tip = self.status.ready().map_or(0, |status| status.height);
        let ahead = schedule.changes.iter().filter(|change| change.height > tip);
        Some(ahead.collect())
    }

    pub(crate) fn pick_section(&mut self, section: Section, cx: &mut Context<Self>) {
        self.section = section;
        match section {
            Section::Health => {}
            Section::Network => self.read_traffic(cx),
            Section::Storage => self.read_storage(true, cx),
        }
        cx.notify();
    }

    pub(crate) fn follow_section(&mut self, cx: &mut Context<Self>) {
        match self.section {
            Section::Health => {}
            Section::Network => self.read_traffic(cx),
            Section::Storage => self.read_storage(false, cx),
        }
    }

    pub(crate) fn retry_status(&mut self, cx: &mut Context<Self>) {
        self.status = Loadable::Idle;
        self.watch_heads(cx);
        self.health.wanted = None;
        self.health.data = Loadable::Idle;
        self.read_status(cx);
        self.read_network(cx);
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

#[cfg(feature = "export")]
export_view!(Nodes);

#[cfg(test)]
mod tests;
