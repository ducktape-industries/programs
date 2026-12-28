//! The compute extension's chain side: a node's owner offers confined runs; compute hands each run to
//! the node with most places free whose offer and slot's terms take it, else queues it by kind till
//! a place frees and its account's turn comes; its node's beats, kept files and end answer it; Lost hands it again.
mod checks;
mod inputs;
mod migrate;
mod outputs;
#[cfg(test)]
mod tests;
mod upgrade;

use ::program::kernel::error_from;
use ::program::requires::{Halo, OnAComputer, Requires};
use ::program::schema::{Table, joined};
use ::program::tools::Tools;
use ::program::{
    Awaiting, BlobId, Ctx, Error, ExecCtx, MessageId, Program, ProgramId, QueryCtx, invalid,
    not_found, unauthorized, wrong_state,
};
use abi::role::halo::{Capability, MAX_PAGE, Placement};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use checks::{CHECK_OF, RUN_OF, UNCLAIMED};
pub use contract::*;
use forge_ci_contract::runner::Asked;
use halo_queue::claimed_owner;
use identity_contract::{self as identity, AccountNumber, AsksAccount as _};
use serde_json::json;
use std::collections::BTreeMap;
use store::{Indexed, Item, Map, Set, ends};
use subscriptions_contract::{Announced, Went};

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
pub const WAITING: Set<(Vec<u8>, u64)> = Set::new("waiting/");
pub const FIRST: Set<(Vec<u8>, u64)> = Set::new("first/");
pub const AHEAD: Set<(Vec<u8>, u64)> = Set::new("ahead/");
pub const LAST: Set<(Vec<u8>, u64)> = Set::new("last/");
pub const ROOMS: Set<(u64, Vec<u8>)> = Set::new("rooms/");
pub const ROOM_OF: Map<Vec<u8>, u64> = Map::new("room_of/");
pub const STOPS: Set<(Vec<u8>, u64, u64)> = Set::new("stops/");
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
    WAITING.table(),
    ROOMS.table(),
    ROOM_OF.table(),
    AHEAD.table(),
    FIRST.table(),
    LAST.table(),
    CHECK_OF.table(),
    RUN_OF.table(),
    UNCLAIMED.table(),
    SAID_ENDED.table(),
    migrate::STOPPING.table(),
    STOPS.table(),
    outputs::FOLDERS.table(),
    outputs::LOOKED_AT.table(),
];

impl Program for Compute {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);

    const REQUIRES: Requires = Requires {
        programs: &[files_contract::PROGRAM],
        roles: &[::program::abi::role::OWNERSHIP],
        halo: Some(Halo {
            grants: &[Capability::Process, Capability::Submit],
            targets: &["blobs"],
            optional: &[],
        }),
    };

    const ON_A_COMPUTER: Option<OnAComputer> = Some(OnAComputer {
        title: "Compute",
        says: "The network's projects are built and tested here, each kept apart from the rest of the computer. One that asks for a toolchain goes to a computer that offers it.",
        has_switch: false,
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
                    if let Some(taker) = Taker::of(ctx, &slot.node)? {
                        items.push((slot.node, taker.offer));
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
            Query::Glances { node, page } => {
                Ok(Reply::Glances(glances(ctx, node.as_deref(), &page)?))
            }
            Query::LinkEnds(ask) => Ok(Reply::LinkEnds(::store::ends::answer(ctx, ask, |path| {
                run_ends(ctx, path)
            })?)),
        }
    }

    fn init(ctx: &ExecCtx, _params: &[u8]) -> Result<(), Error> {
        moves::founded(ctx, crate::upgrade::MOVES);
        Ok(())
    }

    fn upgraded(upgrade: ::program::Upgrade) -> Result<(), Error> {
        let ctx = upgrade.ctx();
        moves::upgraded(ctx, crate::upgrade::MOVES, upgrade.from);
        crate::upgrade::carry_on(ctx)
    }
}

impl Awaiting for Compute {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        halo_queue::signed_by_an_account_or_node(&ctx)?;
        let named = runs_named(&ctx, &op)?;
        let mut held = Vec::new();
        for id in &named {
            halo_queue::untimed(&ctx, *id).await?;
            if let Some(call) = halo_queue::call_of(&ctx, *id)? {
                held.push((*id, call.node));
            }
        }
        let expiring = |id| Op::Expire { id };
        let acted = match op {
            Op::Offer { node, offer } => {
                let offering = offer.is_some();
                offered(&ctx, node.clone(), offer).await?;
                match offering {
                    true => fill(&ctx, &node).await,
                    false => seat(&ctx, &node),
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
                asked_by_a_program(&ctx)?;
                let run = Run {
                    account: asker(&ctx)?,
                    body,
                    want,
                    every,
                    keep,
                };
                let delivery = Delivery::Events { deliver };
                let accepted = |id, untaken: Option<String>| {
                    let run = called(&ctx, id);
                    let line = match untaken {
                        Some(why) => format!("compute accepted {run}, which waits: {why}"),
                        None => format!("compute accepted {run}"),
                    };
                    let note = Note {
                        line,
                        accepted: Some(Accepted { run: id }),
                        ..Note::default()
                    };
                    halo_queue::tell_queued(&ctx, id, Told::Note(note).event())
                };
                run_it(&ctx, run, delivery, wait, unclaimed, accepted).await
            }
            Op::Check(asked) => checks::asked(&ctx, asked).await,
            Op::Cancel { id } => cancel(&ctx, id).await,
            Op::Events(events) => {
                for event in &events {
                    refused(&ctx, event)?;
                }
                halo_queue::events_saying(&ctx, events, expiring, last_word).await
            }
            Op::KeptFiles { id, events, kept } => keep(&ctx, id, events, kept, expiring).await,
            Op::End { id, events, end } => {
                halo_queue::end_saying(&ctx, id, events, end, last_word).await
            }
            Op::Expire { id } => expired(&ctx, id),
            Op::Requeue { id, why } => requeue(&ctx, id, why).await,
            Op::Lost { node, limit } => {
                let lost = lost(&ctx, node.clone(), limit).await?;
                let left = lost == LostRuns::Back { left: true };
                halo_queue::lost_on(&ctx, left, &Op::Lost { node, limit }).await?;
                ctx.set_return_data(abi::encode(&lost));
                Ok(())
            }
            Op::Hear => {
                let lost = Op::Lost {
                    node: Vec::new(),
                    limit: 0,
                };
                halo_queue::hear_lost(&ctx, &lost)
            }
            Op::CarryOn => crate::upgrade::carried_on(&ctx).await,
            Op::AtOnce { node, runs } => {
                said_at_once(&ctx, &node, runs)?;
                fill(&ctx, &node).await
            }
            Op::Fill { node } => fill(&ctx, &node).await,
            Op::Stopped { id, assigned } => {
                let node = ctx.env().signer()?;
                STOPS.remove(&ctx, &(node, id, assigned));
                Ok(())
            }
        };
        acted?;
        freed(&ctx, held).await
    }
}

async fn run_it(
    ctx: &Ctx,
    mut run: Run,
    delivery: Delivery,
    wait: Option<u64>,
    unclaimed: Option<u64>,
    accepted: impl FnOnce(u64, Option<String>) -> Result<(), Error>,
) -> Result<(), Error> {
    if segments(&run.keep).is_none() {
        return Err(invalid(format!(
            "a run keeps to an absolute files folder, like /shared/jobs/J-1-x/runs/r1, not {:?}",
            run.keep
        )));
    }
    let read = inputs::read(ctx, Body::read(&run.body).map_err(invalid)?)?;
    run.body = read.written();
    let inputs = read.blobs();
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
    let node = roomiest(ctx, &kind)?;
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
    accepted(id, untaken)?;
    announce(ctx, id, |address| {
        Went::Asked.at(address, format!("{} was asked for", named(id, &run)))
    });
    handed_to(ctx, id, &run, node).await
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

fn runs_named(ctx: &ExecCtx, op: &Op) -> Result<Vec<u64>, Error> {
    Ok(match op {
        Op::Check(Asked::Withdrawn { check, at }) => {
            let run = checks::run_of(ctx, *check, at.as_deref())?;
            run.into_iter().collect()
        }
        Op::Cancel { id }
        | Op::KeptFiles { id, .. }
        | Op::End { id, .. }
        | Op::Expire { id }
        | Op::Requeue { id, .. } => vec![*id],
        Op::Events(events) => events.iter().map(|event| event.id).collect(),
        _ => Vec::new(),
    })
}

fn expired(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    let Some(queued) = halo_queue::waiting(ctx, id)? else {
        return Ok(());
    };
    let run = run_of(&queued.ask)?;
    waiting_line(turn(&run)).remove(ctx, &(Kind::of(&run).key(), id));
    halo_queue::expire_saying(ctx, id, last_word)
}

const ASKED_BY_TOOL: &str = r#"a run answers the program that asks for it, so an agent asks through a tool of its own. It needs nobody for that: it writes one file with files_write, and its next call can use the tool. This is a whole one, /home/<its name>/tools/shop-tests.toml, whose one step says `compute`, never `op`, with the run as its body:
name = "shop-tests"
description = "Runs the tests of shop"

[[step]]
compute = {}
body = { command = ["make", "test"], workdir = "shop", inputs = [{ path = "shop", forge = { repo = "shop", commit = "<full commit id>" } }], keep = { to = "/home/<its name>/runs/1", outputs = "files" } }
harness's guide says the rest under `### Running on a compute machine`."#;

fn asked_by_a_program(ctx: &QueryCtx) -> Result<(), Error> {
    ctx.env()
        .sending_program()
        .map(drop)
        .map_err(|_| wrong_state(ASKED_BY_TOOL))
}

fn asker(ctx: &ExecCtx) -> Result<AccountNumber, Error> {
    if let Ok(account) = ctx.sender_account() {
        return Ok(account);
    }
    let program = ctx.env().sending_program()?;
    let identity_program = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = identity::Query::OfProgram {
        program: program.clone(),
    };
    let answer = ctx.query_raw(identity_program, abi::encode(&asked))?;
    match abi::decode(&answer).map_err(error_from)? {
        identity::Reply::Number(Some(account)) => Ok(account),
        identity::Reply::Number(None) => Err(unauthorized(format!(
            "{program} asks a run as no account, and has none of its own"
        ))),
        _ => Err(wrong_state(
            "identity answered OfProgram with another reply",
        )),
    }
}

async fn offered(ctx: &Ctx, node: Vec<u8>, offer: Option<Offer>) -> Result<(), Error> {
    let owner = halo_queue::owner_of(ctx, &node)?;
    if ctx.sender_account()? != owner {
        return Err(unauthorized(format!(
            "only node {}'s owner, account {owner}, offers its runs. {}",
            abi::hex(&node),
            ctx.ask_account_to_sign(owner, "this op")?
        )));
    }
    migrate::OFFERED.remove(ctx, &node);
    match offer {
        Some(_) => WITHDRAWN.remove(ctx, &node),
        None => WITHDRAWN.put(ctx, &node, &ctx.env().height),
    }
    keep_offer(ctx, &node, offer.map(|offer| OwnersOffer { owner, offer }))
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

fn waiting_line(turn: Turn) -> Set<(Vec<u8>, u64)> {
    match turn {
        Turn::First => FIRST,
        Turn::Ahead => AHEAD,
        Turn::Usual => WAITING,
        Turn::Last => LAST,
    }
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

    fn taken_by_none(&self, kept: Option<Kept>) -> String {
        let wants = [
            self.labels.clone(),
            self.toolchain.clone().into_iter().collect(),
        ]
        .concat();
        let wants = match wants.is_empty() {
            true => String::new(),
            false => format!(" that wants {}", wants.join(", ")),
        };
        let opens = kept.map_or_else(String::new, |kept| kept.opens());
        format!(
            "no computer offered now takes a run of account {}{wants}.{opens} It starts by itself once one does: compute's Offers lists the computers and Terms says what each takes",
            self.account
        )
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
        let Some(slot) = halo_queue::placed_on(ctx, node)? else {
            return Ok(None);
        };
        let Some(offer) = offer_of(ctx, &slot)? else {
            return Ok(None);
        };
        let terms = halo_queue::terms_of(ctx, slot.id)?;
        Ok(Some(Taker { offer, terms }))
    }

    fn takes(&self, kind: &Kind) -> bool {
        self.takes_by(&self.terms, kind)
    }

    fn takes_by(&self, terms: &Terms, kind: &Kind) -> bool {
        let holds_it = holds(&self.offer, kind.toolchain.as_deref());
        holds_it & terms.takes(&kind.labels, Some(kind.account))
    }

    fn opened_to(&self, kind: &Kind) -> Option<Terms> {
        self.terms.callers.as_ref()?;
        let opened = Terms {
            reserved: false,
            callers: None,
            ..self.terms.clone()
        };
        self.takes_by(&opened, kind).then_some(opened)
    }
}

struct Kept {
    slot: Placement,
    opened: Terms,
    chain_places: bool,
}

impl Kept {
    fn opens(&self) -> String {
        let terms = json!({ "terms": { "id": self.slot.id, "terms": {
            "labels": self.opened.labels,
            "reserved": self.opened.reserved,
            "callers": self.opened.callers,
        } } });
        let attach = json!({ "attach": { "node": abi::hex(&self.slot.node), "attached": true } });
        let first = match self.chain_places {
            true => String::new(),
            false => format!(", once its owner lets the chain place there with {attach}"),
        };
        format!(
            " One runs compute for some accounts alone, and the validators' vote opens it to everyone with halo's op {terms}{first}."
        )
    }
}

fn at_once(ctx: &QueryCtx, node: &[u8]) -> Result<u32, Error> {
    let Some(said) = AT_ONCE_SAID.get(ctx, &node.to_vec())? else {
        return Ok(AT_ONCE);
    };
    let current = claimed_owner(ctx, node)? == Some(said.owner);
    Ok(match current {
        true => said.runs,
        false => AT_ONCE,
    })
}

fn said_at_once(ctx: &ExecCtx, node: &[u8], runs: Option<u32>) -> Result<(), Error> {
    let owner = halo_queue::owner_of(ctx, node)?;
    if ctx.sender_account()? != owner {
        return Err(unauthorized(format!(
            "only node {}'s owner, account {owner}, says how many runs it runs at once. {}",
            abi::hex(node),
            ctx.ask_account_to_sign(owner, "this op")?
        )));
    }
    match runs {
        Some(runs) => AT_ONCE_SAID.put(ctx, &node.to_vec(), &OwnersAtOnce { owner, runs }),
        None => AT_ONCE_SAID.remove(ctx, &node.to_vec()),
    }
    Ok(())
}

struct Room {
    taker: Taker,
    held: u64,
    runs: u64,
}

impl Room {
    fn of(ctx: &QueryCtx, node: &[u8]) -> Result<Option<Room>, Error> {
        let Some(taker) = Taker::of(ctx, node)? else {
            return Ok(None);
        };
        let runs = u64::from(at_once(ctx, node)?);
        let held = halo_queue::held(ctx, node, runs)?;
        Ok(Some(Room { taker, held, runs }))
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

fn roomiest(ctx: &QueryCtx, kind: &Kind) -> Result<Option<Vec<u8>>, Error> {
    let mut rooms = ROOMS.prefix_of(&()).reverse();
    loop {
        let page = ROOMS.scan(ctx, rooms.clone().limit(u64::from(MAX_PAGE)))?;
        let Some(last) = page.last() else {
            return Ok(None);
        };
        rooms.end = Some(ROOMS.key(last));
        for (_, node) in page {
            let Some(taker) = Taker::of(ctx, &node)? else {
                continue;
            };
            if taker.takes(kind) {
                return Ok(Some(node));
            }
        }
    }
}

async fn hand(ctx: &Ctx, id: u64, run: &Run) -> Result<(), Error> {
    let node = roomiest(ctx, &Kind::of(run))?;
    handed_to(ctx, id, run, node).await
}

async fn handed_to(ctx: &Ctx, id: u64, run: &Run, node: Option<Vec<u8>>) -> Result<(), Error> {
    match node {
        Some(node) => {
            assign(ctx, id, node.clone()).await?;
            seat(ctx, &node)
        }
        None => {
            waiting_line(turn(run)).insert(ctx, &(Kind::of(run).key(), id));
            Ok(())
        }
    }
}

async fn assign(ctx: &Ctx, id: u64, node: Vec<u8>) -> Result<(), Error> {
    let call = halo_queue::assign_untimed(ctx, id, node).await?;
    let started = format!("{} was handed to a computer", called(ctx, id));
    announce(ctx, id, |address| Went::Started.at(address, started));
    checks::taken(ctx, &call)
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
        while room.free() > 0 {
            let Some(next) = next_taken(ctx, &room.taker, &holders)? else {
                break;
            };
            waiting_line(next.turn).remove(ctx, &(next.kind, next.id));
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

fn next_taken(ctx: &QueryCtx, taker: &Taker, holders: &Holders) -> Result<Option<Waits>, Error> {
    let mut firsts = Vec::new();
    for turn in Turn::ALL {
        firsts.extend(first_taken_of_each_kind(ctx, taker, turn)?);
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
    let line = waiting_line(turn);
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

const NOBODY_OFFERS: &str = "no computer of this network runs checks or builds. Somebody who has one that is on whenever they should run lends it, as compute's guide shows step by step";

fn why_untaken(ctx: &QueryCtx, kind: &Kind) -> Result<Option<String>, Error> {
    let mut after = None;
    let mut anybody_offers = false;
    let mut kept: Option<Kept> = None;
    loop {
        let (placed, next) = halo_queue::slots(ctx, after, MAX_PAGE)?;
        for slot in placed {
            let Some(taker) = Taker::of(ctx, &slot.node)? else {
                continue;
            };
            if taker.takes(kind) {
                return Ok(None);
            }
            anybody_offers = true;
            if let Some(opened) = taker.opened_to(kind) {
                let chain_places = halo_queue::chain_places(ctx, &slot.node)?;
                let one = Kept {
                    slot,
                    opened,
                    chain_places,
                };
                kept = [one]
                    .into_iter()
                    .chain(kept)
                    .max_by_key(|kept| kept.chain_places);
            }
        }
        after = next;
        if after.is_none() {
            break;
        }
    }
    Ok(Some(match anybody_offers {
        true => kind.taken_by_none(kept),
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

async fn lost(ctx: &Ctx, node: Vec<u8>, limit: u64) -> Result<LostRuns, Error> {
    if halo_queue::placed_on(ctx, &node)?.is_some() {
        return Ok(LostRuns::Placed);
    }
    let hex = abi::hex(&node);
    let page = PageRequest {
        after: None,
        limit: Some(limit.clamp(1, u64::from(MAX_PAGE))),
    };
    let handed = halo_queue::pending_calls(ctx, &node, &page)?;
    let why = format!("node {hex} holds compute's placement no more");
    for Call { id, .. } in handed.items {
        halo_queue::untimed(ctx, id).await?;
        halo_queue::put_back(ctx, id, requeued(ctx, id, &hex, &why)).await?;
        hand_again(ctx, id).await?;
    }
    if halo_queue::off_the_list(ctx, &node)? {
        keep_offer(ctx, &node, None)?;
        AT_ONCE_SAID.remove(ctx, &node);
    }
    seat(ctx, &node)?;
    let stops = STOPS.range_of(ctx, &node, &page)?;
    for stop in &stops.items {
        STOPS.remove(ctx, stop);
    }
    Ok(LostRuns::Back {
        left: handed.next.is_some() | stops.next.is_some(),
    })
}

fn requeued(ctx: &QueryCtx, id: u64, node: &str, why: &str) -> Vec<u8> {
    let run = called(ctx, id);
    let note = Note {
        line: format!("{run} was lost by node {node} ({why}) and is queued again"),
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
        None => Err(not_found(format!(
            "no open run {id}: it ended, or never was"
        ))),
        Some(State::Queued(queued)) => {
            theirs(ctx, id, &queued.ask, &queued.requester)?;
            let run = run_of(&queued.ask)?;
            waiting_line(turn(&run)).remove(ctx, &(Kind::of(&run).key(), id));
            halo_queue::withdraw_saying(ctx, id, was_cancelled(id), cancelled_word).await
        }
        Some(State::Handed { call, .. }) => {
            theirs(ctx, id, &call.ask, &call.requester)?;
            cancelled(ctx, id).await
        }
    }
}

fn was_cancelled(id: u64) -> String {
    format!("run {id} was cancelled")
}

pub(crate) async fn cancelled(ctx: &Ctx, id: u64) -> Result<(), Error> {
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

pub fn kept_by_compute(policy: &ownership_contract::Policy, program: &str) -> bool {
    match &policy.write {
        ownership_contract::Writers::Listed(parties) => {
            parties.contains(&ownership_contract::Party::Program(program.to_owned()))
        }
        _ => false,
    }
}

fn writable(ctx: &QueryCtx, account: AccountNumber, files_kept: &[KeptFile]) -> Result<(), Error> {
    let program = ctx.env().program.clone();
    let ownership_program = ctx.env().role(abi::role::OWNERSHIP)?.clone();
    let mut admitted: Vec<String> = Vec::new();
    for file in files_kept {
        let asked = files_contract::Query::Guarded {
            path: file.path.clone(),
        };
        let answer = ctx.query_raw(files_contract::PROGRAM, abi::encode(&asked))?;
        let guard = match abi::decode(&answer).map_err(error_from)? {
            files_contract::Reply::Guarded(guard) => guard,
            _ => return Err(wrong_state("files answered Guarded with another reply")),
        };
        let Some(guard) = guard.filter(|guard| !admitted.contains(guard)) else {
            continue;
        };
        let asked = ownership_contract::Query::Effective {
            program: files_contract::PROGRAM.into(),
            key: files_contract::guard_key(&guard),
        };
        let answer = ctx.query_raw(ownership_program.clone(), abi::encode(&asked))?;
        let policy = match abi::decode(&answer).map_err(error_from)? {
            ownership_contract::Reply::Policy(policy) => policy,
            _ => {
                return Err(wrong_state(
                    "ownership answered Effective with another reply",
                ));
            }
        };
        let admits = match policy {
            Some(policy) => {
                let names_compute = kept_by_compute(&policy, &program);
                names_compute || halo_queue::admits(ctx, policy.id, account)?
            }
            None => true,
        };
        if !admits {
            return Err(unauthorized(format!(
                "account {account} may not write {}: the write list at {guard} leaves it out, so keep to a folder it may write or one whose write list names compute",
                file.path
            )));
        }
        admitted.push(guard);
    }
    Ok(())
}

async fn committed(
    ctx: &Ctx,
    id: u64,
    run: &Run,
    kept: &KeptFiles,
) -> Result<Option<BlobId>, Error> {
    if kept.files.is_empty() {
        return Ok(None);
    }
    let outside = (kept.files.iter()).find(|file| !within(&run.keep, &file.path));
    if let Some(file) = outside {
        return Err(unauthorized(format!(
            "{} is outside {}, the folder run {id} keeps to",
            file.path, run.keep
        )));
    }
    writable(ctx, run.account, &kept.files)?;
    let head = ctx.query_raw(
        files_contract::PROGRAM,
        abi::encode(&files_contract::Query::Head),
    )?;
    let base = match abi::decode(&head).map_err(error_from)? {
        files_contract::Reply::Head(row) => row.map(|row| row.id),
        _ => return Err(wrong_state("files answered Head with another reply")),
    };
    let commit = files_contract::Op::Commit {
        base,
        message: format!("compute run {id}: {}", kept.line),
        changes: puts(&kept.files),
    };
    let answer = ctx
        .call_raw(files_contract::PROGRAM, abi::encode(&commit))
        .await?;
    abi::decode(&answer).map(Some).map_err(error_from)
}

fn puts(files_kept: &[KeptFile]) -> Vec<files_contract::Change> {
    let put = |file: &KeptFile| files_contract::Change::Put {
        path: file.path.clone(),
        exec: file.exec,
        meta: Default::default(),
        content: files_contract::Content::Chunks {
            size: file.size,
            chunks: file.chunks.clone(),
        },
    };
    files_kept.iter().map(put).collect()
}

pub fn ended(
    id: u64,
    node: &[u8],
    keep: &str,
    kept: &KeptFiles,
    held_by_that_folder: &[Output],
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
            let its_out = kept.files.iter().any(|file| file.path != log);
            let its_blobs = !held_by_that_folder.is_empty();
            let lost = match its_out {
                true => "log and out were",
                false => "log was",
            };
            let and_blobs = match its_blobs {
                true => "; the blobs it put go too, held only while that folder stands",
                false => "",
            };
            let outcome = match kept.outcome {
                Outcome::Passed if its_out | its_blobs => Outcome::Errored,
                other => other,
            };
            let why = error.message;
            let how = &kept.line;
            let line = format!("{how}; its {lost} not kept in {keep}: {why}{and_blobs}");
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

async fn keep(
    ctx: &Ctx,
    id: u64,
    events: u64,
    kept: KeptFiles,
    expire: impl Fn(u64) -> Op,
) -> Result<(), Error> {
    let row =
        halo_queue::call_of(ctx, id)?.ok_or_else(|| not_found(format!("no open run {id}")))?;
    if row.node != ctx.env().signer()? {
        return Err(unauthorized(format!("run {id} is another node's")));
    }
    let run = run_of(&row.ask)?;
    let committed = committed(ctx, id, &run, &kept).await;
    let held_by_its_folder: &[Output] = match CHECK_OF.has(ctx, &id) {
        true => &[],
        false => kept.outputs.as_slice(),
    };
    let ended = ended(
        id,
        &row.node,
        &run.keep,
        &kept,
        held_by_its_folder,
        committed,
    );
    outputs::let_go_of_removed(ctx)?;
    outputs::hold(ctx, &run.keep, held_by_its_folder)?;
    checks::report(ctx, &row.requester, &run, &ended, &kept.outputs)?;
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
    let node = asked.node.as_deref();
    let ended = unanswered(
        event.id,
        node,
        Outcome::Errored,
        &wrong_state(refused.error),
    );
    SAID_ENDED.put(ctx, &event.id, &(ended.outcome, ended.line.clone()));
    checks::report(ctx, &asked.program, &asked.run, &ended, &[])
}

fn last_word(ctx: &ExecCtx, id: u64, answer: &mut Result<Vec<u8>, Error>) -> Option<Vec<u8>> {
    let untold = wrong_state("its node said nothing of how it ended");
    let why = answer.as_ref().err().unwrap_or(&untold);
    let asked = asked_by(ctx, id);
    let ended = unanswered(id, node_of(&asked), Outcome::Errored, why);
    if let Some(asked) = &asked {
        checks::report(ctx, &asked.program, &asked.run, &ended, &[]).ok()?;
    }
    closes(ctx, asked, ended, answer)
}

fn cancelled_word(ctx: &ExecCtx, id: u64, answer: &mut Result<Vec<u8>, Error>) -> Option<Vec<u8>> {
    let asked = asked_by(ctx, id);
    if let Some(asked) = &asked {
        checks::let_go(ctx, id, asked.run.account).ok()?;
    }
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
    ended: Ended,
    answer: &mut Result<Vec<u8>, Error>,
) -> Option<Vec<u8>> {
    let id = ended.run;
    let untold = asked.as_ref().is_some_and(|asked| asked.untold);
    let account = asked.map(|asked| asked.run.account);
    let said = SAID_ENDED.get(ctx, &id).ok()?;
    SAID_ENDED.remove(ctx, &id);
    let (outcome, line) = said
        .filter(|_| answer.is_ok())
        .unwrap_or_else(|| (ended.outcome, ended.line.clone()));
    let says_nothing = *answer == Ok(stream::end());
    if untold & says_nothing {
        let line = line.clone();
        *answer = Ok(told_whole(&Ended {
            outcome,
            line,
            ..ended.clone()
        }));
    }
    announce_end(ctx, id, account, outcome, line);
    answer.is_err().then(|| Told::Ended(ended).event())
}

/// An open run by its number: who asked it, what it is and the node it was handed to.
struct Asking {
    program: ProgramId,
    run: Run,
    node: Option<Vec<u8>>,
    untold: bool,
}

fn told_nothing(delivery: &Delivery) -> bool {
    matches!(delivery, Delivery::Events { deliver } if deliver.is_empty())
}

fn told_whole(ended: &Ended) -> Vec<u8> {
    abi::encode(&Response {
        status: 200,
        headers: vec![("content-type".to_owned(), "application/json".to_owned())],
        body: serde_json::to_vec(ended).unwrap_or_default(),
    })
}

fn asked_by(ctx: &QueryCtx, id: u64) -> Option<Asking> {
    let (program, ask, delivery, node) = match state(ctx, id).ok()?? {
        State::Queued(queued) => (queued.requester, queued.ask, queued.delivery, None),
        State::Handed { call, .. } => (call.requester, call.ask, call.delivery, Some(call.node)),
    };
    let run = run_of(&ask).ok()?;
    Some(Asking {
        program,
        run,
        node,
        untold: told_nothing(&delivery),
    })
}

fn node_of(asked: &Option<Asking>) -> Option<&[u8]> {
    asked.as_ref()?.node.as_deref()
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
    let Some(subscriptions) = subscriptions_contract::seated(ctx.env()) else {
        return;
    };
    let run = id.to_string();
    let Some(address) = ducklink::path(&ctx.env().program, &[RUN, &run]) else {
        return;
    };
    let announce = subscriptions_contract::Op::Announce(said(address));
    ctx.emit(subscriptions, &announce, ::program::Reply::Wanted);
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
        Op::Offer { offer: None, .. } => ("Withdraw this node's offer".to_owned(), Vec::new()),
        Op::Run { body, .. } => (
            "Ask for a confined run".to_owned(),
            vec![field("body", Value::count(body.len() as u64))],
        ),
        Op::Check(asked) => match asked {
            Asked::Offered(offer) => match offer.read() {
                Some(offer) => (
                    format!(
                        "Run check {}, {}'s {} at {}",
                        offer.check, offer.repo, offer.job, offer.commit
                    ),
                    vec![field("check", Value::count(offer.check))],
                ),
                None => ("Run a check that does not read".to_owned(), Vec::new()),
            },
            Asked::Withdrawn { check, .. } => (
                format!("Stop check {check}"),
                vec![field("check", Value::count(*check))],
            ),
        },
        Op::Cancel { id } => run(format!("Cancel run {id}"), *id),
        Op::Events(events) => (
            format!("Send {} events of runs", events.len()),
            vec![field("events", Value::count(events.len() as u64))],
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
                Some(runs) => format!("Run {runs} runs at once on node {}", abi::hex(node)),
                None => format!(
                    "Run compute's default runs at once on node {}",
                    abi::hex(node)
                ),
            },
            vec![field(
                "runs",
                Value::count(u64::from(runs.unwrap_or(AT_ONCE))),
            )],
        ),
        Op::Fill { node } => (
            format!(
                "Hand node {} the queued runs it has room for",
                abi::hex(node)
            ),
            Vec::new(),
        ),
        Op::Hear => (
            "Hear from halo each node that stops running compute".to_owned(),
            Vec::new(),
        ),
        Op::Stopped { id, .. } => run(format!("Say run {id} is stopped on its node"), *id),
        Op::Lost { node, limit } => (
            format!("Queue again up to {limit} runs of node {}", abi::hex(node)),
            vec![field("limit", Value::count(*limit))],
        ),
    };
    describe::Description { title, fields }
}
