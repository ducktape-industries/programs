//! Compute: every node's offer of confined runs, the runs each node runs now and the runs no node
//! claimed yet, each with who asked and what it runs, re-read whenever compute writes.

use serde::{Deserialize, Serialize};
use view::accounts::Accounts;
use view::block_clock::BlockClock;
use view::methods::Session;
use view::prelude::*;

#[cfg(test)]
mod tests;
mod ui;

pub const PAGE: u64 = 20;

#[derive(Serialize, Deserialize)]
pub struct Compute {
    board: Reread<Board>,
    shown: u64,
    /// The node whose page is open.
    #[serde(default)]
    node: Option<String>,
    /// The run that was opened, from the press on: compute is asked for it by itself.
    #[serde(default)]
    run: Reread<Run>,
    #[serde(skip)]
    accounts: Accounts,
    #[serde(skip)]
    told: design::Told,
    #[serde(skip)]
    chain: String,
    #[serde(skip)]
    answers: design::Answers,
}

impl Default for Compute {
    fn default() -> Self {
        Compute {
            board: Reread::default(),
            shown: PAGE,
            node: None,
            run: Reread::default(),
            accounts: Accounts::default(),
            told: design::Told::default(),
            chain: String::new(),
            answers: design::Answers::default(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Board {
    pub height: u64,
    pub asked: u64,
    pub offers: Vec<Offer>,
    pub more: bool,
    pub queued: Vec<Run>,
    pub queued_more: bool,
}

impl Board {
    pub fn offer(&self, node: &str) -> Option<&Offer> {
        self.offers.iter().find(|offer| offer.node == node)
    }

    fn timed(&mut self, clock: &BlockClock, was: Option<&Board>) {
        let running = self.offers.iter_mut().flat_map(|offer| &mut offer.running);
        for run in running.chain(&mut self.queued) {
            run.timed(clock, was.and_then(|was| was.run(run.id)));
        }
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
    Ended,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Run {
    pub id: u64,
    pub account: Option<u64>,
    pub requester: String,
    pub placed: Placed,
    pub height: u64,
    pub since: String,
    pub node: Option<String>,
    pub what: What,
}

impl Run {
    /// When it was handed over or asked for, by the clock. compute keeps a height, so a time once said
    /// stands: counted from a later tip it would only be further off.
    fn timed(&mut self, clock: &BlockClock, was: Option<&Run>) {
        let said = was.filter(|was| (was.placed, was.height) == (self.placed, self.height));
        self.since = said.map_or_else(
            || design::clock(clock.came(self.height)),
            |said| said.since.clone(),
        );
    }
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

pub fn run_of(id: u64, requester: String, ask: &[u8], placed: Placed, height: u64) -> Run {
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
        height,
        since: String::new(),
        node: None,
        what,
    }
}

fn queued(run: compute_contract::Queued) -> Run {
    let requester = run.requester.to_string();
    run_of(run.id, requester, &run.ask, Placed::Queued, run.made)
}

fn handed(node: &[u8], run: Run) -> Run {
    Run {
        node: Some(abi::hex(node)),
        ..run
    }
}

fn running(call: compute_contract::Call) -> Run {
    let requester = call.requester.to_string();
    let run = run_of(
        call.id,
        requester,
        &call.ask,
        Placed::Running,
        call.assigned,
    );
    handed(&call.node, run)
}

/// A run compute still holds, as it stands there.
fn standing(state: compute_contract::State) -> Run {
    use compute_contract::State;
    match state {
        State::Queued(run) => queued(run),
        State::Handed { call, .. } => running(call),
        State::Assigned { row, .. } => {
            let requester = row.requester.to_string();
            let run = run_of(row.id, requester, &row.ask, Placed::Running, row.assigned);
            handed(&row.node, run)
        }
    }
}

impl View for Compute {
    const NAME: &'static str = "Compute";
    const DESCRIPTION: &'static str = "Each node's offer of confined runs, the runs each node runs now and the runs no node claimed yet, with what each runs and who asked.";
    const ICON: &'static str = "icons/cpu.svg";
    const TINT: Tint = Tint::Green;
    const GROUP: &'static str = "Monitor";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Chain,
        Capability::Clipboard,
        Capability::Host,
        Capability::Link,
        Capability::Program,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(320.);

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.accounts = Accounts::follow(cx, |view| &mut view.accounts);
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => view.seated(session, cx),
            Err(refusal) => cx.log_refused("the session", &refusal),
        })
        .detach();
        self.reread(cx);
        self.reread_run(cx);
    }
}

export_view!(Compute);

impl Compute {
    fn seated(&mut self, session: Session, cx: &mut Context<Self>) {
        if self.chain != session.chain_id {
            self.chain = session.chain_id;
            cx.notify();
        }
    }

    fn reread(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.board,
            |view, cx| {
                let was = view.board.ready().cloned();
                read_board(cx.host(), view.shown, was)
            },
            Self::reread,
            Self::board_landed,
        );
    }

    fn board_landed(&mut self, cx: &mut Context<Self>) {
        let open = self.node.as_ref().zip(self.board.ready());
        let is_gone = open.is_some_and(|(node, board)| board.offer(node).is_none());
        if is_gone {
            self.node = None;
        }
        if is_gone | self.is_short() {
            cx.notify();
        }
    }

    fn reread_run(&mut self, cx: &mut Context<Self>) {
        let Some(was) = self.run.ready().cloned() else {
            return;
        };
        cx.reread(
            self,
            |view| &mut view.run,
            |_, cx| read_run(cx.host(), was),
            Self::reread_run,
        );
    }

    fn ended(&self) -> Option<u64> {
        let run = self.run.ready()?;
        (run.placed == Placed::Ended).then_some(run.id)
    }

    fn is_short(&self) -> bool {
        let board = self.board.ready();
        board.is_some_and(|board| board.asked < self.shown)
    }

    fn reads_more(&self) -> bool {
        self.is_short() & matches!(&*self.board, Loadable::Reloading(..))
    }

    fn show_more(&mut self, cx: &mut Context<Self>) {
        if !self.is_short() {
            self.shown += PAGE;
        }
        cx.notify();
        self.reread(cx);
    }

    fn open_node(&mut self, node: String, cx: &mut Context<Self>) {
        self.node = Some(node);
        self.run = Reread::default();
        cx.notify();
    }

    fn open_run(&mut self, id: u64, cx: &mut Context<Self>) {
        let run = self.board.ready().and_then(|board| board.run(id));
        let run = run.cloned().map_or(Loadable::Idle, Loadable::Ready);
        self.run = Reread::default();
        *self.run = run;
        cx.notify();
        self.reread_run(cx);
    }

    fn back(&mut self, cx: &mut Context<Self>) {
        match self.run.ready() {
            Some(_) => self.run = Reread::default(),
            None => self.node = None,
        }
        cx.notify();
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

async fn read_run(host: Host, was: Run) -> Result<Run, Error> {
    let state = host.query(compute_contract::ask::Run { id: was.id });
    let Some(state) = state.await? else {
        let placed = Placed::Ended;
        return Ok(Run { placed, ..was });
    };
    let mut run = standing(state);
    run.timed(&BlockClock::read(&host).await?, Some(&was));
    Ok(run)
}

async fn read_board(host: Host, shown: u64, was: Option<Board>) -> Result<Board, Error> {
    let offers = host
        .query(compute_contract::ask::Offers { page: first(shown) })
        .await?;
    let mut board = Board {
        height: offers.height,
        asked: shown,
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
        let running_more = pending.next.is_some();
        board.offers.push(Offer {
            node: key,
            labels: terms.labels,
            reserved: terms.reserved,
            toolchains: offer.toolchains.into_iter().map(|(name, _)| name).collect(),
            read: offer.read,
            connect: offer.connect,
            running: pending.items.into_iter().map(running).collect(),
            running_more,
        });
    }
    let waiting = host
        .query(compute_contract::ask::Queued { page: first(PAGE) })
        .await?;
    board.queued_more = waiting.next.is_some();
    board.queued = waiting.items.into_iter().map(queued).collect();
    board.timed(&BlockClock::read(&host).await?, was.as_ref());
    Ok(board)
}
