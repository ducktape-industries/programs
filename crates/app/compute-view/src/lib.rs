//! Compute: every node's offer of confined runs, the runs each node runs now and the runs no node
//! claimed yet, each with who asked and what it runs, re-read whenever compute writes.

use serde::{Deserialize, Serialize};
use view::accounts::Accounts;
use view::prelude::*;

#[cfg(test)]
mod tests;
mod ui;

pub const PAGE: u64 = 20;

#[derive(Serialize, Deserialize)]
pub struct Compute {
    board: Reread<Board>,
    shown: u64,
    #[serde(default)]
    place: Place,
    #[serde(skip)]
    accounts: Accounts,
    #[serde(skip)]
    told: design::Told,
}

/// The page shown, each with the one its Back leads to.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
enum Place {
    #[default]
    Home,
    Node(String),
    Run {
        id: u64,
        from: Option<String>,
    },
}

impl Place {
    fn node(&self) -> Option<&String> {
        match self {
            Place::Home => None,
            Place::Node(node) => Some(node),
            Place::Run { from, .. } => from.as_ref(),
        }
    }

    fn run(&self) -> Option<u64> {
        match self {
            Place::Run { id, .. } => Some(*id),
            Place::Home | Place::Node(_) => None,
        }
    }

    fn parent(&self) -> Place {
        match self {
            Place::Run { from, .. } => from.clone().map_or(Place::Home, Place::Node),
            Place::Home | Place::Node(_) => Place::Home,
        }
    }

    /// The place while `board` stands. A run on neither list is not drawn, but it may be on its way
    /// from the queue to a node, so only a node that offers no more is forgotten (`remembered`).
    fn on(&self, board: &Board) -> Place {
        match self.run() {
            Some(id) if board.run(id).is_none() => self.parent(),
            _ => self.clone(),
        }
    }

    fn remembered(&self, board: &Board) -> Place {
        let node = self.node().filter(|node| board.offer(node).is_some());
        let node = node.cloned();
        match self.run() {
            Some(id) => Place::Run { id, from: node },
            None => node.map_or(Place::Home, Place::Node),
        }
    }
}

impl Default for Compute {
    fn default() -> Self {
        Compute {
            board: Reread::default(),
            shown: PAGE,
            place: Place::Home,
            accounts: Accounts::default(),
            told: design::Told::default(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Board {
    pub height: u64,
    pub offers: Vec<Offer>,
    pub more: bool,
    pub queued: Vec<Run>,
    pub queued_more: bool,
}

impl Board {
    pub fn offer(&self, node: &str) -> Option<&Offer> {
        self.offers.iter().find(|offer| offer.node == node)
    }

    pub fn run(&self, id: u64) -> Option<&Run> {
        let running = self.offers.iter().flat_map(|offer| &offer.running);
        running.chain(&self.queued).find(|run| run.id == id)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Offer {
    pub node: String,
    pub labels: Vec<String>,
    pub reserved: bool,
    pub toolchains: Vec<String>,
    pub read: Vec<String>,
    pub connect: Option<Vec<u16>>,
    pub running: Vec<Run>,
    pub running_more: bool,
}

impl Offer {
    pub fn short(&self) -> &str {
        self.node.get(..8).unwrap_or(&self.node)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Placed {
    #[default]
    Queued,
    Running,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Run {
    pub id: u64,
    pub account: Option<u64>,
    pub requester: String,
    pub placed: Placed,
    pub since: u64,
    pub node: Option<String>,
    pub what: What,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct What {
    pub label: Option<String>,
    pub toolchain: Option<String>,
    pub command: Vec<String>,
    pub inputs: Vec<String>,
    pub env: Vec<String>,
    pub kept: Option<String>,
    pub unread: Option<String>,
}

pub fn what_of(run: compute_contract::Run) -> What {
    let kept = Some(run.keep);
    match compute_contract::Body::read(&run.body) {
        Ok(body) => What {
            label: body.label,
            toolchain: body.toolchain,
            command: body.command,
            inputs: body.inputs.into_iter().map(|input| input.path).collect(),
            env: body.env.into_keys().collect(),
            kept,
            unread: None,
        },
        Err(why) => What {
            kept,
            unread: Some(why),
            ..What::default()
        },
    }
}

pub fn run_of(id: u64, requester: String, ask: &[u8], placed: Placed, since: u64) -> Run {
    let (account, what) = match abi::decode::<compute_contract::Run>(ask) {
        Ok(run) => (Some(run.account), what_of(run)),
        Err(fault) => {
            let what = What {
                unread: Some(fault.sentence),
                ..What::default()
            };
            (None, what)
        }
    };
    Run {
        id,
        account,
        requester,
        placed,
        since,
        node: None,
        what,
    }
}

impl View for Compute {
    const NAME: &'static str = "Compute";
    const DESCRIPTION: &'static str = "Each node's offer of confined runs, the runs each node runs now and the runs no node claimed yet, with what each runs and who asked.";
    const ICON: &'static str = "icons/cpu.svg";
    const TINT: Tint = Tint::Green;
    const GROUP: &'static str = "Monitor";
    const CAPABILITIES: &'static [Capability] =
        &[Capability::Host, Capability::Link, Capability::Program];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(320.);

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.accounts = Accounts::follow(cx, |view| &mut view.accounts);
        self.reread(cx);
    }
}

export_view!(Compute);

impl Compute {
    fn reread(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.board,
            |view, cx| read_board(cx.host(), view.shown),
            Self::reread,
            Self::board_landed,
        );
    }

    fn board_landed(&mut self, cx: &mut Context<Self>) {
        if let Some(board) = self.board.ready() {
            self.go(self.place.remembered(board), cx);
        }
    }

    fn place(&self) -> Place {
        let board = self.board.ready();
        board.map_or_else(|| self.place.clone(), |board| self.place.on(board))
    }

    fn gone(&self) -> Option<u64> {
        let (board, id) = (self.board.ready()?, self.place.run()?);
        board.run(id).is_none().then_some(id)
    }

    fn show_more(&mut self, cx: &mut Context<Self>) {
        self.shown += PAGE;
        cx.notify();
        self.reread(cx);
    }

    fn go(&mut self, place: Place, cx: &mut Context<Self>) {
        if self.place != place {
            self.place = place;
            cx.notify();
        }
    }

    fn open_run(&mut self, id: u64, cx: &mut Context<Self>) {
        let from = self.place().node().cloned();
        self.go(Place::Run { id, from }, cx);
    }

    fn back(&mut self, cx: &mut Context<Self>) {
        self.go(self.place().parent(), cx);
    }

    fn who(&self, account: Option<u64>) -> String {
        let Some(account) = account else {
            return "no account".to_owned();
        };
        let number = format!("account {account}");
        match self.accounts.faces().name(account) {
            Some(name) => format!("{name} · {number}"),
            None => number,
        }
    }
}

fn first(limit: u64) -> compute_contract::PageRequest {
    compute_contract::PageRequest {
        after: None,
        limit: Some(limit),
    }
}

async fn read_board(host: Host, shown: u64) -> Result<Board, Error> {
    let offers = host
        .query(compute_contract::ask::Offers { page: first(shown) })
        .await?;
    let mut board = Board {
        height: offers.height,
        more: offers.next.is_some(),
        ..Board::default()
    };
    for (node, offer) in offers.items {
        let page = first(u64::from(abi::role::halo::MAX_PAGE));
        let asked = compute_contract::ask::Handed {
            node: node.clone(),
            page,
        };
        let pending = host.query(asked).await?;
        let terms = host
            .query(compute_contract::ask::Terms { node: node.clone() })
            .await?;
        let key = abi::hex(&node);
        let running = (pending.items.iter())
            .map(|row| {
                let requester = row.requester.to_string();
                let run = run_of(row.id, requester, &row.ask, Placed::Running, row.assigned);
                Run {
                    node: Some(key.clone()),
                    ..run
                }
            })
            .collect();
        board.offers.push(Offer {
            node: key,
            labels: terms.labels,
            reserved: terms.reserved,
            toolchains: offer.toolchains.into_iter().map(|(name, _)| name).collect(),
            read: offer.read,
            connect: offer.connect,
            running,
            running_more: pending.next.is_some(),
        });
    }
    let queued = host
        .query(compute_contract::ask::Queued { page: first(PAGE) })
        .await?;
    board.queued_more = queued.next.is_some();
    board.queued = (queued.items.iter())
        .map(|queued| {
            let requester = queued.requester.to_string();
            run_of(
                queued.id,
                requester,
                &queued.ask,
                Placed::Queued,
                queued.made,
            )
        })
        .collect();
    Ok(board)
}
