//! The compute extension's chain side: a node's owner offers confined runs; compute hands each run to
//! the node with most places free whose offer and slot's terms take it, else queues it by kind till
//! a place frees and its account's turn comes; its node's beats, kept files and end answer it; Lost hands it again.
mod by_trait;
mod figures;
mod inputs;
mod may_read;
mod migrate;
mod outputs;
mod parts;
#[cfg(test)]
mod tests;
mod upgrade;
mod used;
mod waiting;
pub mod workload;

use ::program::kernel::error_from;
use ::program::requires::{Halo, OnAComputer, Requires, WorksFor};
use ::program::schema::{Table, joined};
use ::program::tools::Tools;
use ::program::{
    Awaiting, BlobId, Ctx, Error, ExecCtx, MessageId, Program, ProgramId, QueryCtx, invalid,
    not_found, unauthorized, wrong_state,
};
use abi::role::halo::{Capability, MAX_PAGE, Opened, Placement};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use contract::*;
use halo_queue::{Given, claimed_owner};
use identity_role::{self as identity, AccountNumber, AsksAccount as _};
pub use parts::{PARTS_IN, PartsIn};
use serde_json::json;
use std::collections::BTreeMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use store::{Indexed, Item, Map, Set, ends};
use subscriptions_trait::{Announced, Went};
pub use used::{Going, Pace, USES, Use};
use waiting::waiting_line;
use workload::Workload;

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct OwnersOffer {
    pub owner: AccountNumber,
    pub offer: Offer,
}

pub const OFFERS: Map<Vec<u8>, OwnersOffer> = Map::new("offers/");
pub const WITHDRAWN: Map<Vec<u8>, u64> = Map::new("withdrawn/");
pub const TAKES_SINCE: Item<u64> = Item::new("takes-since");
pub const OFFERING: Set<(String, Vec<u8>)> = Set::new("offering/");
pub const OFFERING_NOTED: Indexed = Indexed::new("offering-noted");
pub const AT_ONCE_SAID: Map<Vec<u8>, OwnersAtOnce> = Map::new("at_once/");
pub const KEPT_FOR_FIRST: Map<Vec<u8>, OwnersAtOnce> = Map::new("kept_for_first/");
pub const WAITING: Set<(Vec<u8>, u64)> = Set::new("waiting/");
pub const FIRST: Set<(Vec<u8>, u64)> = Set::new("first/");
pub const AHEAD: Set<(Vec<u8>, u64)> = Set::new("ahead/");
pub const LAST: Set<(Vec<u8>, u64)> = Set::new("last/");
pub const ROOMS: Set<(u64, Vec<u8>)> = Set::new("rooms/");
pub const ROOM_OF: Map<Vec<u8>, u64> = Map::new("room_of/");
pub const STOPS: Set<(Vec<u8>, u64, u64)> = Set::new("stops/");
pub const DISKS: Map<Vec<u8>, Disk> = Map::new("disks/");
/// How a run ended, from its node's word of it until the run closes and compute announces it.
pub const SAID_ENDED: Map<u64, (Outcome, String)> = Map::new("said_ended/");

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct OwnersAtOnce {
    pub owner: AccountNumber,
    pub runs: u32,
}

const RUN: &str = "run";

pub struct Compute;

const OWN: &[Table] = &[
    OFFERS.table(),
    WITHDRAWN.table(),
    TAKES_SINCE.table(),
    OFFERING.table(),
    OFFERING_NOTED.table(),
    migrate::OFFERED.table(),
    migrate::UNREPORTED.table(),
    AT_ONCE_SAID.table(),
    KEPT_FOR_FIRST.table(),
    WAITING.table(),
    ROOMS.table(),
    ROOM_OF.table(),
    AHEAD.table(),
    FIRST.table(),
    LAST.table(),
    migrate::CHECK_OF.table(),
    migrate::RUN_OF.table(),
    migrate::UNCLAIMED.table(),
    SAID_ENDED.table(),
    PARTS_IN.table(),
    migrate::STOPPING.table(),
    STOPS.table(),
    DISKS.table(),
    USES.table(),
    used::ENDED_RUNS.table(),
    used::HANDED_AT.table(),
    outputs::FOLDERS.table(),
    outputs::LOOKED_AT.table(),
    waiting::JOINED.table(),
    waiting::BY_TIME.table(),
    may_read::EVERYONES.table(),
    may_read::ACCOUNTS.table(),
];

impl Program for Compute {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);

    const REQUIRES: Requires = Requires {
        programs: &[],
        roles: &[files_trait::NAME],
        halo: Some(Halo {
            grants: &[Capability::Process, Capability::Submit],
            targets: &["blobs"],
            optional: &[Capability::Upload],
        }),
    };

    const IMPLEMENTS: Option<::program::implements::Implements> = Some(
        ::program::implements!(Compute: runner_trait, pending_trait, placed_trait, figures_trait),
    );
    const ASKS: ::program::implements::Traits = ::program::asks!();
    const LANDS_AFTER: &'static [&'static str] = &["halo"];

    const ON_A_COMPUTER: Option<OnAComputer> = Some(OnAComputer {
        title: "Compute",
        says: "The workspace's projects are built and tested here, each kept apart from the rest of the computer. One that asks for a toolchain goes to a computer that offers it.",
        works_for: WorksFor::Named,
    });

    const TABLES: &'static [Table] = &joined::<
        { OWN.len() + halo_queue::TABLES.len() + moves::TABLES.len() },
    >(&[OWN, halo_queue::TABLES, moves::TABLES]);
    const WALKS: &'static [&'static str] =
        &moves::names::<{ crate::upgrade::MOVES.len() }>(crate::upgrade::MOVES);

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn reply(_: &ExecCtx, _: &MessageId, _: &::program::Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        match query {
            Query::Offer { node } => Ok(Reply::Offer(
                Taker::of(ctx, &node)?.map(|taker| taker.offer),
            )),
            Query::Offers { page } => {
                let limit = page.limit().min(u64::from(MAX_PAGE)) as u32;
                let (placed, next) = halo_queue::slots(ctx, page.after, limit)?;
                let mut items = Vec::with_capacity(placed.len());
                for slot in placed {
                    let node = slot.placement.node.clone();
                    if let Some(taker) = Taker::there(ctx, slot)? {
                        items.push((node, taker.offer));
                    }
                }
                Ok(Reply::Offers(PageResponse {
                    height: ctx.env().height,
                    items,
                    next,
                }))
            }
            Query::Run { id } => Ok(Reply::Run(state(ctx, id)?)),
            Query::Queued { page } => Ok(Reply::Queued(halo_queue::queued(ctx, &page)?)),
            Query::Terms { node } => Ok(Reply::Terms(halo_queue::terms_on(ctx, &node)?)),
            Query::Handed { node, page } => {
                Ok(Reply::Handed(halo_queue::pending_calls(ctx, &node, &page)?))
            }
            Query::AtOnce { node } => Ok(Reply::AtOnce(at_once(ctx, &node)?)),
            Query::KeptForFirst { node } => Ok(Reply::KeptForFirst(kept_for_first(ctx, &node)?)),
            Query::Glances { node, page } => {
                Ok(Reply::Glances(glances(ctx, node.as_deref(), &page)?))
            }
            Query::HowManyWait => Ok(Reply::HowManyWait(halo_queue::how_many_wait(ctx)?)),
            Query::LongestWaits => Ok(Reply::LongestWaits(waiting::longest_waits(ctx)?)),
            Query::MayRead { page } => Ok(Reply::MayRead(may_read::answered(ctx, &page)?)),
            Query::RunReads { id } => Ok(Reply::RunReads(run_reads(ctx, id)?)),
            Query::Disks { page } => {
                let page = page.bounded(u64::from(MAX_PAGE));
                Ok(Reply::Disks(DISKS.range(ctx, &page)?.map(|(_, disk)| disk)))
            }
            Query::Uses { node, page } => {
                let page = page.bounded(u64::from(MAX_PAGE));
                Ok(Reply::Uses(used::uses(ctx, node, &page)?))
            }
            Query::EndedRuns { node } => {
                let ended = used::ENDED_RUNS.get(ctx, &node)?;
                Ok(Reply::EndedRuns(ended.unwrap_or_default()))
            }
            Query::LinkEnds(ask) => Ok(Reply::LinkEnds(::store::ends::answer(ctx, ask, |path| {
                run_ends(ctx, path)
            })?)),
        }
    }

    fn init(ctx: &ExecCtx, _params: &[u8]) -> Result<(), Error> {
        moves::founded(ctx, crate::upgrade::MOVES);
        may_read::EVERYONES.put(ctx, &None);
        Ok(())
    }

    fn upgraded(upgrade: ::program::Upgrade) -> Result<(), Error> {
        let ctx = upgrade.ctx();
        moves::upgraded(ctx, crate::upgrade::MOVES, upgrade.from)?;
        halo_queue::counts_anew(ctx);
        moves::land(ctx, &[], &Op::CarryOn, crate::upgrade::carry_on)
    }
}

impl Awaiting for Compute {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        halo_queue::signed_by_an_account_or_node(&ctx)?;
        let named = runs_named(&op);
        acting(&ctx, named, executed(&ctx, op)).await
    }
}

/// Does `work`, which may end the runs `named`, and hands the places they left to those that wait.
async fn acting(
    ctx: &Ctx,
    named: Vec<u64>,
    work: impl Future<Output = Result<(), Error>>,
) -> Result<(), Error> {
    let mut held = Vec::new();
    for id in named {
        halo_queue::untimed(ctx, id).await?;
        if let Some(call) = halo_queue::call_of(ctx, id)? {
            held.push((id, call.node));
        }
    }
    work.await?;
    freed(ctx, held).await
}

const ASKED_AS_BEFORE: &str = "a check's run is asked for by the runner trait: the program that asks here is from before that, and has to be updated";

async fn executed(ctx: &Ctx, op: Op) -> Result<(), Error> {
    let expiring = |id| Op::Expire { id };
    match op {
        Op::Offer { node, offer } => {
            let offering = offer.is_some();
            offered(ctx, node.clone(), offer).await?;
            match offering {
                true => fill(ctx, &node).await,
                false => seat(ctx, &node),
            }
        }
        Op::Run {
            body,
            want,
            every,
            keep,
            deliver,
            wait,
            unclaimed,
        } => {
            asked_by_a_program(ctx)?;
            let run = Run {
                account: asker(ctx)?,
                body,
                want,
                every,
                keep,
            };
            let delivery = Delivery::Events { deliver };
            asked(ctx, run, delivery, wait, unclaimed).await
        }
        #[allow(deprecated)]
        Op::Check(_) => Err(invalid(ASKED_AS_BEFORE)),
        Op::Cancel { id } => cancel(ctx, id).await,
        Op::Events(events) => {
            for event in &events {
                refused(ctx, event)?;
            }
            halo_queue::events_saying(ctx, events, expiring, last_word).await
        }
        Op::KeptPart {
            id,
            assigned,
            files,
        } => parts::keep(ctx, id, assigned, files).await,
        Op::KeptFiles { id, events, kept } => keep(ctx, id, events, kept, expiring).await,
        Op::End { id, events, end } => {
            halo_queue::end_saying(ctx, id, events, end, last_word).await
        }
        Op::Expire { id } => expired(ctx, id),
        Op::Requeue { id, why } => requeue(ctx, id, why).await,
        Op::Lost { node, limit } => lost(ctx, node, limit).await,
        #[allow(deprecated)]
        Op::Hear => Ok(()),
        Op::CarryOn => crate::upgrade::carried_on(ctx).await,
        Op::AtOnce { node, runs } => {
            say_how_many(ctx, AT_ONCE_SAID, &node, runs)?;
            fill(ctx, &node).await
        }
        Op::KeepForFirst { node, places } => {
            let kept = Some(places).filter(|places| *places > 0);
            say_how_many(ctx, KEPT_FOR_FIRST, &node, kept)?;
            fill(ctx, &node).await
        }
        Op::AllowReads { account, reads } => may_read::allow(ctx, account, reads),
        Op::Fill { node } => fill(ctx, &node).await,
        Op::Stopped { id, assigned } => {
            let node = ctx.env().signer()?;
            STOPS.remove(ctx, &(node, id, assigned));
            Ok(())
        }
        Op::DiskFree { free } => used::said_disk_free(ctx, free),
        Op::Uses { used } => used::said(ctx, &used),
    }
}

async fn asked(
    ctx: &Ctx,
    mut run: Run,
    delivery: Delivery,
    wait: Option<u64>,
    unclaimed: Option<u64>,
) -> Result<(), Error> {
    if segments(&run.keep).is_none() {
        return Err(invalid(format!(
            "a run keeps to an absolute files folder, like /shared/shop/tests, not {:?}",
            run.keep
        )));
    }
    let body = Body::read(&run.body).map_err(invalid)?;
    let read = inputs::read(ctx, body.job)?;
    Workload::read(read.clone()).map_err(invalid)?;
    may_read::of_a_run(ctx, run.account, body.reads.clone())?;
    let inputs = read.blobs();
    run.body = Body {
        job: read.clone(),
        reads: body.reads,
    }
    .written();
    let unheld = match read.toolchain {
        Some(named) if !held_by_an_offer(ctx, &named)? => Some(named),
        _ => None,
    };
    if let Some(named) = unheld {
        return Err(invalid(format!(
            "no node's offer holds toolchain {named:?}, so no node would take this run: compute's Offers names the toolchains offered"
        )));
    }
    let kind = Kind::of(&run);
    let node = roomiest(ctx, &kind, turn(&run))?;
    let untaken = match &node {
        Some(_) => None,
        None => why_untaken(ctx, &kind)?,
    };
    let queue = halo_queue::Queue {
        ask: abi::encode(&run),
        delivery,
        wait,
        unclaimed: unclaimed.filter(|_| node.is_none()),
    };
    let id = halo_queue::queue(ctx, queue, |id| Op::Expire { id }).await?;
    halo_queue::hold(ctx, id, &inputs)?;
    accepted(ctx, id, untaken)?;
    announce(ctx, id, |address| {
        Went::Asked.at(address, format!("{} was asked for", named(id, &run)))
    });
    handed_to(ctx, id, &run, node).await
}

fn accepted(ctx: &ExecCtx, id: u64, waits: Option<String>) -> Result<(), Error> {
    let run = called(ctx, id);
    let line = match &waits {
        Some(why) => format!("compute accepted {run}, which waits: {why}"),
        None => format!("compute accepted {run}"),
    };
    let at = ducklink::path(&ctx.env().program, &[RUN, &id.to_string()]);
    let note = Note {
        line,
        accepted: Some(Accepted { run: id, at, waits }),
        ..Note::default()
    };
    halo_queue::tell_queued(ctx, id, Told::Note(note).event())
}

async fn freed(ctx: &Ctx, held: Vec<(u64, Vec<u8>)>) -> Result<(), Error> {
    let mut left: Vec<Vec<u8>> = Vec::new();
    for (id, node) in held {
        let still = halo_queue::call_of(ctx, id)?.is_some_and(|call| call.node == node);
        if !still && !left.contains(&node) {
            left.push(node);
        }
    }
    for node in left {
        fill(ctx, &node).await?;
    }
    Ok(())
}

/// What the command of an open run reads, judged by what is allowed now.
fn run_reads(ctx: &QueryCtx, id: u64) -> Result<Option<Reads>, Error> {
    let ask = match state(ctx, id)? {
        Some(State::Queued(queued)) => queued.ask,
        Some(State::Handed { call, .. }) => call.ask,
        None => return Ok(None),
    };
    let run = run_of(&ask)?;
    let body = Body::read(&run.body).map_err(invalid)?;
    may_read::of_a_run(ctx, run.account, body.reads).map(Some)
}

fn runs_named(op: &Op) -> Vec<u64> {
    match op {
        Op::Cancel { id }
        | Op::KeptFiles { id, .. }
        | Op::End { id, .. }
        | Op::Expire { id }
        | Op::Requeue { id, .. } => vec![*id],
        Op::Events(events) => events.iter().map(|event| event.id).collect(),
        _ => Vec::new(),
    }
}

fn expired(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    let Some(queued) = halo_queue::waiting(ctx, id)? else {
        return Ok(());
    };
    let run = run_of(&queued.ask)?;
    waiting_line(turn(&run)).leave(ctx, Kind::of(&run).key(), id)?;
    halo_queue::expire_saying(ctx, id, last_word)
}

const ASKED_BY_TOOL: &str = r#"a run answers the program that asks for it. network_call asks for one with an empty deliver, and its answer is how the run ended. To hear of a run on the way, an agent asks through a tool of its own. It needs nobody for that: it writes one file with files_write, and its next call can use the tool. This is a whole one, /home/<its name>/tools/shop-tests.toml, whose one step says `compute`, never `op`, with the run as its body:
name = "shop-tests"
description = "Runs the tests of shop"

[[step]]
compute = {}
body = { command = ["make", "test"], workdir = "shop", inputs = [{ path = "shop", forge = { repo = "shop", commit = "<full commit id>" } }], keep = { to = "/home/<its name>/runs/1", outputs = "files" } }
compute's guide says the rest under `## Ask for a run`."#;

fn asked_by_a_program(ctx: &QueryCtx) -> Result<(), Error> {
    ctx.env()
        .sending_program()
        .map(drop)
        .map_err(|_| wrong_state(ASKED_BY_TOOL))
}

fn asker(ctx: &ExecCtx) -> Result<AccountNumber, Error> {
    identity::asker(ctx)?.ok_or_else(|| {
        unauthorized("a run is asked for as an account, or by a program that has one of its own")
    })
}

async fn offered(ctx: &Ctx, node: Vec<u8>, offer: Option<Offer>) -> Result<(), Error> {
    let owner = halo_queue::owner_of(ctx, &node)?;
    let reads = offer.as_ref().map(read_by_runs).unwrap_or_default();
    let first = halo_queue::given_first(ctx, &node, &reads)?;
    if ctx.sender_account()? != owner {
        return Err(unauthorized(format!(
            "only node {}'s owner, account {owner}, offers its runs. {}",
            abi::hex(&node),
            ctx.ask_account_to_sign(owner, &halo_queue::this_op_after(first.as_ref()))?
        )));
    }
    if let Some(first) = first {
        return Err(first.is_missing(ctx, &node));
    }
    migrate::OFFERED.remove(ctx, &node);
    match offer {
        Some(_) => WITHDRAWN.remove(ctx, &node),
        None => WITHDRAWN.put(ctx, &node, &ctx.env().height),
    }
    keep_offer(ctx, &node, offer.map(|offer| OwnersOffer { owner, offer }))
}

/// The folders of its computer a run finds by `offer`.
fn read_by_runs(offer: &Offer) -> Given {
    let toolchains = offer.toolchains.iter().map(|(_, lies_in)| lies_in);
    let folders = offer.read.iter().chain(toolchains).map(|path| {
        let plain: PathBuf = Path::new(path).components().collect();
        Opened {
            path: plain.to_string_lossy().into_owned(),
            writable: false,
        }
    });
    Given {
        folders: folders.collect(),
        ..Given::default()
    }
}

fn keep_offer(ctx: &ExecCtx, node: &Vec<u8>, made: Option<OwnersOffer>) -> Result<(), Error> {
    if let Some(before) = OFFERS.get(ctx, node)? {
        for (toolchain, _) in before.offer.toolchains {
            OFFERING.remove(ctx, &(toolchain, node.clone()));
        }
    }
    let Some(made) = made else {
        OFFERS.remove(ctx, node);
        return Ok(());
    };
    note_offering(ctx, node, &made);
    OFFERS.put(ctx, node, &made);
    Ok(())
}

fn note_offering(ctx: &ExecCtx, node: &[u8], made: &OwnersOffer) {
    for (toolchain, _) in &made.offer.toolchains {
        OFFERING.insert(ctx, &(toolchain.clone(), node.to_vec()));
    }
}

pub(crate) fn note_offerings(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    OFFERING_NOTED.page(ctx, &OFFERS, limit, |node, made| {
        note_offering(ctx, &node, &made);
        Ok(())
    })
}

fn honoured(ctx: &QueryCtx, node: &[u8]) -> Result<Option<Offer>, Error> {
    let Some(made) = OFFERS.get(ctx, &node.to_vec())? else {
        return Ok(None);
    };
    let current = claimed_owner(ctx, node)? == Some(made.owner);
    Ok(current.then_some(made.offer))
}

fn offer_of(ctx: &QueryCtx, slot: &Placement) -> Result<Option<Offer>, Error> {
    let made = honoured(ctx, &slot.node)?;
    if made.is_some() {
        return Ok(made);
    }
    if claimed_owner(ctx, &slot.node)?.is_none() {
        return Ok(None);
    }
    let marks = [WITHDRAWN.get(ctx, &slot.node)?, TAKES_SINCE.get(ctx)?];
    Ok(placed_after(slot.since, marks).then(Offer::plain))
}

pub fn placed_after(since: u64, marks: [Option<u64>; 2]) -> bool {
    marks.into_iter().flatten().all(|mark| since > mark)
}

fn run_of(ask: &[u8]) -> Result<Run, Error> {
    abi::decode(ask).map_err(error_from)
}

fn turn(run: &Run) -> Turn {
    turn_of(&run.body)
}

fn holds(offer: &Offer, toolchain: Option<&str>) -> bool {
    toolchain.is_none_or(|named| offer.toolchains.iter().any(|(held, _)| held == named))
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
struct Kind {
    account: AccountNumber,
    labels: Vec<String>,
    toolchain: Option<String>,
}

impl Kind {
    fn of(run: &Run) -> Kind {
        Kind {
            account: run.account,
            labels: run.want.labels.clone(),
            toolchain: toolchain_of(&run.body),
        }
    }

    fn taken_by_none(&self, ctx: &QueryCtx, kept: Option<Kept>) -> Result<String, Error> {
        let wants = [
            self.labels.clone(),
            self.toolchain.clone().into_iter().collect(),
        ]
        .concat();
        let wants = match wants.is_empty() {
            true => String::new(),
            false => format!(" that wants {}", wants.join(", ")),
        };
        let opens = match kept {
            Some(kept) => kept.opens(ctx, self.account)?,
            None => String::new(),
        };
        Ok(format!(
            "no computer offered now takes a run of account {}{wants}.{opens} It starts by itself once one does: compute's Offers lists the computers and Terms says what each takes",
            self.account
        ))
    }

    fn key(&self) -> Vec<u8> {
        abi::encode(self)
    }

    fn read(key: &[u8]) -> Result<Kind, Error> {
        abi::decode(key).map_err(error_from)
    }
}

struct Taker {
    offer: Offer,
    terms: Terms,
}

impl Taker {
    fn of(ctx: &QueryCtx, node: &[u8]) -> Result<Option<Taker>, Error> {
        match halo_queue::slot_on(ctx, node)? {
            Some(slot) => Taker::there(ctx, slot),
            None => Ok(None),
        }
    }

    fn there(ctx: &QueryCtx, slot: halo_queue::Working) -> Result<Option<Taker>, Error> {
        let offer = offer_of(ctx, &slot.placement)?;
        Ok(offer.map(|offer| Taker {
            offer,
            terms: slot.terms,
        }))
    }

    fn takes(&self, kind: &Kind) -> bool {
        self.takes_by(&self.terms, kind)
    }

    fn takes_by(&self, terms: &Terms, kind: &Kind) -> bool {
        let holds_it = holds(&self.offer, kind.toolchain.as_deref());
        holds_it & terms.takes(&kind.labels, Some(kind.account))
    }

    /// A computer that has what a run of `kind` needs and doesn't take it, since its owner keeps it for some
    /// accounts or the network sends it nothing yet.
    fn could_take(&self, slot: Placement, kind: &Kind) -> Option<Kept> {
        let ruled = |callers: Option<Vec<AccountNumber>>, reserved| Terms {
            reserved,
            callers,
            ..self.terms.clone()
        };
        let named = self.terms.callers.as_ref();
        let keeps_it_out = named.is_some_and(|named| !named.contains(&kind.account));
        let is_sent_nothing = !self.takes_by(&ruled(None, self.terms.reserved), kind);
        let was_never_sent_any = self.terms.labels == [halo_queue::node_label(&slot.node)];
        let could = self.takes_by(&ruled(None, false), kind);
        let is_its_owners = keeps_it_out || was_never_sent_any;
        (could && is_its_owners).then_some(Kept {
            slot,
            keeps_it_out,
            is_sent_nothing,
        })
    }
}

struct Kept {
    slot: Placement,
    keeps_it_out: bool,
    is_sent_nothing: bool,
}

impl Kept {
    fn opens(&self, ctx: &QueryCtx, account: AccountNumber) -> Result<String, Error> {
        let node = &self.slot.node;
        let mut once = Vec::new();
        if self.keeps_it_out {
            let program = &ctx.env().program;
            let nothing = Given::default();
            let place = halo_queue::letting_in(ctx, node, program, &nothing, account)?;
            once.push(format!(
                "its owner lets account {account} in with halo's op {place}"
            ));
        }
        if self.is_sent_nothing {
            once.push(format!(
                "either the run names its label {} or the validators' vote sends it the runs that name no computer too ({})",
                halo_queue::node_label(node),
                halo_queue::guide(ctx)?
            ));
        }
        Ok(format!(
            " Computer {} takes it once {}.",
            abi::hex(node),
            once.join(", and ")
        ))
    }
}

type HowMany = Map<Vec<u8>, OwnersAtOnce>;

fn at_once(ctx: &QueryCtx, node: &[u8]) -> Result<u32, Error> {
    Ok(how_many(ctx, AT_ONCE_SAID, node)?.unwrap_or(AT_ONCE))
}

fn kept_for_first(ctx: &QueryCtx, node: &[u8]) -> Result<u32, Error> {
    Ok(how_many(ctx, KEPT_FOR_FIRST, node)?.unwrap_or(0))
}

/// What the computer's owner of today said there.
fn how_many(ctx: &QueryCtx, said: HowMany, node: &[u8]) -> Result<Option<u32>, Error> {
    let Some(said) = said.get(ctx, &node.to_vec())? else {
        return Ok(None);
    };
    let current = claimed_owner(ctx, node)? == Some(said.owner);
    Ok(current.then_some(said.runs))
}

fn say_how_many(ctx: &ExecCtx, said: HowMany, node: &[u8], runs: Option<u32>) -> Result<(), Error> {
    let owner = halo_queue::owner_of(ctx, node)?;
    if ctx.sender_account()? != owner {
        return Err(unauthorized(format!(
            "only node {}'s owner, account {owner}, says how many runs it runs at once and which places it keeps. {}",
            abi::hex(node),
            ctx.ask_account_to_sign(owner, "this op")?
        )));
    }
    match runs {
        Some(runs) => said.put(ctx, &node.to_vec(), &OwnersAtOnce { owner, runs }),
        None => said.remove(ctx, &node.to_vec()),
    }
    Ok(())
}

/// Of a computer's free places those a run of this turn takes: the last ones, which its owner keeps, are
/// for a run whose turn is first alone.
fn open_to(turn: Turn, free: u64, kept: u32) -> u64 {
    match turn {
        Turn::First => free,
        Turn::Ahead | Turn::Usual | Turn::Last => free.saturating_sub(u64::from(kept)),
    }
}

struct Room {
    taker: Taker,
    held: u64,
    runs: u64,
    kept: u32,
}

impl Room {
    fn of(ctx: &QueryCtx, node: &[u8]) -> Result<Option<Room>, Error> {
        let Some(taker) = Taker::of(ctx, node)? else {
            return Ok(None);
        };
        let runs = u64::from(at_once(ctx, node)?);
        let held = halo_queue::held(ctx, node, runs)?;
        let kept = kept_for_first(ctx, node)?;
        Ok(Some(Room {
            taker,
            held,
            runs,
            kept,
        }))
    }

    fn free(&self) -> u64 {
        self.runs.saturating_sub(self.held)
    }
}

fn seat(ctx: &ExecCtx, node: &[u8]) -> Result<(), Error> {
    let node = node.to_vec();
    if let Some(free) = ROOM_OF.get(ctx, &node)? {
        ROOMS.remove(ctx, &(free, node.clone()));
        ROOM_OF.remove(ctx, &node);
    }
    let Some(room) = Room::of(ctx, &node)? else {
        return Ok(());
    };
    let free = room.free();
    if free > 0 {
        ROOMS.insert(ctx, &(free, node.clone()));
        ROOM_OF.put(ctx, &node, &free);
    }
    Ok(())
}

/// The node that takes a run of this kind and has the most places open to its turn. `ROOMS` goes by all
/// that are free, so the search ends at the first with no more of those than the best has open.
fn roomiest(ctx: &QueryCtx, kind: &Kind, turn: Turn) -> Result<Option<Vec<u8>>, Error> {
    let mut rooms = ROOMS.prefix_of(&()).reverse();
    let (mut most, mut best) = (0, None);
    loop {
        let page = ROOMS.scan(ctx, rooms.clone().limit(u64::from(MAX_PAGE)))?;
        let Some(last) = page.last() else {
            return Ok(best);
        };
        rooms.end = Some(ROOMS.key(last));
        for (free, node) in page {
            if free <= most {
                return Ok(best);
            }
            let open = open_to(turn, free, kept_for_first(ctx, &node)?);
            if open <= most {
                continue;
            }
            let Some(taker) = Taker::of(ctx, &node)? else {
                continue;
            };
            if taker.takes(kind) {
                (most, best) = (open, Some(node));
            }
        }
    }
}

async fn hand(ctx: &Ctx, id: u64, run: &Run) -> Result<(), Error> {
    let node = roomiest(ctx, &Kind::of(run), turn(run))?;
    handed_to(ctx, id, run, node).await
}

async fn handed_to(ctx: &Ctx, id: u64, run: &Run, node: Option<Vec<u8>>) -> Result<(), Error> {
    match node {
        Some(node) => {
            assign(ctx, id, node.clone()).await?;
            seat(ctx, &node)
        }
        None => {
            waiting_line(turn(run)).join(ctx, Kind::of(run).key(), id);
            Ok(())
        }
    }
}

async fn assign(ctx: &Ctx, id: u64, node: Vec<u8>) -> Result<(), Error> {
    halo_queue::assign_untimed(ctx, id, node).await?;
    used::handed(ctx, id);
    let started = format!("{} was handed to a computer", called(ctx, id));
    announce(ctx, id, |address| Went::Started.at(address, started));
    Ok(())
}

async fn hand_again(ctx: &Ctx, id: u64) -> Result<(), Error> {
    let Some(queued) = halo_queue::waiting(ctx, id)? else {
        return Ok(());
    };
    hand(ctx, id, &run_of(&queued.ask)?).await
}

type Holders = BTreeMap<(AccountNumber, Turn), u64>;

async fn fill(ctx: &Ctx, node: &[u8]) -> Result<(), Error> {
    if let Some(mut room) = Room::of(ctx, node)? {
        let mut holders = match room.free() {
            0 => BTreeMap::new(),
            _ => holders(ctx, node)?,
        };
        while let Some(next) = next_taken(ctx, &room, &holders)? {
            waiting_line(next.turn).leave(ctx, next.kind, next.id)?;
            assign(ctx, next.id, node.to_vec()).await?;
            room.held += 1;
            *holders.entry((next.account, next.turn)).or_default() += 1;
        }
    }
    seat(ctx, node)
}

fn holders(ctx: &QueryCtx, node: &[u8]) -> Result<Holders, Error> {
    let mut holders = BTreeMap::new();
    let mut after = None;
    loop {
        let page = PageRequest { after, limit: None };
        let calls = halo_queue::pending_calls(ctx, node, &page)?;
        for call in &calls.items {
            let run = run_of(&call.ask)?;
            *holders.entry((run.account, turn(&run))).or_default() += 1;
        }
        after = calls.next;
        if after.is_none() {
            return Ok(holders);
        }
    }
}

struct Waits {
    account: AccountNumber,
    turn: Turn,
    kind: Vec<u8>,
    id: u64,
}

fn next_taken(ctx: &QueryCtx, room: &Room, holders: &Holders) -> Result<Option<Waits>, Error> {
    let mut firsts = Vec::new();
    for turn in Turn::ALL {
        if open_to(turn, room.free(), room.kept) > 0 {
            firsts.extend(first_taken_of_each_kind(ctx, &room.taker, turn)?);
        }
    }
    let nobody_waits = |first: &Waits| first.turn == Turn::Last;
    let mut waiting_since: BTreeMap<(bool, AccountNumber), u64> = BTreeMap::new();
    for first in &firsts {
        let its_accounts = (nobody_waits(first), first.account);
        let oldest = waiting_since.entry(its_accounts).or_insert(first.id);
        *oldest = first.id.min(*oldest);
    }
    Ok(firsts.into_iter().min_by_key(|first| {
        let up_to_its_turn = (first.account, Turn::First)..=(first.account, first.turn);
        let holds: u64 = holders.range(up_to_its_turn).map(|(_, held)| held).sum();
        let last = nobody_waits(first);
        let since = waiting_since[&(last, first.account)];
        (last, holds, since, first.turn, first.id)
    }))
}

fn first_taken_of_each_kind(
    ctx: &QueryCtx,
    taker: &Taker,
    turn: Turn,
) -> Result<Vec<Waits>, Error> {
    let line = waiting_line(turn).by_kind;
    let mut kinds = line.prefix_of(&());
    let mut firsts = Vec::new();
    loop {
        let first = line.scan(ctx, kinds.clone().limit(1))?;
        let Some((key, id)) = first.into_iter().next() else {
            return Ok(firsts);
        };
        let past = line.prefix_of(&key).end;
        kinds.start = past.ok_or_else(|| wrong_state("a kind's runs end at the last key"))?;
        let kind = Kind::read(&key)?;
        if taker.takes(&kind) {
            firsts.push(Waits {
                account: kind.account,
                turn,
                kind: key,
                id,
            });
        }
    }
}

const NOBODY_OFFERS: &str = "no computer of this network runs checks or builds. Somebody who has one that is on whenever they should run lends it, as compute's guide shows under `## Attach a computer`";

fn why_untaken(ctx: &QueryCtx, kind: &Kind) -> Result<Option<String>, Error> {
    let mut after = None;
    let mut anybody_offers = false;
    let mut kept: Option<Kept> = None;
    loop {
        let (placed, next) = halo_queue::slots(ctx, after, MAX_PAGE)?;
        for slot in placed {
            let placement = slot.placement.clone();
            let Some(taker) = Taker::there(ctx, slot)? else {
                continue;
            };
            if taker.takes(kind) {
                return Ok(None);
            }
            anybody_offers = true;
            let could = taker.could_take(placement, kind);
            kept = kept.into_iter().chain(could).min_by_key(|kept| {
                let steps = [kept.keeps_it_out, kept.is_sent_nothing];
                steps.into_iter().filter(|step| *step).count()
            });
        }
        after = next;
        if after.is_none() {
            break;
        }
    }
    Ok(Some(match anybody_offers {
        true => kind.taken_by_none(ctx, kept)?,
        false => NOBODY_OFFERS.to_owned(),
    }))
}

fn held_by_an_offer(ctx: &QueryCtx, toolchain: &str) -> Result<bool, Error> {
    if !OFFERING_NOTED.whole(ctx)? {
        return held_by_any_offer(ctx, toolchain);
    }
    let mut offering = OFFERING.prefix_of(&toolchain.to_owned());
    loop {
        let page = OFFERING.scan(ctx, offering.clone().limit(u64::from(MAX_PAGE)))?;
        let Some(last) = page.last() else {
            return Ok(false);
        };
        offering = offering.after(OFFERING.key(last));
        for (_, node) in page {
            if honoured(ctx, &node)?.is_some() {
                return Ok(true);
            }
        }
    }
}

fn held_by_any_offer(ctx: &QueryCtx, toolchain: &str) -> Result<bool, Error> {
    let mut offers = OFFERS.prefix_of(&());
    loop {
        let page = OFFERS.scan(ctx, offers.clone().limit(u64::from(MAX_PAGE)))?;
        let Some((last, _)) = page.last() else {
            return Ok(false);
        };
        offers = offers.after(OFFERS.key(last));
        for (node, made) in page {
            let offered_by_its_owner = claimed_owner(ctx, &node)? == Some(made.owner);
            let holds_it = holds(&made.offer, Some(toolchain));
            if offered_by_its_owner & holds_it {
                return Ok(true);
            }
        }
    }
}

async fn requeue(ctx: &Ctx, id: u64, why: String) -> Result<(), Error> {
    let node = ctx.env().signer()?;
    let told = requeued(ctx, id, &abi::hex(&node), &why);
    halo_queue::requeue(ctx, id, told).await?;
    hand_again(ctx, id).await
}

async fn lost(ctx: &Ctx, node: Vec<u8>, limit: u64) -> Result<(), Error> {
    let given = given_back(ctx, &node, limit).await?;
    let left = given == LostRuns::Back { left: true };
    halo_queue::lost_on(ctx, left, &Op::Lost { node, limit }).await?;
    ctx.set_return_data(abi::encode(&given));
    Ok(())
}

async fn given_back(ctx: &Ctx, node: &Vec<u8>, limit: u64) -> Result<LostRuns, Error> {
    if halo_queue::placed_on(ctx, node)?.is_some() {
        return Ok(LostRuns::Placed);
    }
    let hex = abi::hex(node);
    let page = PageRequest {
        after: None,
        limit: Some(limit.clamp(1, u64::from(MAX_PAGE))),
    };
    let handed = halo_queue::pending_calls(ctx, node, &page)?;
    let why = format!("node {hex} holds compute's placement no more");
    for Call { id, .. } in handed.items {
        halo_queue::untimed(ctx, id).await?;
        halo_queue::put_back(ctx, id, requeued(ctx, id, &hex, &why)).await?;
        hand_again(ctx, id).await?;
    }
    if halo_queue::off_the_list(ctx, node)? {
        keep_offer(ctx, node, None)?;
        AT_ONCE_SAID.remove(ctx, node);
        KEPT_FOR_FIRST.remove(ctx, node);
    }
    used::forget(ctx, node);
    seat(ctx, node)?;
    let stops = STOPS.range_of(ctx, node, &page)?;
    for stop in &stops.items {
        STOPS.remove(ctx, stop);
    }
    Ok(LostRuns::Back {
        left: handed.next.is_some() | stops.next.is_some(),
    })
}

fn requeued(ctx: &ExecCtx, id: u64, node: &str, why: &str) -> Vec<u8> {
    let run = called(ctx, id);
    let left = parts::left_in(ctx, id);
    let note = Note {
        line: format!("{run} was lost by node {node} ({why}) and is queued again{left}"),
        requeued: Some(Requeued {
            run: id,
            node: node.to_owned(),
            why: why.to_owned(),
        }),
        ..Note::default()
    };
    Told::Note(note).event()
}

fn state(ctx: &QueryCtx, id: u64) -> Result<Option<State>, Error> {
    if let Some(queued) = halo_queue::waiting(ctx, id)? {
        return Ok(Some(State::Queued(queued)));
    }
    let handed = halo_queue::call_of(ctx, id)?;
    Ok(handed.map(|call| State::Handed {
        call,
        stopping: false,
    }))
}

fn theirs(ctx: &ExecCtx, id: u64, ask: &[u8], requester: &ProgramId) -> Result<(), Error> {
    let run = run_of(ask)?;
    let account = ctx.sender_account().ok();
    let by_requester = match ctx.env().sending_program() {
        Ok(program) => ctx.same_program(&program, requester)?,
        Err(_) => false,
    };
    let asker = (account == Some(run.account)) | by_requester;
    match asker {
        true => Ok(()),
        false => Err(unauthorized(format!(
            "run {id} is account {}'s, asked through {requester}: only they cancel it. {}",
            run.account,
            ctx.ask_account_to_sign(run.account, "this op")?
        ))),
    }
}

async fn cancel(ctx: &Ctx, id: u64) -> Result<(), Error> {
    match state(ctx, id)? {
        None => {
            return Err(not_found(format!(
                "no open run {id}: it ended, or never was"
            )));
        }
        Some(State::Queued(queued)) => theirs(ctx, id, &queued.ask, &queued.requester)?,
        Some(State::Handed { call, .. }) => theirs(ctx, id, &call.ask, &call.requester)?,
    }
    is_over(ctx, id).await
}

/// Ends a run that is still open, waiting or handed to a node, as one cancelled.
pub(crate) async fn is_over(ctx: &Ctx, id: u64) -> Result<(), Error> {
    match state(ctx, id)? {
        None => Ok(()),
        Some(State::Queued(queued)) => {
            let run = run_of(&queued.ask)?;
            waiting_line(turn(&run)).leave(ctx, Kind::of(&run).key(), id)?;
            halo_queue::withdraw_saying(ctx, id, was_cancelled(id), cancelled_word).await
        }
        Some(State::Handed { .. }) => cancelled(ctx, id).await,
    }
}

fn was_cancelled(id: u64) -> String {
    format!("run {id} was cancelled")
}

async fn cancelled(ctx: &Ctx, id: u64) -> Result<(), Error> {
    if let Some(call) = halo_queue::call_of(ctx, id)? {
        STOPS.insert(ctx, &(call.node, id, call.assigned));
    }
    halo_queue::cut_saying(ctx, id, was_cancelled(id), cancelled_word).await
}

fn segments(path: &str) -> Option<Vec<&str>> {
    let parts: Vec<&str> = path.strip_prefix('/')?.split('/').collect();
    let clean = (parts.iter()).all(|part| !part.is_empty() && *part != "." && *part != "..");
    clean.then_some(parts)
}

pub fn within(keep: &str, path: &str) -> bool {
    match (segments(keep), segments(path)) {
        (Some(keep), Some(path)) => path.len() > keep.len() && path.starts_with(&keep),
        _ => false,
    }
}

pub fn ended(
    id: u64,
    node: &[u8],
    keep: &str,
    kept: &KeptFiles,
    held_by_that_folder: &[Output],
    before: Option<&PartsIn>,
    committed: Result<Option<BlobId>, Error>,
) -> Ended {
    let (at, line, outcome) = match committed {
        Ok(snapshot) => {
            let at = snapshot.map(|snapshot| KeptAt {
                path: keep.to_owned(),
                snapshot: Id(snapshot),
            });
            (at, kept.line.clone(), kept.outcome)
        }
        Err(error) => {
            let log = format!("{}/log", keep.trim_end_matches('/'));
            let its_out = before.is_some() || kept.files.iter().any(|file| file.path != log);
            let its_blobs = !held_by_that_folder.is_empty();
            let has_some = before.is_some_and(|before| before.last.is_some());
            let lost = match its_out {
                true => "log and out were",
                false => "log was",
            };
            let not_kept = match has_some {
                true => "kept only in part",
                false => "not kept",
            };
            let and_blobs = match its_blobs && !has_some {
                true => "; the blobs it put go too, held only while that folder stands",
                false => "",
            };
            let outcome = match kept.outcome {
                Outcome::Passed if its_out | its_blobs => Outcome::Errored,
                other => other,
            };
            let why = error.message;
            let how = &kept.line;
            let line = format!("{how}; its {lost} {not_kept} in {keep}: {why}{and_blobs}");
            (None, line, outcome)
        }
    };
    let put = |output: &Output| Put {
        path: output.path.clone(),
        blob: Id(output.blob),
        size: output.size,
    };
    let outputs: Vec<Put> = kept.outputs.iter().map(put).collect();
    Ended {
        run: id,
        outcome,
        exit_code: kept.exit_code,
        line: ended_line(id, Some(node), &line),
        tail: Some(kept.tail.clone()),
        kept: at,
        outputs: (!outputs.is_empty()).then_some(outputs),
        node: Some(abi::hex(node)),
    }
}

fn ended_line(id: u64, node: Option<&[u8]>, how: &str) -> String {
    match node {
        Some(node) => {
            let node: String = abi::hex(node).chars().take(12).collect();
            format!("run {id} ended on node {node}: {how}")
        }
        None => format!("run {id} ended: {how}"),
    }
}

/// The open run a node sends the files of, which is its own.
pub(crate) fn handed_here(ctx: &ExecCtx, id: u64) -> Result<Call, Error> {
    let call =
        halo_queue::call_of(ctx, id)?.ok_or_else(|| not_found(format!("no open run {id}")))?;
    if call.node != ctx.env().signer()? {
        return Err(unauthorized(format!("run {id} is another node's")));
    }
    Ok(call)
}

async fn keep(
    ctx: &Ctx,
    id: u64,
    events: u64,
    kept: KeptFiles,
    expire: impl Fn(u64) -> Op,
) -> Result<(), Error> {
    let row = handed_here(ctx, id)?;
    let run = run_of(&row.ask)?;
    let before = PARTS_IN.get(ctx, &id)?;
    let last = before.as_ref().and_then(|parts| parts.last);
    let refused = before.as_ref().and_then(|before| before.refused.clone());
    let committed = match refused {
        Some(why) => Err(wrong_state(why)),
        None => parts::committed(ctx, id, &run, last, &kept.files, &kept.line).await,
    };
    if before.is_some() {
        PARTS_IN.remove(ctx, &id);
    }
    let asker_holds =
        Body::read(&run.body).is_ok_and(|body| body.job.keep.outputs == Some(Outputs::Handed));
    let held_by_its_folder: &[Output] = match asker_holds {
        true => &[],
        false => kept.outputs.as_slice(),
    };
    let ended = ended(
        id,
        &row.node,
        &run.keep,
        &kept,
        held_by_its_folder,
        before.as_ref(),
        committed,
    );
    outputs::let_go_of_removed(ctx)?;
    outputs::hold(ctx, &run.keep, held_by_its_folder)?;
    SAID_ENDED.put(ctx, &id, &(ended.outcome, ended.line.clone()));
    let answer = match told_nothing(&row.delivery) {
        true => told_whole(&ended),
        false => stream::end(),
    };
    let data = Told::Ended(ended).event();
    let at = events.max(halo_queue::stream_next(ctx, id)?);
    let said = Event { id, seq: at, data };
    halo_queue::events_saying(ctx, vec![said], expire, last_word).await?;
    let end = End::Complete(answer);
    halo_queue::end_saying(ctx, id, at + 1, end, last_word).await
}

fn refused(ctx: &ExecCtx, event: &Event) -> Result<(), Error> {
    let Ok(Some(Told::Refused(refused))) = Told::read(&event.data) else {
        return Ok(());
    };
    let Some(asked) = asked_by(ctx, event.id) else {
        return Ok(());
    };
    let ended = unanswered(
        event.id,
        asked.node(),
        Outcome::Errored,
        &wrong_state(refused.error),
    );
    SAID_ENDED.put(ctx, &event.id, &(ended.outcome, ended.line.clone()));
    Ok(())
}

fn last_word(ctx: &ExecCtx, id: u64, answer: &mut Result<Vec<u8>, Error>) -> Option<Vec<u8>> {
    let untold = wrong_state("its computer said nothing of how it ended");
    let why = answer.as_ref().err().unwrap_or(&untold);
    let asked = asked_by(ctx, id);
    let ended = unanswered(id, node_of(&asked), Outcome::Errored, why);
    closes(ctx, asked, ended, answer)
}

fn cancelled_word(ctx: &ExecCtx, id: u64, answer: &mut Result<Vec<u8>, Error>) -> Option<Vec<u8>> {
    let asked = asked_by(ctx, id);
    let ended = unanswered(
        id,
        node_of(&asked),
        Outcome::Cancelled,
        answer.as_ref().err()?,
    );
    closes(ctx, asked, ended, answer)
}

fn closes(
    ctx: &ExecCtx,
    asked: Option<Asking>,
    mut ended: Ended,
    answer: &mut Result<Vec<u8>, Error>,
) -> Option<Vec<u8>> {
    let id = ended.run;
    let untold = asked.as_ref().is_some_and(|asked| asked.untold);
    let said = SAID_ENDED.get(ctx, &id).ok()?;
    SAID_ENDED.remove(ctx, &id);
    if let Some((outcome, line)) = said.filter(|_| answer.is_ok()) {
        ended.outcome = outcome;
        ended.line = line;
    }
    ended.line.push_str(parts::left_in(ctx, id));
    let says_nothing = *answer == Ok(stream::end());
    if untold & says_nothing {
        *answer = Ok(told_whole(&ended));
    }
    let account = asked.as_ref().map(|asked| asked.run.account);
    announce_end(ctx, id, account, ended.outcome, ended.line.clone());
    // a run ends all the same where what it used can't be read
    let _ = asked.map(|asked| used::ended(ctx, id, &asked, ended.outcome));
    used::is_over(ctx, id);
    answer.is_err().then(|| Told::Ended(ended).event())
}

/// An open run by its number: what it is, and the node it was handed to with the block it was at.
struct Asking {
    run: Run,
    on: Option<(Vec<u8>, u64)>,
    untold: bool,
}

impl Asking {
    fn node(&self) -> Option<&[u8]> {
        self.on.as_ref().map(|(node, _)| node.as_slice())
    }
}

fn told_nothing(delivery: &Delivery) -> bool {
    match delivery {
        Delivery::Events { deliver } => deliver.is_empty(),
        delivery => delivery.whole(),
    }
}

fn told_whole(ended: &Ended) -> Vec<u8> {
    abi::encode(&Response {
        status: 200,
        headers: vec![("content-type".to_owned(), "application/json".to_owned())],
        body: serde_json::to_vec(ended).unwrap_or_default(),
    })
}

fn asked_by(ctx: &QueryCtx, id: u64) -> Option<Asking> {
    let (ask, delivery, on) = match state(ctx, id).ok()?? {
        State::Queued(queued) => (queued.ask, queued.delivery, None),
        State::Handed { call, .. } => {
            let on = Some((call.node, call.assigned));
            (call.ask, call.delivery, on)
        }
    };
    let run = run_of(&ask).ok()?;
    Some(Asking {
        run,
        on,
        untold: told_nothing(&delivery),
    })
}

fn node_of(asked: &Option<Asking>) -> Option<&[u8]> {
    asked.as_ref()?.node()
}

fn called(ctx: &QueryCtx, id: u64) -> String {
    match asked_by(ctx, id) {
        Some(asked) => named(id, &asked.run),
        None => format!("run {id}"),
    }
}

fn glances(
    ctx: &QueryCtx,
    node: Option<&[u8]>,
    page: &PageRequest,
) -> Result<PageResponse<Glance>, Error> {
    match node {
        Some(node) => halo_queue::pending_calls(ctx, node, page)?
            .try_map(|call| glance(call.id, call.requester, &call.ask, call.assigned)),
        None => halo_queue::queued(ctx, page)?
            .try_map(|waits| glance(waits.id, waits.requester, &waits.ask, waits.made)),
    }
}

fn glance(id: u64, requester: ProgramId, ask: &[u8], since: u64) -> Result<Glance, Error> {
    let run = run_of(ask)?;
    Ok(Glance {
        id,
        requester,
        account: run.account,
        label: label_of(&run.body),
        toolchain: toolchain_of(&run.body),
        ahead: turn(&run) <= Turn::Ahead,
        labels: run.want.labels,
        keep: run.keep,
        since,
    })
}

fn run_ends(ctx: &QueryCtx, path: &[String]) -> Result<Option<ends::WaitEnd>, Error> {
    let [kind, id] = path else {
        return Ok(None);
    };
    let number = id.parse::<u64>().ok();
    let named = number.filter(|number| kind == RUN && number.to_string() == *id);
    let Some(id) = named else {
        return Ok(None);
    };
    if state(ctx, id)?.is_some() {
        return Ok(Some(ends::WaitEnd::Comes));
    }
    let ended = halo_queue::was_given(ctx, id)?;
    Ok(ended.then(|| ends::WaitEnd::Came {
        text: format!("run {id} has ended"),
    }))
}

fn went(outcome: Outcome) -> Went {
    match outcome {
        Outcome::Passed | Outcome::Failed => Went::Ended,
        Outcome::Errored => Went::Errored,
        Outcome::Cancelled => Went::Withdrawn,
    }
}

fn announce_end(
    ctx: &ExecCtx,
    id: u64,
    asked_by: Option<AccountNumber>,
    outcome: Outcome,
    line: String,
) {
    let said = json!({ "run": id, "outcome": outcome });
    announce(ctx, id, |address| Announced {
        by: asked_by,
        asks: matches!(outcome, Outcome::Failed | Outcome::Errored),
        event: stream::event(stream::ENDED, &said.to_string()),
        ..went(outcome).at(address, line)
    });
}

fn announce(ctx: &ExecCtx, id: u64, said: impl FnOnce(String) -> Announced) {
    let run = id.to_string();
    let Some(address) = ducklink::path(&ctx.env().program, &[RUN, &run]) else {
        return;
    };
    subscriptions_trait::announce(ctx, said(address), None);
}

pub fn unanswered(id: u64, node: Option<&[u8]>, outcome: Outcome, why: &Error) -> Ended {
    Ended {
        run: id,
        outcome,
        exit_code: None,
        line: ended_line(id, node, &why.message),
        tail: None,
        kept: None,
        outputs: None,
        node: node.map(abi::hex),
    }
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let run = |title: String, id: u64| (title, vec![field("run", Value::count(id))]);
    let (title, fields) = match op {
        Op::Offer {
            offer: Some(offer), ..
        } => (
            format!("Offer runs with {} toolchains", offer.toolchains.len()),
            vec![field(
                "toolchains",
                Value::count(offer.toolchains.len() as u64),
            )],
        ),
        Op::Offer { offer: None, .. } => ("Withdraw this computer's offer".to_owned(), Vec::new()),
        Op::Run { body, .. } => (
            "Ask for a confined run".to_owned(),
            vec![field("body", Value::count(body.len() as u64))],
        ),
        #[allow(deprecated)]
        Op::Check(_) => (
            "Ask for a check's run as before the runner trait".to_owned(),
            Vec::new(),
        ),
        Op::Cancel { id } => run(format!("Cancel run {id}"), *id),
        Op::Events(events) => (
            format!("Send {} events of runs", events.len()),
            vec![field("events", Value::count(events.len() as u64))],
        ),
        Op::KeptPart { id, files, .. } => run(
            format!("Keep {} of the files run {id} left", files.len()),
            *id,
        ),
        Op::KeptFiles { id, .. } => run(format!("Keep how run {id} ended"), *id),
        Op::End { id, .. } => run(format!("End run {id}'s stream"), *id),
        Op::Expire { id } => run(format!("Expire run {id}"), *id),
        Op::Requeue { id, .. } => run(format!("Put lost run {id} back in the queue"), *id),
        Op::CarryOn => (
            "Move compute's older rows on by a page".to_owned(),
            Vec::new(),
        ),
        Op::AtOnce { node, runs } => (
            match runs {
                Some(runs) => format!("Run {runs} runs at once on computer {}", abi::hex(node)),
                None => format!(
                    "Run compute's default runs at once on computer {}",
                    abi::hex(node)
                ),
            },
            vec![field(
                "runs",
                Value::count(u64::from(runs.unwrap_or(AT_ONCE))),
            )],
        ),
        Op::KeepForFirst { node, places } => (
            format!(
                "Keep {places} places on computer {} for runs whose turn is first",
                abi::hex(node)
            ),
            vec![field("places", Value::count(u64::from(*places)))],
        ),
        Op::AllowReads { account, reads } => {
            let whose = match account {
                Some(account) => format!("the runs of account {account}"),
                None => "every run".to_owned(),
            };
            let title = match reads {
                Some(reads) => format!("Let {whose} read {} here", contract::reads::said(reads)),
                None => format!("Take back what was said that {whose} may read here"),
            };
            (title, Vec::new())
        }
        Op::Fill { node } => (
            format!(
                "Hand computer {} the queued runs it has room for",
                abi::hex(node)
            ),
            Vec::new(),
        ),
        #[allow(deprecated)]
        Op::Hear => (
            "Do nothing: halo tells compute of its computers by itself".to_owned(),
            Vec::new(),
        ),
        Op::Stopped { id, .. } => run(format!("Say run {id} is stopped on its computer"), *id),
        Op::DiskFree { free } => (
            "Say how much of this computer's disk is free".to_owned(),
            vec![field("bytes", Value::count(*free))],
        ),
        Op::Uses { .. } => (
            "Say what the workspace uses of this computer".to_owned(),
            Vec::new(),
        ),
        Op::Lost { node, limit } => (
            format!(
                "Queue again up to {limit} runs of computer {}",
                abi::hex(node)
            ),
            vec![field("limit", Value::count(*limit))],
        ),
    };
    describe::Description { title, fields }
}

sentence::sentences!();
