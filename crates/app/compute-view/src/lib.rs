//! Compute: every computer that takes the network's runs, how much of it the network uses now and went on
//! using, the runs it has and those that ended there, and the runs no computer took yet, each with who
//! asked and what it runs, re-read whenever compute writes.

#[macro_use(say)]
extern crate view as _;

use abi::open::Open;
use abi::role::halo::Share;
use halo_role::Which;
use serde::{Deserialize, Serialize};
use view::accounts::{Accounts, Holder, Principal, unnamed};
use view::block_clock::BlockClock;
use view::methods::{ChainHeads, Session};
use view::prelude::*;

use used::{InUse, Limits, Past, Uses};
use went::{Charts, Reach};

#[cfg(test)]
mod tests;
mod ui;
mod used;
mod went;
mod words;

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
    /// The run went on still as it was opened, so that it ended is news.
    #[serde(default)]
    saw_it_go_on: bool,
    #[serde(default)]
    reach: Reach,
    #[serde(skip)]
    charts: Charts,
    /// The newest time a figure may have been read at.
    #[serde(skip)]
    now: u64,
    #[serde(skip)]
    accounts: Accounts,
    #[serde(skip)]
    told: design::Told,
    #[serde(skip)]
    chain: String,
    /// The program that keeps the network's files, for the link to what a run kept.
    #[serde(default)]
    files: view::Seat,
    #[serde(default)]
    published: view::Published,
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
            saw_it_go_on: false,
            reach: Reach::default(),
            charts: Charts::default(),
            now: 0,
            accounts: Accounts::default(),
            told: design::Told::default(),
            chain: String::new(),
            files: view::Seat::default(),
            published: view::Published::default(),
            answers: design::Answers::default(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Board {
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
        for offer in &mut self.offers {
            let was = was.and_then(|was| was.offer(&offer.node));
            let said = was.and_then(|was| was.uses.as_ref());
            if let Some(uses) = &mut offer.uses {
                uses.timed(clock, said);
            }
        }
        let runs = self.offers.iter_mut();
        let runs = runs.flat_map(|offer| offer.running.iter_mut().chain(&mut offer.ended));
        for run in runs.chain(&mut self.queued) {
            run.timed(clock, was.and_then(|was| was.run(run.id)));
        }
    }

    pub fn run(&self, id: u64) -> Option<&Run> {
        let there = self.offers.iter().flat_map(Offer::runs);
        there.chain(&self.queued).find(|run| run.id == id)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Offer {
    pub node: String,
    pub labels: Vec<String>,
    pub reserved: bool,
    pub toolchains: Vec<String>,
    pub read: Vec<String>,
    pub connect: Option<Vec<u16>>,
    pub running: Vec<Run>,
    pub running_more: bool,
    /// The last runs that ended there, the newest first.
    pub ended: Vec<Run>,
    /// How much of the computer its owner lets the network use.
    pub limits: Limits,
    /// The most the network could use as the computer is set up, none of a kind its halo said nothing of.
    pub most: Limits,
    /// What the network uses of it, none before it said so.
    pub uses: Option<InUse>,
}

fn short(node: &str) -> &str {
    node.get(..8).unwrap_or(node)
}

impl Offer {
    pub fn short(&self) -> &str {
        short(&self.node)
    }

    pub fn runs(&self) -> impl Iterator<Item = &Run> {
        self.running.iter().chain(&self.ended)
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
    /// What it uses while it goes on, as its computer says it: known of a run on the board alone.
    pub uses: Uses,
    /// How it ended, of a run whose computer is known to have ended it.
    pub past: Option<Past>,
    pub what: What,
}

impl Run {
    /// When it was handed over, asked for or ended, by the clock. compute keeps a height, so a time once
    /// said stands: counted from a later tip it would only be further off.
    fn timed(&mut self, clock: &BlockClock, was: Option<&Run>) {
        let said = was.filter(|was| (was.placed, was.height) == (self.placed, self.height));
        let came = || match self.placed {
            Placed::Queued | Placed::Running => design::clock(clock.came(self.height)),
            Placed::Ended => at(clock, self.height),
        };
        self.since = said.map_or_else(came, |said| said.since.clone());
    }
}

/// When a block came, with its day where that is not today.
fn at(clock: &BlockClock, block: u64) -> String {
    design::moment(clock.came(block), clock.time)
}

impl InUse {
    fn timed(&mut self, clock: &BlockClock, was: Option<&InUse>) {
        let said = was.filter(|was| was.height == self.height);
        self.at = said.map_or_else(|| at(clock, self.height), |said| said.at.clone());
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct What {
    pub label: Option<String>,
    pub toolchain: Option<String>,
    pub command: Vec<String>,
    pub inputs: Vec<String>,
    pub env: Vec<String>,
    /// What its command reads of the network, where the run says so itself.
    pub reads: Option<compute_contract::reads::Stated>,
    pub kept: Option<String>,
    pub unread: Option<String>,
}

pub fn what_of(run: compute_contract::Run) -> What {
    let kept = Some(run.keep);
    match compute_contract::Body::read(&run.body) {
        Ok(compute_contract::Body { job, reads }) => What {
            label: job.label,
            toolchain: job.toolchain,
            command: job.command,
            inputs: job.inputs.into_iter().map(|input| input.path).collect(),
            env: job.env.into_keys().collect(),
            reads: reads.map(Into::into),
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
        what,
        ..Run::default()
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
    }
}

impl View for Compute {
    const NAME: &'static str = crate::sentences::compute.english();
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const ICON: &'static str = "icons/cpu.svg";
    const TINT: Tint = Tint::Green;
    const GROUP: &'static str = crate::sentences::monitor.english();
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
        cx.follow_seat(self, files_trait::NAME, |view| &mut view.files, |_, _| {});
        cx.follow_publisher(self, |view| &mut view.published);
        cx.follow::<ChainHeads>((), |view, head, cx| match head {
            Ok(head) => view.time_is(head.time, cx),
            Err(refused) => cx.log_refused("the chain's heads", &refused),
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
        self.read_went(cx);
        if is_gone | self.is_short() {
            cx.notify();
        }
    }

    /// A run whose end is known has nothing more to say.
    fn reread_run(&mut self, cx: &mut Context<Self>) {
        let was = self.run.ready().filter(|run| run.past.is_none());
        let Some(was) = was.cloned() else {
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
        let run = self.run.ready().filter(|_| self.saw_it_go_on)?;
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
        self.read_went(cx);
        cx.notify();
    }

    fn open_run(&mut self, id: u64, cx: &mut Context<Self>) {
        let run = self.board.ready().and_then(|board| board.run(id));
        self.saw_it_go_on = run.is_some_and(|run| run.placed != Placed::Ended);
        let run = run.cloned().map_or(Loadable::Idle, Loadable::Ready);
        self.run = Reread::default();
        *self.run = run;
        cx.notify();
        self.reread_run(cx);
    }

    fn back(&mut self, cx: &mut Context<Self>) {
        match self.run.ready() {
            Some(_) => self.run = Reread::default(),
            None => {
                self.node = None;
                self.read_went(cx);
            }
        }
        cx.notify();
    }

    /// What an account goes by, empty while its name is read.
    fn who(&self, account: Option<u64>) -> String {
        let account = account.map(Principal::Account);
        account.map_or_else(
            || say!(no_account).to_owned(),
            |account| self.accounts.names().member(&account),
        )
    }

    fn who_aloud(&self, account: Option<u64>) -> String {
        let name = self.who(account);
        match account.filter(|_| name.is_empty()) {
            Some(account) => unnamed(&Principal::Account(account)),
            None => name,
        }
    }

    /// What a computer goes by, empty while its name is read.
    fn called(&self, node: &str) -> String {
        let key = abi::unhex(node).unwrap_or_default();
        let is_refused = self.accounts.refused().is_some();
        let name = match self.accounts.names().holder(&key) {
            Holder::Account(account) => self.who(Some(account)),
            Holder::Coming => String::new(),
            Holder::Nobody => say!(node_offer, offer = short(node)),
        };
        match name.is_empty() & is_refused {
            true => say!(node_offer, offer = short(node)),
            false => name,
        }
    }

    fn called_aloud(&self, node: &str) -> String {
        let name = self.called(node);
        match name.is_empty() {
            true => say!(node_offer, offer = short(node)),
            false => name,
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
        return read_ended(host, was).await;
    };
    let mut run = standing(state);
    run.timed(&BlockClock::read(&host).await?, Some(&was));
    Ok(run)
}

/// A run that `was` still going on and compute holds no more: how it ended, where its computer has it
/// among the last, and what it was asked to do, which nobody keeps of a run that ended.
async fn read_ended(host: Host, was: Run) -> Result<Run, Error> {
    let node = was.node.as_deref().and_then(abi::unhex);
    let past = match node {
        Some(node) => {
            host.query(compute_contract::ask::EndedRuns { node })
                .await?
        }
        None => Vec::new(),
    };
    let mut past = past.iter().filter_map(|ended| ended.read());
    let Some(ended) = past.find(|ended| ended.id == was.id) else {
        return Ok(Run {
            placed: Placed::Ended,
            since: String::new(),
            ..was
        });
    };
    let node = was.node.clone().unwrap_or_default();
    let mut run = Run {
        requester: was.requester.clone(),
        what: was.what.clone(),
        ..used::ended(&node, ended)
    };
    run.timed(&BlockClock::read(&host).await?, Some(&was));
    Ok(run)
}

async fn read_offer(
    host: &Host,
    (node, offer): (Vec<u8>, compute_contract::Offer),
) -> Result<Offer, Error> {
    let handed = host.query(compute_contract::ask::Handed {
        node: node.clone(),
        page: first(u64::from(abi::role::halo::MAX_PAGE)),
    });
    let terms = host.query(compute_contract::ask::Terms { node: node.clone() });
    let uses = host.query(compute_contract::ask::Uses {
        node: Some(node.clone()),
        page: first(1),
    });
    let ended = host.query(compute_contract::ask::EndedRuns { node: node.clone() });
    let lent = host.query(halo_role::ask::Computers {
        which: Which::Keys(vec![node.clone()]),
        after: None,
        limit: None,
    });
    let (handed, terms, uses, ended, lent) = futures::try_join!(handed, terms, uses, ended, lent)?;
    let key = abi::hex(&node);
    let running_more = handed.next.is_some();
    let mut running: Vec<Run> = handed.items.into_iter().map(running).collect();
    let told = uses.items.first().and_then(|told| told.read());
    if let Some(told) = &told {
        used::given(told, &mut running);
    }
    let ended = ended.iter().filter_map(|ended| ended.read());
    let ended = ended.map(|ended| used::ended(&key, ended)).collect();
    let (computers, _) = lent;
    let computer = computers.first().and_then(Open::read);
    let lent = computer.and_then(|computer| computer.lent.read());
    let (share, most) = lent.map_or((None, None), |lent| (lent.share.read(), lent.most));
    let limits = |share: Option<Share>| share.map(Limits::from).unwrap_or_default();
    Ok(Offer {
        labels: terms.labels,
        reserved: terms.reserved,
        toolchains: offer.toolchains.into_iter().map(|(name, _)| name).collect(),
        read: offer.read,
        connect: offer.connect,
        running,
        running_more,
        ended,
        limits: limits(share),
        most: limits(most.and_then(|most| most.read())).in_whole_gigabytes(),
        uses: told.as_ref().map(InUse::from),
        node: key,
    })
}

async fn read_board(host: Host, shown: u64, was: Option<Board>) -> Result<Board, Error> {
    let offers = host.query(compute_contract::ask::Offers { page: first(shown) });
    let waiting = host.query(compute_contract::ask::Queued { page: first(PAGE) });
    let (offers, waiting) = futures::try_join!(offers, waiting)?;
    let more = offers.next.is_some();
    let offers = offers
        .items
        .into_iter()
        .map(|offer| read_offer(&host, offer));
    let mut board = Board {
        asked: shown,
        offers: futures::future::try_join_all(offers).await?,
        more,
        queued_more: waiting.next.is_some(),
        queued: waiting.items.into_iter().map(queued).collect(),
    };
    board.timed(&BlockClock::read(&host).await?, was.as_ref());
    Ok(board)
}

view::sentences!();
