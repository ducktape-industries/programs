//! The compute extension's chain side: a node's owner offers confined runs; compute hands each run to
//! the node with room whose offer and slot's terms take it, holding fewest, else queues it by kind till
//! a place frees and its account's turn comes; its node's beats, kept files and end answer it; Lost hands it again.
mod examples;
mod migrate;
#[cfg(test)]
mod tests;

use ::program::kernel::error_from;
use ::program::tools::Tools;
use ::program::{
    Awaiting, BlobId, Ctx, Error, ExecCtx, Program, ProgramId, QueryCtx, invalid, not_found,
    unauthorized, wrong_state,
};
use std::collections::BTreeMap;

use abi::role::halo::MAX_PAGE;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use halo_queue::claimed_owner;
use identity_contract::{self as identity, AccountNumber};
use serde_json::{Value, json};
use store::{Map, Set};

pub use contract::*;
pub use halo_queue::Terms;

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum State {
    Queued(Queued),
    Assigned { row: Row, stopping: bool },
    Handed { call: Call, stopping: bool },
}

#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    ::program::Ask,
    ::program::Described,
)]
#[ask(Compute)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    #[ask(Reply::Offer(Option<crate::Offer>))]
    #[tool_query(description = "A node's offer, or null.", example = crate::examples::offer)]
    Offer { node: Vec<u8> } = 0,
    #[ask(Reply::Offers(PageResponse<(Vec<u8>, crate::Offer)>))]
    #[tool_query(description = "Every node's offer by its key, a page at a time.", example = crate::examples::offers)]
    Offers { page: PageRequest } = 1,
    #[ask(Reply::Pending(PageResponse<Row>))]
    #[tool_query(description = "The runs handed to a node, before compute held handed runs with no expiry, that it has not ended, a page at a time; Handed answers every run handed to it.", example = crate::examples::pending)]
    Pending { node: Vec<u8>, page: PageRequest } = 3,
    #[ask(Reply::Run(Option<State>))]
    #[tool_query(description = "A run still open: queued, or handed to a node, with that node and whether it is stopping; null once it ended.", example = crate::examples::run)]
    Run { id: u64 } = 4,
    #[ask(Reply::Queued(PageResponse<crate::Queued>))]
    #[tool_query(description = "The runs waiting for a node with room whose slot takes them, oldest first, a page at a time.", example = crate::examples::queued)]
    Queued { page: PageRequest } = 5,
    #[ask(Reply::Terms(crate::Terms))]
    #[tool_query(description = "The terms the placement ACL or the vote rules on a node's compute slot: the labels a want names it by, whether it takes only a want naming one of them, and the accounts that may call it; none ruled reads as no labels, open to anyone.", example = crate::examples::terms)]
    Terms { node: Vec<u8> } = 6,
    #[ask(Reply::Handed(PageResponse<Call>))]
    #[tool_query(description = "The runs handed to a node that it has not ended, a page at a time.", example = crate::examples::handed)]
    Handed { node: Vec<u8>, page: PageRequest } = 8,
    #[ask(Reply::AtOnce(u32))]
    #[tool_query(description = "How many runs a node's compute slot runs at once: what its owner said with AtOnce, else 8.", example = crate::examples::at_once)]
    AtOnce { node: Vec<u8> } = 10,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Offer(Option<Offer>) = 0,
    Offers(PageResponse<(Vec<u8>, Offer)>) = 1,
    Pending(PageResponse<Row>) = 3,
    Run(Option<State>) = 4,
    Queued(PageResponse<Queued>) = 5,
    Terms(Terms) = 6,
    Handed(PageResponse<Call>) = 8,
    AtOnce(u32) = 10,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct OwnersOffer {
    pub owner: AccountNumber,
    pub offer: Offer,
}

pub const OFFERS: Map<Vec<u8>, OwnersOffer> = Map::new("offers/");
pub const STOPPING: Set<u64> = Set::new("stopping/");
pub const AT_ONCE_SAID: Map<Vec<u8>, OwnersAtOnce> = Map::new("at_once/");
pub const WAITING: Set<(Vec<u8>, u64)> = Set::new("waiting/");
pub const AHEAD: Set<(Vec<u8>, u64)> = Set::new("ahead/");
pub const ROOMS: Set<(u64, Vec<u8>)> = Set::new("rooms/");
pub const ROOM_OF: Map<Vec<u8>, u64> = Map::new("room_of/");

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct OwnersAtOnce {
    pub owner: AccountNumber,
    pub runs: u32,
}

pub struct Compute;

impl Program for Compute {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;

    const TABLES: &'static [::program::schema::Table] = &[
        OFFERS.table(),
        STOPPING.table(),
        migrate::OFFERED.table(),
        migrate::UNREPORTED.table(),
        AT_ONCE_SAID.table(),
        WAITING.table(),
        ROOMS.table(),
        ROOM_OF.table(),
        AHEAD.table(),
    ];

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        match query {
            Query::Offer { node } => Ok(Reply::Offer(honoured(ctx, &node)?)),
            Query::Offers { page } => {
                let page = page.bounded(u64::from(MAX_PAGE));
                let found = OFFERS.range(ctx, &page)?;
                let mut items = Vec::with_capacity(found.items.len());
                for (node, made) in found.items {
                    if claimed_owner(ctx, &node)? == Some(made.owner) {
                        items.push((node, made.offer));
                    }
                }
                Ok(Reply::Offers(PageResponse {
                    height: found.height,
                    items,
                    next: found.next,
                }))
            }
            Query::Pending { node, page } => {
                Ok(Reply::Pending(halo_queue::pending(ctx, &node, &page)?))
            }
            Query::Run { id } => Ok(Reply::Run(state(ctx, id)?)),
            Query::Queued { page } => Ok(Reply::Queued(halo_queue::queued(ctx, &page)?)),
            Query::Terms { node } => Ok(Reply::Terms(halo_queue::terms_on(ctx, &node)?)),
            Query::Handed { node, page } => {
                Ok(Reply::Handed(halo_queue::pending_calls(ctx, &node, &page)?))
            }
            Query::AtOnce { node } => Ok(Reply::AtOnce(at_once(ctx, &node)?)),
        }
    }
}

impl Awaiting for Compute {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        let named = runs_named(&op);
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
                if every == 0 {
                    return Err(invalid(
                        "a run beats every so many milliseconds, more than 0",
                    ));
                }
                if segments(&keep).is_none() {
                    return Err(invalid(format!(
                        "a run keeps to an absolute files folder, like /shared/jobs/J-1-x/runs/r1, not {keep:?}"
                    )));
                }
                let run = Run {
                    account: asker(&ctx)?,
                    body,
                    want,
                    every,
                    keep,
                };
                let unheld = match toolchain_of(&run) {
                    Some(named) if !held_by_an_offer(&ctx, &named)? => Some(named),
                    _ => None,
                };
                if let Some(named) = unheld {
                    return Err(invalid(format!(
                        "no node's offer holds toolchain {named:?}, so no node would take this run: compute's Offers names the toolchains offered"
                    )));
                }
                let node = roomiest(&ctx, &Kind::of(&run))?;
                let queue = halo_queue::Queue {
                    ask: abi::encode(&run),
                    delivery: Delivery::Events { deliver },
                    wait,
                    unclaimed: unclaimed.filter(|_| node.is_none()),
                };
                let id = halo_queue::queue(&ctx, queue, expiring).await?;
                let line = format!("compute accepted run {id}");
                let accepted = json!({ "line": line, "accepted": { "run": id } });
                halo_queue::tell_queued(&ctx, id, event("note", &accepted.to_string()))?;
                handed_to(&ctx, id, &run, node).await
            }
            Op::Cancel { id } => cancel(&ctx, id).await,
            Op::Events(events) => {
                halo_queue::events_saying(&ctx, events, expiring, last_word).await
            }
            Op::Kept { .. } => Err(invalid(
                "Kept says no file's mode: a node says how a run ended with KeptFiles",
            )),
            Op::KeptFiles { id, events, kept } => keep(&ctx, id, events, kept, expiring).await,
            Op::End { id, events, end } => {
                halo_queue::end_saying(&ctx, id, events, end, last_word).await
            }
            Op::Expire { id } => expired(&ctx, id),
            Op::Requeue { id, why } => requeue(&ctx, id, why).await,
            Op::Lost { node, limit } => {
                let lost = lost(&ctx, node.clone(), limit).await?;
                ctx.set_return_data(abi::encode(&lost));
                let left = lost == LostRuns::Back { left: true };
                halo_queue::lost_on(&ctx, left, &Op::Lost { node, limit }).await
            }
            Op::Hear => {
                let lost = Op::Lost {
                    node: Vec::new(),
                    limit: 0,
                };
                halo_queue::hear_lost(&ctx, &lost)
            }
            Op::Migrate { rows, limit } => {
                let next = migrate::migrate(&ctx, rows, limit)?;
                ctx.set_return_data(abi::encode(&next));
                Ok(())
            }
            Op::AtOnce { node, runs } => {
                said_at_once(&ctx, &node, runs)?;
                fill(&ctx, &node).await
            }
            Op::Fill { node } => fill(&ctx, &node).await,
        };
        acted?;
        freed(&ctx, held).await
    }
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
    waiting_line(goes_ahead(&run)).remove(ctx, &(Kind::of(&run).key(), id));
    halo_queue::expire_saying(ctx, id, last_word)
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
            "only node {}'s owner, account {owner}, offers its runs",
            abi::hex(&node)
        )));
    }
    migrate::OFFERED.remove(ctx, &node);
    let Some(offer) = offer else {
        OFFERS.remove(ctx, &node);
        return Ok(());
    };
    OFFERS.put(ctx, &node, &OwnersOffer { owner, offer });
    Ok(())
}

fn honoured(ctx: &QueryCtx, node: &[u8]) -> Result<Option<Offer>, Error> {
    let Some(made) = OFFERS.get(ctx, &node.to_vec())? else {
        return Ok(None);
    };
    let current = claimed_owner(ctx, node)? == Some(made.owner);
    Ok(current.then_some(made.offer))
}

fn run_of(ask: &[u8]) -> Result<Run, Error> {
    abi::decode(ask).map_err(error_from)
}

fn body_of(run: &Run) -> Value {
    serde_json::from_slice(&run.body).unwrap_or_default()
}

fn toolchain_of(run: &Run) -> Option<String> {
    body_of(run)["toolchain"].as_str().map(str::to_owned)
}

fn goes_ahead(run: &Run) -> bool {
    body_of(run)["ahead"].as_bool().unwrap_or_default()
}

fn waiting_line(ahead: bool) -> Set<(Vec<u8>, u64)> {
    match ahead {
        true => AHEAD,
        false => WAITING,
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
            toolchain: toolchain_of(run),
        }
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
        let Some(offer) = honoured(ctx, node)? else {
            return Ok(None);
        };
        let Some(slot) = halo_queue::placed_on(ctx, node)? else {
            return Ok(None);
        };
        let terms = halo_queue::terms_of(ctx, slot.id)?;
        Ok(Some(Taker { offer, terms }))
    }

    fn takes(&self, kind: &Kind) -> bool {
        let holds_it = holds(&self.offer, kind.toolchain.as_deref());
        holds_it & self.terms.takes(&kind.labels, Some(kind.account))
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
            "only node {}'s owner, account {owner}, says how many runs it runs at once",
            abi::hex(node)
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

    fn free(&self) -> bool {
        self.held < self.runs
    }
}

fn seat(ctx: &ExecCtx, node: &[u8]) -> Result<(), Error> {
    let node = node.to_vec();
    if let Some(held) = ROOM_OF.get(ctx, &node)? {
        ROOMS.remove(ctx, &(held, node.clone()));
        ROOM_OF.remove(ctx, &node);
    }
    let Some(room) = Room::of(ctx, &node)? else {
        return Ok(());
    };
    if room.free() {
        ROOMS.insert(ctx, &(room.held, node.clone()));
        ROOM_OF.put(ctx, &node, &room.held);
    }
    Ok(())
}

fn roomiest(ctx: &QueryCtx, kind: &Kind) -> Result<Option<Vec<u8>>, Error> {
    let mut rooms = ROOMS.prefix_of(&());
    loop {
        let page = ROOMS.scan(ctx, rooms.clone().limit(u64::from(MAX_PAGE)))?;
        let Some(last) = page.last() else {
            return Ok(None);
        };
        rooms = rooms.after(ROOMS.key(last));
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
            halo_queue::assign_untimed(ctx, id, node.clone()).await?;
            seat(ctx, &node)
        }
        None => {
            waiting_line(goes_ahead(run)).insert(ctx, &(Kind::of(run).key(), id));
            Ok(())
        }
    }
}

async fn hand_again(ctx: &Ctx, id: u64) -> Result<(), Error> {
    let Some(queued) = halo_queue::waiting(ctx, id)? else {
        return Ok(());
    };
    hand(ctx, id, &run_of(&queued.ask)?).await
}

async fn fill(ctx: &Ctx, node: &[u8]) -> Result<(), Error> {
    if let Some(mut room) = Room::of(ctx, node)? {
        let mut holders = match room.free() {
            true => holders(ctx, node)?,
            false => BTreeMap::new(),
        };
        while room.free() {
            let Some(next) = next_taken(ctx, &room.taker, &holders)? else {
                break;
            };
            waiting_line(next.ahead).remove(ctx, &(next.kind, next.id));
            halo_queue::assign_untimed(ctx, next.id, node.to_vec()).await?;
            room.held += 1;
            *holders.entry(next.account).or_default() += 1;
        }
    }
    seat(ctx, node)
}

fn holders(ctx: &QueryCtx, node: &[u8]) -> Result<BTreeMap<AccountNumber, u64>, Error> {
    let mut holders = BTreeMap::new();
    let mut after = None;
    loop {
        let page = PageRequest { after, limit: None };
        let calls = halo_queue::pending_calls(ctx, node, &page)?;
        for call in &calls.items {
            *holders.entry(run_of(&call.ask)?.account).or_default() += 1;
        }
        after = calls.next;
        if after.is_none() {
            return Ok(holders);
        }
    }
}

struct Waits {
    account: AccountNumber,
    ahead: bool,
    kind: Vec<u8>,
    id: u64,
}

fn next_taken(
    ctx: &QueryCtx,
    taker: &Taker,
    holders: &BTreeMap<AccountNumber, u64>,
) -> Result<Option<Waits>, Error> {
    let mut firsts = first_taken_of_each_kind(ctx, taker, true)?;
    firsts.extend(first_taken_of_each_kind(ctx, taker, false)?);
    let mut waiting_since: BTreeMap<AccountNumber, u64> = BTreeMap::new();
    for first in &firsts {
        let oldest = waiting_since.entry(first.account).or_insert(first.id);
        *oldest = first.id.min(*oldest);
    }
    Ok(firsts.into_iter().min_by_key(|first| {
        let holds = holders.get(&first.account).copied().unwrap_or_default();
        (holds, waiting_since[&first.account], !first.ahead, first.id)
    }))
}

fn first_taken_of_each_kind(
    ctx: &QueryCtx,
    taker: &Taker,
    ahead: bool,
) -> Result<Vec<Waits>, Error> {
    let line = waiting_line(ahead);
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
                ahead,
                kind: key,
                id,
            });
        }
    }
}

fn held_by_an_offer(ctx: &QueryCtx, toolchain: &str) -> Result<bool, Error> {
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
    if STOPPING.has(ctx, &id) {
        let cut = End::Cut(format!(
            "run {id} was cancelled and its node lost it: {why}"
        ));
        return halo_queue::end_saying(ctx, id, 0, cut, last_word).await;
    }
    let hex = abi::hex(&node);
    halo_queue::requeue(ctx, id, requeued(id, &hex, &why)).await?;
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
        if STOPPING.has(ctx, &id) {
            let cut = format!("run {id} was cancelled and its node lost it: {why}");
            halo_queue::cut_saying(ctx, id, cut, last_word).await?;
            continue;
        }
        halo_queue::put_back(ctx, id, requeued(id, &hex, &why)).await?;
        hand_again(ctx, id).await?;
    }
    seat(ctx, &node)?;
    Ok(LostRuns::Back {
        left: handed.next.is_some(),
    })
}

fn requeued(id: u64, node: &str, why: &str) -> Vec<u8> {
    let line = format!("run {id} was lost by node {node} ({why}) and is queued again");
    let told = json!({
        "line": line,
        "requeued": { "run": id, "node": node, "why": why },
    });
    event("note", &told.to_string())
}

fn state(ctx: &QueryCtx, id: u64) -> Result<Option<State>, Error> {
    if let Some(queued) = halo_queue::waiting(ctx, id)? {
        return Ok(Some(State::Queued(queued)));
    }
    let stopping = STOPPING.has(ctx, &id);
    if let Some(row) = halo_queue::row(ctx, id)? {
        return Ok(Some(State::Assigned { row, stopping }));
    }
    let handed = halo_queue::call_of(ctx, id)?;
    Ok(handed.map(|call| State::Handed { call, stopping }))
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
            "run {id} is account {}'s, asked through {requester}: only they cancel it",
            run.account
        ))),
    }
}

async fn cancel(ctx: &Ctx, id: u64) -> Result<(), Error> {
    match state(ctx, id)? {
        None => Err(not_found(format!("no open run {id}"))),
        Some(State::Queued(queued)) => {
            theirs(ctx, id, &queued.ask, &queued.requester)?;
            STOPPING.insert(ctx, &id);
            let run = run_of(&queued.ask)?;
            waiting_line(goes_ahead(&run)).remove(ctx, &(Kind::of(&run).key(), id));
            let reason = format!("run {id} was cancelled");
            halo_queue::withdraw_saying(ctx, id, reason, last_word).await
        }
        Some(State::Assigned { row, .. }) => {
            theirs(ctx, id, &row.ask, &row.requester)?;
            STOPPING.insert(ctx, &id);
            Ok(())
        }
        Some(State::Handed { call, .. }) => {
            theirs(ctx, id, &call.ask, &call.requester)?;
            STOPPING.insert(ctx, &id);
            Ok(())
        }
    }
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

pub fn kept_by_compute(policy: &ownership::Policy, program: &str) -> bool {
    match &policy.write {
        ownership::Writers::Listed(parties) => {
            parties.contains(&ownership::Party::Program(program.to_owned()))
        }
        _ => false,
    }
}

fn writable(ctx: &QueryCtx, account: AccountNumber, files_kept: &[KeptFile]) -> Result<(), Error> {
    let program = ctx.env().program.clone();
    let ownership_program = ctx.env().role(abi::role::OWNERSHIP)?.clone();
    let mut admitted: Vec<String> = Vec::new();
    for file in files_kept {
        let asked = files::Query::Guarded {
            path: file.path.clone(),
        };
        let answer = ctx.query_raw(files::PROGRAM, abi::encode(&asked))?;
        let guard = match abi::decode(&answer).map_err(error_from)? {
            files::Reply::Guarded(guard) => guard,
            _ => return Err(wrong_state("files answered Guarded with another reply")),
        };
        let Some(guard) = guard.filter(|guard| !admitted.contains(guard)) else {
            continue;
        };
        let asked = ownership::Query::Effective {
            program: files::PROGRAM.into(),
            key: files::guard_key(&guard),
        };
        let answer = ctx.query_raw(ownership_program.clone(), abi::encode(&asked))?;
        let policy = match abi::decode(&answer).map_err(error_from)? {
            ownership::Reply::Policy(policy) => policy,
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
                "account {account} may not write {}: the write list at {guard} leaves it out",
                file.path
            )));
        }
        admitted.push(guard);
    }
    Ok(())
}

async fn committed(ctx: &Ctx, id: u64, run: &Run, kept: &KeptFiles) -> Result<BlobId, Error> {
    let outside = (kept.files.iter()).find(|file| !within(&run.keep, &file.path));
    if let Some(file) = outside {
        return Err(unauthorized(format!(
            "{} is outside {}, the folder run {id} keeps to",
            file.path, run.keep
        )));
    }
    writable(ctx, run.account, &kept.files)?;
    let head = ctx.query_raw(files::PROGRAM, abi::encode(&files::Query::Head))?;
    let base = match abi::decode(&head).map_err(error_from)? {
        files::Reply::Head(row) => row.map(|row| row.id),
        _ => return Err(wrong_state("files answered Head with another reply")),
    };
    let commit = files::Op::Commit {
        base,
        message: format!("compute run {id}: {}", kept.line),
        changes: puts(&kept.files),
    };
    let answer = ctx.call_raw(files::PROGRAM, abi::encode(&commit)).await?;
    abi::decode(&answer).map_err(error_from)
}

fn puts(files_kept: &[KeptFile]) -> Vec<files::Change> {
    let put = |file: &KeptFile| files::Change::Put {
        path: file.path.clone(),
        exec: file.exec,
        meta: Default::default(),
        content: files::Content::Chunks {
            size: file.size,
            chunks: file.chunks.clone(),
        },
    };
    files_kept.iter().map(put).collect()
}

pub fn blob_json(id: &BlobId) -> Value {
    match id {
        BlobId::Sha256(digest) => json!({ "sha256": abi::hex(digest) }),
        BlobId::Sha1(digest) => json!({ "sha1": abi::hex(digest) }),
    }
}

pub fn word(outcome: Outcome) -> &'static str {
    match outcome {
        Outcome::Passed => "passed",
        Outcome::Failed => "failed",
        Outcome::Errored => "errored",
        Outcome::Cancelled => "cancelled",
    }
}

pub fn ended(id: u64, keep: &str, kept: &KeptFiles, committed: Result<BlobId, Error>) -> Value {
    let (said, line, outcome) = match committed {
        Ok(snapshot) => (
            json!({ "path": keep, "snapshot": blob_json(&snapshot) }),
            kept.line.clone(),
            kept.outcome,
        ),
        Err(error) => (
            Value::Null,
            format!(
                "{}; its log and out were not kept in {}: {}",
                kept.line, keep, error.message
            ),
            match kept.outcome {
                Outcome::Passed => Outcome::Errored,
                other => other,
            },
        ),
    };
    let outputs: Vec<Value> = (kept.outputs.iter())
        .map(|output| {
            json!({ "path": output.path, "blob": blob_json(&output.blob), "size": output.size })
        })
        .collect();
    json!({
        "run": id,
        "outcome": word(outcome),
        "exit_code": kept.exit_code,
        "line": format!("run {id} ended: {line}"),
        "tail": kept.tail,
        "kept": said,
        "outputs": match outputs.is_empty() {
            true => Value::Null,
            false => Value::Array(outputs),
        },
    })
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
    let data = event("ended", &ended(id, &run.keep, &kept, committed).to_string());
    let at = events.max(halo_queue::stream_next(ctx, id)?);
    let said = Event { id, seq: at, data };
    halo_queue::events_saying(ctx, vec![said], expire, last_word).await?;
    let end = End::Complete(stream_end());
    halo_queue::end_saying(ctx, id, at + 1, end, last_word).await
}

fn last_word(ctx: &ExecCtx, id: u64, answer: &Result<Vec<u8>, Error>) -> Option<Vec<u8>> {
    let cancelled = STOPPING.has(ctx, &id);
    STOPPING.remove(ctx, &id);
    let Err(why) = answer else {
        return None;
    };
    let outcome = match cancelled {
        true => Outcome::Cancelled,
        false => Outcome::Errored,
    };
    Some(event("ended", &unanswered(id, outcome, why).to_string()))
}

pub fn unanswered(id: u64, outcome: Outcome, why: &Error) -> Value {
    json!({
        "run": id,
        "outcome": word(outcome),
        "exit_code": Value::Null,
        "line": format!("run {id} ended: {}", why.message),
        "tail": Value::Null,
        "kept": Value::Null,
        "outputs": Value::Null,
    })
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
        Op::Cancel { id } => run(format!("Cancel run {id}"), *id),
        Op::Events(events) => (
            format!("Send {} events of runs", events.len()),
            vec![field("events", Value::count(events.len() as u64))],
        ),
        Op::Kept { id, .. } => run(
            format!("Keep how run {id} ended, with no modes (refused)"),
            *id,
        ),
        Op::KeptFiles { id, .. } => run(format!("Keep how run {id} ended"), *id),
        Op::End { id, .. } => run(format!("End run {id}'s stream"), *id),
        Op::Expire { id } => run(format!("Expire run {id}"), *id),
        Op::Requeue { id, .. } => run(format!("Put lost run {id} back in the queue"), *id),
        Op::Migrate { limit, .. } => (
            format!(
                "Recode at most {limit} offers or runs kept in the old shape, drop start reports left or index queued runs"
            ),
            vec![field("limit", Value::count(u64::from(*limit)))],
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
        Op::Lost { node, limit } => (
            format!("Queue again up to {limit} runs of node {}", abi::hex(node)),
            vec![field("limit", Value::count(*limit))],
        ),
    };
    describe::Description { title, fields }
}
