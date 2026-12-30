//! One queue of requests a program's halo placements answer: a program's call parks on a ticket, named to a placed node or queued
//! until one claims it or its program assigns it, and ends by that node's answer or end, its placement going, a withdrawal or the wait
//! its caller named. A program that streams here answers every `reply` Ok: an event its caller refuses is passed over and undoes nothing.
mod holds;
mod state;
#[cfg(test)]
mod tests;

use ::program::kernel::error_from;
use ::program::{
    Cause, Ctx, Error, ExecCtx, Origin, ProgramId, QueryCtx, Reply, Ticket, decoded, invalid,
    not_found, unauthorized, unexpected_reply, wrong_state,
};
use abi::open::Open as Shared;
use abi::role::halo::{
    Event as Handed, FOLLOW, FollowAsk, MAX_PAGE, Placement, SUBMIT, Seeding, Share,
};
use abi::role::halo::{QUERY, QueryAsk};
use awaits_contract::Resolve as _;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use halo::{Query as HaloQuery, Reply as HaloReply};
pub use halo::{Terms, claimed_owner, letting, node_label, signed_by_an_account_or_node};
use scheduler_contract::EntryId;
use scheduler_contract::Schedule as _;
use store::{PageRequest, PageResponse};

use state::{
    ASSIGNED, CALLS, COUNT, DELIVERING, EARLY, EXPIRIES, HeldCall, NAMES, QUEUED, REQUESTS,
    STREAMS, Stored, Stream, WAIT, Waiting,
};

pub use holds::hold;
pub use state::TABLES;

pub const EXPIRED: &str = "queue_expired";
pub const NO_EXPIRY: EntryId = EntryId::MAX;

const NO_WAIT: u64 = 0;
const NAMED: &str = "named";

pub use pending_trait::{CUT, Delivery, Event, NODE_LOST, REJOINED, WITHDRAWN, stream};

/// What is told as a call closes, beside its answer, which this may still put in the program's words.
pub type LastWord = fn(&ExecCtx, u64, &mut Result<Vec<u8>, Error>) -> Option<Vec<u8>>;

fn no_last_word(_: &ExecCtx, _: u64, _: &mut Result<Vec<u8>, Error>) -> Option<Vec<u8>> {
    None
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Asked {
    pub ask: Vec<u8>,
    pub node: Vec<u8>,
    pub delivery: Delivery,
    pub wait: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Row {
    pub id: u64,
    pub requester: ProgramId,
    pub ask: Vec<u8>,
    pub node: Vec<u8>,
    pub delivery: Delivery,
    pub assigned: u64,
    pub expiry: EntryId,
}

impl Row {
    pub fn of(call: Call, expiry: EntryId) -> Row {
        Row {
            id: call.id,
            requester: call.requester,
            ask: call.ask,
            node: call.node,
            delivery: call.delivery,
            assigned: call.assigned,
            expiry,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Call {
    pub id: u64,
    pub requester: ProgramId,
    pub ask: Vec<u8>,
    pub node: Vec<u8>,
    pub delivery: Delivery,
    pub assigned: u64,
}

impl From<Row> for Call {
    fn from(row: Row) -> Call {
        Call {
            id: row.id,
            requester: row.requester,
            ask: row.ask,
            node: row.node,
            delivery: row.delivery,
            assigned: row.assigned,
        }
    }
}

enum Open {
    Timed(Stored),
    Untimed(HeldCall),
}

impl Open {
    fn call(&self) -> Call {
        match self {
            Open::Timed(stored) => Call::from(stored.row.clone()),
            Open::Untimed(held) => held.call.clone(),
        }
    }

    fn node(&self) -> &[u8] {
        match self {
            Open::Timed(stored) => &stored.row.node,
            Open::Untimed(held) => &held.call.node,
        }
    }

    fn requester(&self) -> &ProgramId {
        match self {
            Open::Timed(stored) => &stored.row.requester,
            Open::Untimed(held) => &held.call.requester,
        }
    }

    fn delivery(&self) -> &Delivery {
        match self {
            Open::Timed(stored) => &stored.row.delivery,
            Open::Untimed(held) => &held.call.delivery,
        }
    }

    fn assigned(&self) -> u64 {
        match self {
            Open::Timed(stored) => stored.row.assigned,
            Open::Untimed(held) => held.call.assigned,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Queue {
    pub ask: Vec<u8>,
    pub delivery: Delivery,
    pub wait: Option<u64>,
    pub unclaimed: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Queued {
    pub id: u64,
    pub requester: ProgramId,
    pub ask: Vec<u8>,
    pub delivery: Delivery,
    pub made: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Answer {
    Output(Vec<u8>),
    Failed(String),
    Lost(String),
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum End {
    Complete(Vec<u8>),
    Cut(String),
    Lost(String),
}

pub fn expiry_height(made: u64, wait: u64) -> Result<u64, Error> {
    if wait == 0 {
        return Err(invalid("a request waits at least one block"));
    }
    made.checked_add(wait).ok_or_else(|| {
        invalid(format!(
            "a wait of {wait} blocks from height {made} passes the last height: reduce the wait"
        ))
    })
}

pub fn owner_of(ctx: &QueryCtx, node: &[u8]) -> Result<u64, Error> {
    claimed_owner(ctx, node)?.ok_or_else(|| {
        wrong_state(format!(
            "node {} is not listed in halo or no account has claimed it",
            abi::hex(node)
        ))
    })
}

/// Off halo's list a computer is gone for good, and what a program keeps of it goes with it.
pub fn off_the_list(ctx: &QueryCtx, node: &[u8]) -> Result<bool, Error> {
    Ok(on_the_list(ctx, node)?.is_none())
}

fn on_the_list(ctx: &QueryCtx, node: &[u8]) -> Result<Option<halo::Node>, Error> {
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    let asked = HaloQuery::Node { key: node.to_vec() };
    let answer = ctx.query_raw(halo, abi::encode(&asked))?;
    match abi::decode(&answer).map_err(error_from)? {
        HaloReply::Node(listed) => Ok(listed),
        _ => Err(wrong_state("halo answered Node with another reply")),
    }
}

pub fn admits(ctx: &QueryCtx, policy: u64, account: u64) -> Result<bool, Error> {
    let program = ctx.env().role(abi::role::OWNERSHIP)?.clone();
    let asked = ownership::Query::Admits { policy, account };
    let answer = ctx.query_raw(program, abi::encode(&asked))?;
    match abi::decode(&answer).map_err(error_from)? {
        ownership::Reply::Admits(admits) => Ok(admits),
        _ => Err(wrong_state("ownership answered Admits with another reply")),
    }
}

pub fn placed_on(ctx: &QueryCtx, node: &[u8]) -> Result<Option<Placement>, Error> {
    let me = ctx.env().program.clone();
    placed_as(ctx, node, &me)
}

pub fn placed_as(ctx: &QueryCtx, node: &[u8], program: &str) -> Result<Option<Placement>, Error> {
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    let asked = HaloQuery::SlotOf {
        program: program.to_owned(),
        node: node.to_vec(),
    };
    let answer = ctx.query_raw(halo, abi::encode(&asked))?;
    match abi::decode(&answer).map_err(error_from)? {
        HaloReply::SlotOf(slot) => Ok(slot),
        _ => Err(wrong_state("halo answered SlotOf with another reply")),
    }
}

pub async fn request<O: BorshSerialize>(
    ctx: &Ctx,
    asked: Asked,
    expire: impl Fn(u64) -> O,
) -> Result<u64, Error> {
    let requester = called(ctx)?;
    let wait = kept_wait(asked.wait)?;
    let id = next_id(ctx)?;
    let call = Call {
        id,
        requester,
        ask: asked.ask,
        node: asked.node,
        delivery: asked.delivery,
        assigned: ctx.env().height,
    };
    if let Some(key) = delivering_key(ctx, &call.requester, &call.delivery)? {
        DELIVERING.insert(ctx, &(key, id));
    }
    let expiry = expiring(ctx, id, wait, expire).await?;
    let ticket = ctx.defer()?;
    opened_to(ctx, call, ticket, wait, expiry);
    Ok(id)
}

fn kept_wait(wait: Option<u64>) -> Result<u64, Error> {
    match wait {
        Some(NO_WAIT) => Err(invalid("a request waits at least one block")),
        Some(wait) => Ok(wait),
        None => Ok(NO_WAIT),
    }
}

async fn expiring<O: BorshSerialize>(
    ctx: &Ctx,
    id: u64,
    wait: u64,
    expire: impl Fn(u64) -> O,
) -> Result<Option<EntryId>, Error> {
    match wait {
        NO_WAIT => Ok(None),
        wait => scheduled(ctx, id, wait, expire).await.map(Some),
    }
}

fn opened_to(ctx: &ExecCtx, call: Call, ticket: Ticket, wait: u64, expiry: Option<EntryId>) {
    let id = call.id;
    ASSIGNED.insert(ctx, &(call.node.clone(), id));
    match expiry {
        Some(expiry) => {
            let row = Row::of(call, expiry);
            REQUESTS.put(ctx, &id, &Stored { row, ticket, wait });
        }
        None => CALLS.put(ctx, &id, &HeldCall { call, ticket }),
    }
}

pub fn slots(
    ctx: &QueryCtx,
    after: Option<Vec<u8>>,
    limit: u32,
) -> Result<(Vec<Placement>, Option<Vec<u8>>), Error> {
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    let asked = HaloQuery::SlotsOf {
        program: ctx.env().program.clone(),
        after,
        limit: Some(limit),
    };
    let answer = ctx.query_raw(halo, abi::encode(&asked))?;
    let HaloReply::SlotsOf {
        placements, next, ..
    } = abi::decode(&answer).map_err(error_from)?
    else {
        return Err(wrong_state("halo answered SlotsOf with another reply"));
    };
    Ok((placements, next))
}

pub async fn untimed(ctx: &Ctx, id: u64) -> Result<(), Error> {
    let Some(stored) = stored_at(ctx, id)? else {
        return Ok(());
    };
    let entry = expiry_of(ctx, &stored.row)?;
    if to_run(ctx, entry)? {
        ctx.cancel(entry).await?;
    }
    REQUESTS.remove(ctx, &id);
    EXPIRIES.remove(ctx, &id);
    let Stored { row, ticket, .. } = stored;
    let call = Call::from(row);
    CALLS.put(ctx, &id, &HeldCall { call, ticket });
    Ok(())
}

// Whether a booked expiry is still to run: not the run this op comes in, nor one that ran and was
// refused, as it is once its program no longer takes the op an earlier build booked.
fn to_run(ctx: &QueryCtx, entry: EntryId) -> Result<bool, Error> {
    let running = matches!(ctx.env().cause, Cause::Scheduled { entry: due } if due == entry);
    if running {
        return Ok(false);
    }
    let scheduler = ctx.env().role(abi::role::SCHEDULER)?.clone();
    let asked = scheduler_contract::Query::Entry { id: entry };
    match ctx.query::<_, scheduler_contract::Reply>(&scheduler, &asked)? {
        scheduler_contract::Reply::Entry(kept) => {
            Ok(kept.is_some_and(|kept| kept.receipt.is_none()))
        }
        other => Err(unexpected_reply(&scheduler, "Entry", &other)),
    }
}

pub async fn queue<O: BorshSerialize>(
    ctx: &Ctx,
    queue: Queue,
    expire: impl Fn(u64) -> O,
) -> Result<u64, Error> {
    queue_to(ctx, queue, None, expire).await
}

pub async fn queue_untimed(ctx: &Ctx, ask: Vec<u8>, delivery: Delivery) -> Result<u64, Error> {
    let queue = Queue {
        ask,
        delivery,
        wait: None,
        unclaimed: None,
    };
    let never_expires = |_| ();
    queue_to(ctx, queue, None, never_expires).await
}

pub async fn queue_to<O: BorshSerialize>(
    ctx: &Ctx,
    queue: Queue,
    node: Option<Vec<u8>>,
    expire: impl Fn(u64) -> O,
) -> Result<u64, Error> {
    let requester = called(ctx)?;
    let made = ctx.env().height;
    let wait = kept_wait(queue.wait)?;
    let id = next_id(ctx)?;
    if let Some(node) = node {
        let expiry = expiring(ctx, id, wait, expire).await?;
        let ticket = ctx.defer()?;
        if let Some(key) = delivering_key(ctx, &requester, &queue.delivery)? {
            DELIVERING.insert(ctx, &(key, id));
        }
        let call = Call {
            id,
            requester,
            ask: queue.ask,
            node,
            delivery: queue.delivery,
            assigned: made,
        };
        opened_to(ctx, call, ticket, wait, expiry);
        return Ok(id);
    }
    let expiry = match queue.unclaimed {
        Some(unclaimed) => Some(scheduled(ctx, id, unclaimed, expire).await?),
        None => None,
    };
    let ticket = ctx.defer()?;
    if let Some(key) = delivering_key(ctx, &requester, &queue.delivery)? {
        DELIVERING.insert(ctx, &(key, id));
    }
    let queued = Queued {
        id,
        requester,
        ask: queue.ask,
        delivery: queue.delivery,
        made,
    };
    let waiting = Waiting {
        queued,
        ticket,
        wait,
        expiry,
    };
    joins(ctx, id, &waiting)?;
    Ok(id)
}

pub fn how_many_wait(ctx: &QueryCtx) -> Result<u64, Error> {
    match WAIT.get(ctx)? {
        Some(many) => Ok(many),
        None => Ok(QUEUED.all(ctx)?.len() as u64),
    }
}

pub fn counts_anew(ctx: &ExecCtx) {
    WAIT.remove(ctx);
}

fn joins(ctx: &ExecCtx, id: u64, waiting: &Waiting) -> Result<(), Error> {
    WAIT.put(ctx, &(how_many_wait(ctx)? + 1));
    QUEUED.put(ctx, &id, waiting);
    Ok(())
}

fn leaves(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    WAIT.put(ctx, &how_many_wait(ctx)?.saturating_sub(1));
    QUEUED.remove(ctx, &id);
    Ok(())
}

pub fn queued(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Queued>, Error> {
    let page = page.bounded(u64::from(MAX_PAGE));
    let page = QUEUED.range(ctx, &page)?;
    page.try_map(|(_, waiting)| Ok(requested_now(ctx, waiting)?.queued))
}

/// Read on the computer a program is placed on, from the rows it holds. In a block, ask `claimed_owner`.
pub fn placed_owner(ctx: &QueryCtx, node: &[u8]) -> Result<Option<u64>, Error> {
    let program = ctx.env().role(abi::role::HALO)?.clone();
    let listed = halo::NODES.row_of(ctx, &program, &node.to_vec())?;
    Ok(listed.and_then(|listed| listed.owner))
}

pub fn chain_places(ctx: &QueryCtx, node: &[u8]) -> Result<bool, Error> {
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    let asked = HaloQuery::Hosting { key: node.to_vec() };
    match ctx.query(halo.clone(), &asked)? {
        HaloReply::Hosting(hosting) => Ok(hosting.is_some_and(|hosting| hosting.chain_places)),
        other => Err(unexpected_reply(&halo, "Hosting", &other)),
    }
}

pub fn terms_on(ctx: &QueryCtx, node: &[u8]) -> Result<halo::Terms, Error> {
    let Some(placement) = placed_on(ctx, node)? else {
        return Ok(halo::Terms::default());
    };
    terms_of(ctx, placement.id)
}

pub fn terms_of(ctx: &QueryCtx, id: abi::role::halo::PlacementId) -> Result<halo::Terms, Error> {
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    let asked = HaloQuery::Terms { id };
    let answer = ctx.query_raw(halo, abi::encode(&asked))?;
    match abi::decode(&answer).map_err(error_from)? {
        HaloReply::Terms(terms) => Ok(terms.unwrap_or_default()),
        _ => Err(wrong_state("halo answered Terms with another reply")),
    }
}

/// The key the computer that `node` runs placed code on goes by wherever something is counted by computer.
pub fn computer_of(ctx: &QueryCtx, node: &[u8]) -> Result<Vec<u8>, Error> {
    Ok(halo::computer(node, halo::beside(ctx, node)?))
}

/// How much of the computer its owner lets the network use, null for one halo doesn't list.
pub fn share_of(ctx: &QueryCtx, node: &[u8]) -> Result<Option<Shared<Share>>, Error> {
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    let asked = HaloQuery::Lent {
        node: node.to_vec(),
    };
    let answer = ctx.query_raw(halo.clone(), abi::encode(&asked))?;
    match abi::decode(&answer).map_err(error_from)? {
        HaloReply::Lent(lent) => Ok(lent.and_then(|lent| lent.read()).map(|lent| lent.share)),
        other => Err(unexpected_reply(&halo, "Lent", &other)),
    }
}

fn takes_asked(
    id: abi::role::halo::PlacementId,
    labels: &[String],
    caller: Option<abi::AccountNumber>,
) -> HaloQuery {
    HaloQuery::Takes {
        id,
        labels: labels.to_vec(),
        caller,
    }
}

fn takes_told(halo: &str, answer: HaloReply) -> Result<bool, Error> {
    match answer {
        HaloReply::Takes(takes) => Ok(takes),
        other => Err(unexpected_reply(halo, "Takes", &other)),
    }
}

pub fn takes(
    ctx: &QueryCtx,
    id: abi::role::halo::PlacementId,
    labels: &[String],
    caller: impl Into<Option<abi::AccountNumber>>,
) -> Result<bool, Error> {
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    let answer = ctx.query(halo.clone(), &takes_asked(id, labels, caller.into()))?;
    takes_told(&halo, answer)
}

pub async fn placed_takes(
    ctx: &Ctx,
    id: abi::role::halo::PlacementId,
    labels: &[String],
    caller: impl Into<Option<abi::AccountNumber>>,
) -> Result<bool, Error> {
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    let asked = QueryAsk {
        program: halo.clone(),
        query: abi::encode(&takes_asked(id, labels, caller.into())),
    };
    let answer = ctx.call_raw(QUERY, abi::encode(&asked)).await?;
    takes_told(&halo, decoded(&halo, "Reply", &answer)?)
}

pub const FOLLOWED: u32 = 0;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Assigned {
    pub due: Vec<Call>,
    pub left: Vec<Call>,
    pub refused: Vec<(Call, String)>,
}

/// How a node comes to a call it is handed: new, left running by an earlier load, or refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Come {
    Due,
    Left,
    Refused(String),
}

impl Assigned {
    pub fn each(self) -> impl Iterator<Item = (Call, Come)> {
        let left = self.left.into_iter().map(|call| (call, Come::Left));
        let refused = self.refused.into_iter();
        let refused = refused.map(|(call, why)| (call, Come::Refused(why)));
        let due = self.due.into_iter().map(|call| (call, Come::Due));
        left.chain(refused).chain(due)
    }

    pub fn lost(&mut self, restarted: &str) -> Vec<(Call, String)> {
        let left = std::mem::take(&mut self.left).into_iter();
        let left = left.map(|call| (call, restarted.to_owned()));
        left.chain(std::mem::take(&mut self.refused)).collect()
    }
}

pub fn assigned_to(node: &[u8]) -> Vec<u8> {
    ASSIGNED.key(&node.to_vec())
}

pub fn following(program: &str, prefixes: Vec<Vec<u8>>) -> FollowAsk {
    FollowAsk {
        id: FOLLOWED,
        program: program.to_owned(),
        prefixes,
    }
}

pub async fn placed_follow(ctx: &Ctx, ask: &FollowAsk) -> Result<(), Error> {
    ctx.call_raw(FOLLOW, abi::encode(ask)).await.map(drop)
}

pub async fn placed_follow_assigned(ctx: &Ctx, node: &[u8]) -> Result<(), Error> {
    let program = &ctx.env().program;
    placed_follow(ctx, &following(program, vec![assigned_to(node)])).await
}

pub const TERMS_FOLLOWED: u32 = 1;

pub fn terms_followed(program: &str, id: abi::role::halo::PlacementId) -> FollowAsk {
    FollowAsk {
        id: TERMS_FOLLOWED,
        program: program.to_owned(),
        prefixes: vec![halo::TERMS.key(&id)],
    }
}

pub async fn placed_follow_terms(ctx: &Ctx, id: abi::role::halo::PlacementId) -> Result<(), Error> {
    let program = ctx.env().role(abi::role::HALO)?.clone();
    placed_follow(ctx, &terms_followed(&program, id)).await
}

pub fn terms_read(event: &Handed) -> bool {
    followed_read(event, TERMS_FOLLOWED)
}

pub fn followed_read(event: &Handed, followed: u32) -> bool {
    match event {
        Handed::Seeded { id, .. } | Handed::Changed { id, .. } | Handed::Unanswered { id, .. } => {
            *id == followed
        }
        Handed::Placed { .. }
        | Handed::Head { .. }
        | Handed::Lane { .. }
        | Handed::Unfinished { .. }
        | Handed::Cut { .. } => false,
    }
}

pub fn queued_rows() -> Vec<u8> {
    QUEUED.prefix_of(&()).start
}

pub fn hear_lost(ctx: &ExecCtx, lost: &impl BorshSerialize) -> Result<(), Error> {
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    let hears = halo::Op::Hears { lost: tag(lost) };
    ctx.emit(halo, &hears, ::program::Reply::None);
    Ok(())
}

pub async fn placed_hears<O: BorshSerialize>(ctx: &Ctx, lost: &O, hear: &O) -> Result<(), Error> {
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    let program = ctx.env().program.to_string();
    let named = halo::HEARS.row_of(ctx, &halo, &program)?;
    if named == Some(tag(lost)) {
        return Ok(());
    }
    let asked = (program, abi::encode(hear));
    ctx.call_raw(SUBMIT, abi::encode(&asked)).await.map(drop)
}

fn tag(op: &impl BorshSerialize) -> u8 {
    abi::encode(op)[0]
}

pub async fn lost_on(ctx: &Ctx, left: bool, lost: &impl BorshSerialize) -> Result<(), Error> {
    let told_by_halo = matches!(ctx.env().cause, Cause::Scheduled { .. });
    let goes_on = left && told_by_halo;
    if goes_on {
        let next = ctx.env().height + 1;
        ctx.schedule(next, ctx.env().program.clone(), lost).await?;
    }
    Ok(())
}

pub fn placed_assigned(ctx: &QueryCtx, event: Handed) -> Result<Option<Assigned>, Error> {
    let calls_of = |keys| calls_assigned(ctx, keys);
    let assigned = match event {
        Handed::Seeded {
            id: FOLLOWED,
            since,
            height,
            entries,
            after,
        } => {
            let keys = entries.into_iter().map(|(key, _)| key).collect();
            let calls = calls_of(keys)?;
            let (due, left) = match after {
                Seeding::Load => split_at_load(calls, since, height),
                Seeding::Cut => (in_window(calls, since, height), Vec::new()),
            };
            Assigned {
                due,
                left,
                ..Assigned::default()
            }
        }
        Handed::Changed {
            id: FOLLOWED,
            since,
            height,
            writes,
        } => Assigned {
            due: in_window(calls_of(added(writes))?, since, height),
            ..Assigned::default()
        },
        Handed::Unanswered {
            id: FOLLOWED,
            since,
            height,
            why,
            writes,
        } => {
            let calls = in_window(calls_of(added(writes))?, since, height).into_iter();
            Assigned {
                refused: calls.map(|call| (call, why.clone())).collect(),
                ..Assigned::default()
            }
        }
        _ => return Ok(None),
    };
    Ok(Some(assigned))
}

pub fn in_window(calls: Vec<Call>, since: u64, height: u64) -> Vec<Call> {
    (calls.into_iter())
        .filter(|call| (since < call.assigned) & (call.assigned <= height))
        .collect()
}

pub fn split_at_load(calls: Vec<Call>, since: u64, height: u64) -> (Vec<Call>, Vec<Call>) {
    let (left, after) = (calls.into_iter()).partition(|call| call.assigned <= since);
    (in_window(after, since, height), left)
}

fn added(writes: Vec<(Vec<u8>, Option<Vec<u8>>)>) -> Vec<Vec<u8>> {
    (writes.into_iter())
        .filter_map(|(key, value)| value.map(|_| key))
        .collect()
}

pub fn written(event: &Handed, follow: u32) -> Option<Vec<(Vec<u8>, bool)>> {
    match event {
        Handed::Seeded { id, entries, .. } if *id == follow => {
            Some(entries.iter().map(|(key, _)| (key.clone(), true)).collect())
        }
        Handed::Changed { id, writes, .. } | Handed::Unanswered { id, writes, .. }
            if *id == follow =>
        {
            let kept = |(key, value): &(Vec<u8>, Option<Vec<u8>>)| (key.clone(), value.is_some());
            Some(writes.iter().map(kept).collect())
        }
        _ => None,
    }
}

fn assigned_ids(keys: impl IntoIterator<Item = Vec<u8>>) -> Result<Vec<u64>, Error> {
    (keys.into_iter())
        .filter(|key| ASSIGNED.owns(key))
        .map(|key| ASSIGNED.key_of(&key).map(|(_, id)| id))
        .collect()
}

pub struct StreamAt {
    pub next: u64,
    pub moved: u64,
}

pub fn placed_stream_at(ctx: &QueryCtx, id: u64) -> Result<StreamAt, Error> {
    let stream = STREAMS
        .row_of(ctx, &ctx.env().program, &id)?
        .unwrap_or_default();
    Ok(StreamAt {
        next: stream.next,
        moved: stream.moved,
    })
}

pub fn placed_call(ctx: &QueryCtx, id: u64) -> Result<Option<Call>, Error> {
    let program = &ctx.env().program;
    if let Some(stored) = REQUESTS.row_of(ctx, program, &id)? {
        return Ok(Some(Call::from(stored.row)));
    }
    let held = CALLS.row_of(ctx, program, &id)?;
    Ok(held.map(|held| held.call))
}

fn calls_assigned(ctx: &QueryCtx, keys: Vec<Vec<u8>>) -> Result<Vec<Call>, Error> {
    let ids = assigned_ids(keys)?.into_iter();
    ids.filter_map(|id| placed_call(ctx, id).transpose())
        .collect()
}

/// Whether a node's work on a call still answers it: false once the call ended or was handed on.
pub fn placed_still_mine(ctx: &QueryCtx, id: u64, assigned: u64) -> Result<bool, Error> {
    let call = placed_call(ctx, id)?;
    Ok(call.is_some_and(|call| call.assigned == assigned))
}

pub fn placed_queued(ctx: &QueryCtx) -> Result<Vec<Queued>, Error> {
    let program = &ctx.env().program;
    let mut range = QUEUED.prefix_of(&());
    let mut every = Vec::new();
    loop {
        let page = range.clone().limit(u64::from(MAX_PAGE));
        let rows = QUEUED.rows_of(ctx, program, page)?;
        let Some((last, _)) = rows.last() else {
            return Ok(every);
        };
        range = range.after(QUEUED.key(last));
        every.extend(rows.into_iter().map(|(_, waiting)| waiting.queued));
    }
}

pub fn placed_queued_in(
    ctx: &QueryCtx,
    event: &Handed,
    followed: u32,
) -> Result<Vec<Queued>, Error> {
    let program = &ctx.env().program;
    let mut rows = Vec::new();
    for id in queued_ids(event, followed)? {
        let waiting = QUEUED.row_of(ctx, program, &id)?;
        rows.extend(waiting.map(|waiting| waiting.queued));
    }
    Ok(rows)
}

fn queued_ids(event: &Handed, followed: u32) -> Result<Vec<u64>, Error> {
    let written: Vec<&Vec<u8>> = match event {
        Handed::Seeded { id, entries, .. } if *id == followed => {
            entries.iter().map(|(key, _)| key).collect()
        }
        Handed::Changed { id, writes, .. } | Handed::Unanswered { id, writes, .. }
            if *id == followed =>
        {
            let put = writes.iter().filter(|(_, value)| value.is_some());
            put.map(|(key, _)| key).collect()
        }
        _ => Vec::new(),
    };
    let queued = written.into_iter().filter(|key| QUEUED.owns(key));
    queued.map(|key| QUEUED.key_of(key)).collect()
}

pub fn queued_after(ctx: &QueryCtx, after: Option<u64>, limit: u64) -> Result<Vec<Queued>, Error> {
    let mut range = QUEUED.prefix_of(&());
    if let Some(after) = after {
        range = range.after(QUEUED.key(&after));
    }
    let rows = QUEUED.scan(ctx, range.limit(limit))?;
    rows.into_iter()
        .map(|(_, waiting)| Ok(requested_now(ctx, waiting)?.queued))
        .collect()
}

pub fn placed_waiting(ctx: &QueryCtx, id: u64) -> Result<Option<Queued>, Error> {
    let waiting = QUEUED.row_of(ctx, &ctx.env().program, &id)?;
    Ok(waiting.map(|waiting| waiting.queued))
}

pub fn waiting(ctx: &QueryCtx, id: u64) -> Result<Option<Queued>, Error> {
    Ok(queued_at(ctx, id)?.map(|waiting| waiting.queued))
}

pub async fn claim<O: BorshSerialize>(
    ctx: &Ctx,
    id: u64,
    expire: impl Fn(u64) -> O,
) -> Result<Call, Error> {
    let node = placed_signer(ctx)?;
    assign(ctx, id, node, expire).await
}

fn placed_signer(ctx: &QueryCtx) -> Result<Vec<u8>, Error> {
    let node = ctx.env().signer()?;
    let unplaced = placed_on(ctx, &node)?.is_none();
    if unplaced {
        return Err(not_found(format!(
            "{} is not placed on node {}",
            ctx.env().program,
            abi::hex(&node)
        )));
    }
    Ok(node)
}

pub async fn assign_untimed_as(
    ctx: &Ctx,
    id: u64,
    node: Vec<u8>,
    ask: Vec<u8>,
) -> Result<Call, Error> {
    assigned_untimed(ctx, id, node, Some(ask)).await
}

pub async fn assign<O: BorshSerialize>(
    ctx: &Ctx,
    id: u64,
    node: Vec<u8>,
    expire: impl Fn(u64) -> O,
) -> Result<Call, Error> {
    let (waiting, call) = unqueued(ctx, id, node, None).await?;
    let expiry = expiring(ctx, id, waiting.wait, expire).await?;
    opened_to(ctx, call.clone(), waiting.ticket, waiting.wait, expiry);
    Ok(call)
}

pub async fn assign_untimed(ctx: &Ctx, id: u64, node: Vec<u8>) -> Result<Call, Error> {
    assigned_untimed(ctx, id, node, None).await
}

async fn assigned_untimed(
    ctx: &Ctx,
    id: u64,
    node: Vec<u8>,
    ask: Option<Vec<u8>>,
) -> Result<Call, Error> {
    let (waiting, call) = unqueued(ctx, id, node, ask).await?;
    opened_to(ctx, call.clone(), waiting.ticket, NO_WAIT, None);
    Ok(call)
}

async fn unqueued(
    ctx: &Ctx,
    id: u64,
    node: Vec<u8>,
    ask: Option<Vec<u8>>,
) -> Result<(Waiting, Call), Error> {
    let waiting =
        queued_at(ctx, id)?.ok_or_else(|| not_found(format!("request {id} is not queued")))?;
    if let Some(unclaimed) = waiting.expiry {
        ctx.cancel(unclaimed).await?;
    }
    leaves(ctx, id)?;
    let queued = waiting.queued.clone();
    let call = Call {
        id,
        requester: queued.requester,
        ask: ask.unwrap_or(queued.ask),
        node,
        delivery: queued.delivery,
        assigned: ctx.env().height,
    };
    Ok((waiting, call))
}

pub async fn withdraw(ctx: &Ctx, id: u64, reason: String) -> Result<(), Error> {
    withdraw_saying(ctx, id, reason, no_last_word).await
}

pub async fn withdraw_saying(
    ctx: &Ctx,
    id: u64,
    reason: String,
    last_word: LastWord,
) -> Result<(), Error> {
    ended_queued(ctx, id, Error::new(WITHDRAWN, reason), last_word).await
}

pub async fn fail_queued(ctx: &Ctx, id: u64, reason: String) -> Result<(), Error> {
    let failed = wrong_state(format!("no node took request {id}: {reason}"));
    ended_queued(ctx, id, failed, no_last_word).await
}

async fn ended_queued(
    ctx: &Ctx,
    id: u64,
    refused: Error,
    last_word: LastWord,
) -> Result<(), Error> {
    let waiting =
        queued_at(ctx, id)?.ok_or_else(|| not_found(format!("request {id} is not queued")))?;
    if let Some(expiry) = waiting.expiry {
        ctx.cancel(expiry).await?;
    }
    unqueue(ctx, id, waiting, refused, last_word)
}

fn unqueue(
    ctx: &ExecCtx,
    id: u64,
    waiting: Waiting,
    refused: Error,
    last_word: LastWord,
) -> Result<(), Error> {
    let mut answer = Err(refused);
    let queued = &waiting.queued;
    if let Some(data) = last_word(ctx, id, &mut answer) {
        let (requester, delivery) = (&queued.requester, &queued.delivery);
        tell(ctx, id, requester, delivery, data, Reply::Wanted)?;
    }
    leaves(ctx, id)?;
    holds::let_go(ctx, id);
    if let Some(key) = delivering_key(ctx, &queued.requester, &queued.delivery)? {
        DELIVERING.remove(ctx, &(key, id));
    }
    ctx.resolve(waiting.ticket, answer)?;
    Ok(())
}

fn delivering_key(
    ctx: &QueryCtx,
    requester: &ProgramId,
    delivery: &Delivery,
) -> Result<Option<Vec<u8>>, Error> {
    let requester = NAMES.stored(ctx, requester)?;
    Ok(match delivery {
        Delivery::Whole => None,
        Delivery::Named { name } => Some(abi::encode(&(requester, NAMED, name.clone()))),
        Delivery::Events { deliver } | Delivery::Batches { deliver } => {
            Some(abi::encode(&(requester, deliver.clone())))
        }
    })
}

fn stored_at(ctx: &QueryCtx, id: u64) -> Result<Option<Stored>, Error> {
    let Some(mut stored) = REQUESTS.get(ctx, &id)? else {
        return Ok(None);
    };
    stored.row.requester = NAMES.now(ctx, &stored.row.requester)?;
    Ok(Some(stored))
}

fn held_call(ctx: &QueryCtx, id: u64) -> Result<Option<HeldCall>, Error> {
    let Some(mut held) = CALLS.get(ctx, &id)? else {
        return Ok(None);
    };
    held.call.requester = NAMES.now(ctx, &held.call.requester)?;
    Ok(Some(held))
}

fn queued_at(ctx: &QueryCtx, id: u64) -> Result<Option<Waiting>, Error> {
    let waiting = QUEUED.get(ctx, &id)?;
    waiting
        .map(|waiting| requested_now(ctx, waiting))
        .transpose()
}

fn requested_now(ctx: &QueryCtx, mut waiting: Waiting) -> Result<Waiting, Error> {
    waiting.queued.requester = NAMES.now(ctx, &waiting.queued.requester)?;
    Ok(waiting)
}

pub fn delivering_calls(
    ctx: &QueryCtx,
    requester: &ProgramId,
    delivery: &Delivery,
    page: &PageRequest,
) -> Result<PageResponse<u64>, Error> {
    let Some(key) = delivering_key(ctx, requester, delivery)? else {
        return Err(invalid(
            "a call asked with Delivery::Whole is named by nothing: ask it with Delivery::Named",
        ));
    };
    let page = page.bounded(u64::from(MAX_PAGE));
    DELIVERING
        .range_of(ctx, &key, &page)?
        .try_map(|(_, id)| Ok(id))
}

/// One open call: the node it is named to, none while it waits in the queue, and the height it
/// was named to that node or began to wait at.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct OpenCall {
    pub id: u64,
    pub node: Option<Vec<u8>>,
    pub since: u64,
}

pub fn open_calls(
    ctx: &QueryCtx,
    requester: &ProgramId,
    delivery: &Delivery,
    page: &PageRequest,
) -> Result<PageResponse<OpenCall>, Error> {
    delivering_calls(ctx, requester, delivery, page)?.try_map(|id| {
        if let Some(queued) = waiting(ctx, id)? {
            return Ok(OpenCall {
                id,
                node: None,
                since: queued.made,
            });
        }
        let call = opened(ctx, id)?.call();
        Ok(OpenCall {
            id,
            node: Some(call.node),
            since: call.assigned,
        })
    })
}

pub fn rejoin(ctx: &Ctx, delivery: &Delivery) -> Result<u64, Error> {
    let requester = called(ctx)?;
    let id = delivered_as(ctx, &requester, delivery)?;
    let ticket = ctx.defer()?;
    let waited_before = waited_on_by(ctx, id, ticket)?;
    let rejoined = Error::new(
        REJOINED,
        format!("{requester} waits on call {id} from a later run"),
    );
    ctx.resolve(waited_before, Err(rejoined))?;
    Ok(id)
}

/// The open call the program that sends this has under this delivery.
pub fn open_call(ctx: &QueryCtx, delivery: &Delivery) -> Result<u64, Error> {
    delivered_as(ctx, &ctx.env().sending_program()?, delivery)
}

/// Tells of an open call from now on as `delivery` says, for a program whose requester hears of its
/// calls another way since an upgrade.
pub fn redeliver(ctx: &ExecCtx, id: u64, delivery: Delivery) -> Result<(), Error> {
    let (requester, before) = if let Some(mut held) = held_call(ctx, id)? {
        let before = std::mem::replace(&mut held.call.delivery, delivery.clone());
        CALLS.put(ctx, &id, &held);
        (held.call.requester, before)
    } else if let Some(mut waiting) = queued_at(ctx, id)? {
        let before = std::mem::replace(&mut waiting.queued.delivery, delivery.clone());
        QUEUED.put(ctx, &id, &waiting);
        (waiting.queued.requester, before)
    } else {
        return Ok(());
    };
    if let Some(key) = delivering_key(ctx, &requester, &before)? {
        DELIVERING.remove(ctx, &(key, id));
    }
    if let Some(key) = delivering_key(ctx, &requester, &delivery)? {
        DELIVERING.insert(ctx, &(key, id));
    }
    Ok(())
}

fn delivered_as(ctx: &QueryCtx, requester: &ProgramId, delivery: &Delivery) -> Result<u64, Error> {
    let open = delivering_calls(ctx, requester, delivery, &PageRequest::first(2))?.items;
    match open.as_slice() {
        [id] => Ok(*id),
        [] => Err(not_found(format!(
            "{requester} has no open call delivered as it names"
        ))),
        _ => Err(wrong_state(format!(
            "{requester} has more than one open call delivered as it names"
        ))),
    }
}

fn waited_on_by(ctx: &ExecCtx, id: u64, ticket: Ticket) -> Result<Ticket, Error> {
    if let Some(mut stored) = stored_at(ctx, id)? {
        let waited_before = std::mem::replace(&mut stored.ticket, ticket);
        REQUESTS.put(ctx, &id, &stored);
        return Ok(waited_before);
    }
    if let Some(mut held) = held_call(ctx, id)? {
        let waited_before = std::mem::replace(&mut held.ticket, ticket);
        CALLS.put(ctx, &id, &held);
        return Ok(waited_before);
    }
    let Some(mut waiting) = queued_at(ctx, id)? else {
        return Err(not_found(format!("no open request {id}")));
    };
    let waited_before = std::mem::replace(&mut waiting.ticket, ticket);
    QUEUED.put(ctx, &id, &waiting);
    Ok(waited_before)
}

fn called(ctx: &QueryCtx) -> Result<ProgramId, Error> {
    let called = matches!(ctx.env().cause, Cause::Call { .. });
    if !called {
        return Err(wrong_state(
            "a request is a call: the program awaits it with ctx.call",
        ));
    }
    ctx.env().sending_program()
}

fn next_id(ctx: &ExecCtx) -> Result<u64, Error> {
    let id = COUNT.get(ctx)?.unwrap_or(0) + 1;
    COUNT.put(ctx, &id);
    Ok(id)
}

async fn scheduled<O: BorshSerialize>(
    ctx: &Ctx,
    id: u64,
    wait: u64,
    expire: impl Fn(u64) -> O,
) -> Result<EntryId, Error> {
    let expires = expiry_height(ctx.env().height, wait)?;
    let me = ctx.env().program.clone();
    ctx.schedule(expires, me, &expire(id)).await
}

pub fn pending(
    ctx: &QueryCtx,
    node: &[u8],
    page: &PageRequest,
) -> Result<PageResponse<Row>, Error> {
    let page = page.bounded(u64::from(MAX_PAGE));
    ASSIGNED
        .range_of(ctx, &node.to_vec(), &page)?
        .try_map(|(_, id)| opened(ctx, id).and_then(|opened| listed(ctx, opened)))
}

fn listed(ctx: &QueryCtx, opened: Open) -> Result<Row, Error> {
    match opened {
        Open::Timed(stored) => current(ctx, stored.row),
        Open::Untimed(held) => Ok(Row::of(held.call, NO_EXPIRY)),
    }
}

pub fn pending_calls(
    ctx: &QueryCtx,
    node: &[u8],
    page: &PageRequest,
) -> Result<PageResponse<Call>, Error> {
    let page = page.bounded(u64::from(MAX_PAGE));
    ASSIGNED
        .range_of(ctx, &node.to_vec(), &page)?
        .try_map(|(_, id)| opened(ctx, id).map(|opened| opened.call()))
}

/// The calls named to any node and still open, a page at a time: what each asks, and where the next
/// page starts.
pub fn open_batch(
    ctx: &QueryCtx,
    after: Option<&[u8]>,
    limit: u64,
) -> Result<(Vec<Call>, Option<Vec<u8>>), Error> {
    let batch = ASSIGNED.batch(ctx, after, limit)?;
    let mut calls = Vec::with_capacity(batch.rows.len());
    for ((_, id), ()) in batch.rows {
        calls.extend(call_of(ctx, id)?);
    }
    Ok((calls, batch.next))
}

pub fn held(ctx: &QueryCtx, node: &[u8], up_to: u64) -> Result<u64, Error> {
    if up_to == 0 {
        return Ok(0);
    }
    let held = ASSIGNED.prefix_of(&node.to_vec()).limit(up_to);
    Ok(ASSIGNED.scan(ctx, held)?.len() as u64)
}

pub fn call_of(ctx: &QueryCtx, id: u64) -> Result<Option<Call>, Error> {
    if let Some(stored) = stored_at(ctx, id)? {
        return Ok(Some(Call::from(stored.row)));
    }
    Ok(held_call(ctx, id)?.map(|held| held.call))
}

pub fn stream_next(ctx: &QueryCtx, id: u64) -> Result<u64, Error> {
    Ok(STREAMS.get(ctx, &id)?.unwrap_or_default().next)
}

/// Whether `id` was ever given to a request, ended ones too.
pub fn was_given(ctx: &QueryCtx, id: u64) -> Result<bool, Error> {
    let last = COUNT.get(ctx)?.unwrap_or(0);
    Ok((1..=last).contains(&id))
}

pub fn delivered(ctx: &QueryCtx, id: u64) -> Result<bool, Error> {
    Ok(STREAMS.get(ctx, &id)?.is_some_and(|stream| stream.next > 0))
}

pub fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
    NAMES.follow(ctx, from, to)
}

pub fn recode_asks(
    ctx: &ExecCtx,
    after: Option<u64>,
    limit: u32,
    recode: impl Fn(&[u8]) -> Result<Option<Vec<u8>>, Error>,
) -> Result<Option<u64>, Error> {
    let last = COUNT.get(ctx)?.unwrap_or(0);
    let first = after.map_or(0, |after| after.saturating_add(1));
    let through = first.saturating_add(u64::from(limit.max(1)) - 1).min(last);
    for id in first..=through {
        let stored = stored_at(ctx, id)?;
        let ask = stored.as_ref().map(|stored| recode(&stored.row.ask));
        let ask = ask.transpose()?.flatten();
        if let Some((mut stored, ask)) = stored.zip(ask) {
            stored.row.ask = ask;
            REQUESTS.put(ctx, &id, &stored);
        }
        let waiting = queued_at(ctx, id)?;
        let ask = waiting.as_ref().map(|waiting| recode(&waiting.queued.ask));
        let ask = ask.transpose()?.flatten();
        if let Some((mut waiting, ask)) = waiting.zip(ask) {
            waiting.queued.ask = ask;
            QUEUED.put(ctx, &id, &waiting);
        }
        let held = held_call(ctx, id)?;
        let ask = held.as_ref().map(|held| recode(&held.call.ask));
        let ask = ask.transpose()?.flatten();
        if let Some((mut held, ask)) = held.zip(ask) {
            held.call.ask = ask;
            CALLS.put(ctx, &id, &held);
        }
    }
    Ok((through < last).then_some(through))
}

pub fn row(ctx: &QueryCtx, id: u64) -> Result<Option<Row>, Error> {
    if let Some(stored) = stored_at(ctx, id)? {
        return current(ctx, stored.row).map(Some);
    }
    Ok(held_call(ctx, id)?.map(|held| Row::of(held.call, NO_EXPIRY)))
}

pub async fn answer(ctx: &Ctx, id: u64, answer: Answer) -> Result<(), Error> {
    let opened = from_its_node(ctx, id)?;
    let node = abi::hex(opened.node());
    let answered = match answer {
        Answer::Output(output) => Ok(output),
        Answer::Failed(reason) => Err(wrong_state(format!(
            "node {node} failed request {id}: {reason}"
        ))),
        Answer::Lost(reason) => Err(Error::new(
            NODE_LOST,
            format!("node {node} lost request {id}: {reason}"),
        )),
    };
    unbooked(ctx, &opened).await?;
    close(ctx, opened, answered, no_last_word)
}

pub async fn alive<O: BorshSerialize>(
    ctx: &Ctx,
    id: u64,
    expire: impl Fn(u64) -> O,
) -> Result<Call, Error> {
    let opened = from_its_node(ctx, id)?;
    if let Open::Timed(stored) = &opened {
        kept_open(ctx, stored, expire).await?;
    }
    Ok(opened.call())
}

async fn kept_open<O: BorshSerialize>(
    ctx: &Ctx,
    stored: &Stored,
    expire: impl Fn(u64) -> O,
) -> Result<(), Error> {
    let id = stored.row.id;
    ctx.cancel(expiry_of(ctx, &stored.row)?).await?;
    let expiry = scheduled(ctx, id, stored.wait, expire).await?;
    EXPIRIES.put(ctx, &id, &expiry);
    Ok(())
}

pub async fn events<O: BorshSerialize>(
    ctx: &Ctx,
    events: Vec<Event>,
    expire: impl Fn(u64) -> O,
) -> Result<(), Error> {
    events_saying(ctx, events, expire, no_last_word).await
}

pub async fn events_untimed(ctx: &Ctx, sent: Vec<Event>) -> Result<(), Error> {
    let never_expires = |_| ();
    events(ctx, sent, never_expires).await
}

pub async fn events_saying<O: BorshSerialize>(
    ctx: &Ctx,
    events: Vec<Event>,
    expire: impl Fn(u64) -> O,
    last_word: LastWord,
) -> Result<(), Error> {
    if events.is_empty() {
        return Err(invalid("an Events op carries at least one event"));
    }
    let mut events = events.into_iter().peekable();
    while let Some(first) = events.next() {
        let id = first.id;
        let opened = from_its_node(ctx, id)?;
        let deliver = deliver_of(id, opened.delivery())?.to_vec();
        let mut stream = STREAMS.get(ctx, &id)?.unwrap_or_default();
        let height = ctx.env().height;
        let unmoved = stream.moved != height;
        if unmoved {
            if let Open::Timed(stored) = &opened {
                kept_open(ctx, stored, &expire).await?;
            }
            stream.moved = height;
        }
        let same_request = std::iter::once(first).chain(std::iter::from_fn(|| {
            events.next_if(|event| event.id == id)
        }));
        let mut ready = Vec::new();
        for event in same_request {
            hear(ctx, id, &mut ready, &mut stream, event)?;
        }
        deliver_ready(
            ctx,
            opened.requester(),
            opened.delivery(),
            deliver,
            ready,
            Reply::Wanted,
        );
        let heard_out = stream
            .ending
            .clone()
            .filter(|(count, _)| stream.next >= *count);
        STREAMS.put(ctx, &id, &stream);
        if let Some((count, end)) = heard_out {
            finish(ctx, opened, count, end, last_word).await?;
        }
    }
    Ok(())
}

pub async fn end(ctx: &Ctx, id: u64, events: u64, end: End) -> Result<(), Error> {
    end_saying(ctx, id, events, end, no_last_word).await
}

pub async fn end_saying(
    ctx: &Ctx,
    id: u64,
    events: u64,
    end: End,
    last_word: LastWord,
) -> Result<(), Error> {
    let opened = from_its_node(ctx, id)?;
    deliver_of(id, opened.delivery())?;
    let mut stream = STREAMS.get(ctx, &id)?.unwrap_or_default();
    let unheard = stream.next < events;
    if unheard {
        stream.ending = Some((events, end));
        STREAMS.put(ctx, &id, &stream);
        return Ok(());
    }
    finish(ctx, opened, events, end, last_word).await
}

pub fn hand(ctx: &ExecCtx, id: u64, node: Vec<u8>, ask: Vec<u8>) -> Result<Call, Error> {
    from_its_node(ctx, id)?;
    hand_over(ctx, id, node, ask)
}

pub fn hand_over(ctx: &ExecCtx, id: u64, node: Vec<u8>, ask: Vec<u8>) -> Result<Call, Error> {
    if delivered(ctx, id)? {
        return Err(wrong_state(format!(
            "request {id} delivered events already: it ends on the node that began it"
        )));
    }
    let height = ctx.env().height;
    let opened = opened(ctx, id)?;
    drop_stream(ctx, id)?;
    ASSIGNED.remove(ctx, &(opened.node().to_vec(), id));
    ASSIGNED.insert(ctx, &(node.clone(), id));
    match opened {
        Open::Timed(mut stored) => {
            stored.row.node = node;
            stored.row.ask = ask;
            stored.row.assigned = height;
            REQUESTS.put(ctx, &id, &stored);
            current(ctx, stored.row).map(Call::from)
        }
        Open::Untimed(mut held) => {
            held.call.node = node;
            held.call.ask = ask;
            held.call.assigned = height;
            CALLS.put(ctx, &id, &held);
            Ok(held.call)
        }
    }
}

pub async fn requeue(ctx: &Ctx, id: u64, told: Vec<u8>) -> Result<(), Error> {
    let opened = from_its_node(ctx, id)?;
    queued_again(ctx, id, opened, told).await
}

pub async fn put_back(ctx: &Ctx, id: u64, told: Vec<u8>) -> Result<(), Error> {
    let opened = opened(ctx, id)?;
    queued_again(ctx, id, opened, told).await
}

async fn queued_again(ctx: &Ctx, id: u64, opened: Open, told: Vec<u8>) -> Result<(), Error> {
    let mut stream = STREAMS.get(ctx, &id)?.unwrap_or_default();
    if let Ok(deliver) = deliver_of(id, opened.delivery()) {
        let said = Event {
            id,
            seq: stream.next,
            data: told,
        };
        stream.next += 1;
        let deliver = deliver.to_vec();
        deliver_ready(
            ctx,
            opened.requester(),
            opened.delivery(),
            deliver,
            vec![said],
            Reply::Wanted,
        );
    }
    drop_early(ctx, id)?;
    STREAMS.put(ctx, &id, &stream);
    unassigned(ctx, id, opened).await
}

pub async fn requeue_untold(ctx: &Ctx, id: u64) -> Result<(), Error> {
    let opened = from_its_node(ctx, id)?;
    untold(ctx, id)?;
    unassigned(ctx, id, opened).await
}

pub async fn put_back_untold(ctx: &Ctx, id: u64) -> Result<(), Error> {
    let opened = opened(ctx, id)?;
    untold(ctx, id)?;
    unassigned(ctx, id, opened).await
}

fn untold(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    if delivered(ctx, id)? {
        return Err(wrong_state(format!(
            "request {id} delivered events already: it ends on the node that began it"
        )));
    }
    drop_stream(ctx, id)
}

async fn unassigned(ctx: &Ctx, id: u64, opened: Open) -> Result<(), Error> {
    unbooked(ctx, &opened).await?;
    let (call, ticket, wait) = match opened {
        Open::Timed(stored) => {
            REQUESTS.remove(ctx, &id);
            EXPIRIES.remove(ctx, &id);
            (Call::from(stored.row), stored.ticket, stored.wait)
        }
        Open::Untimed(held) => {
            CALLS.remove(ctx, &id);
            (held.call, held.ticket, NO_WAIT)
        }
    };
    ASSIGNED.remove(ctx, &(call.node.clone(), id));
    let queued = Queued {
        id,
        requester: call.requester,
        ask: call.ask,
        delivery: call.delivery,
        made: ctx.env().height,
    };
    let waiting = Waiting {
        queued,
        ticket,
        wait,
        expiry: None,
    };
    joins(ctx, id, &waiting)
}

pub async fn cut(ctx: &Ctx, id: u64, reason: String) -> Result<(), Error> {
    cut_saying(ctx, id, reason, no_last_word).await
}

pub async fn cut_saying(
    ctx: &Ctx,
    id: u64,
    reason: String,
    last_word: LastWord,
) -> Result<(), Error> {
    let opened = opened(ctx, id)?;
    unbooked(ctx, &opened).await?;
    close(ctx, opened, Err(Error::new(WITHDRAWN, reason)), last_word)
}

pub async fn lose(ctx: &Ctx, id: u64, reason: String) -> Result<(), Error> {
    let opened = opened(ctx, id)?;
    unbooked(ctx, &opened).await?;
    close(
        ctx,
        opened,
        Err(Error::new(NODE_LOST, reason)),
        no_last_word,
    )
}

pub fn left_by(ctx: &QueryCtx, node: &[u8], limit: u64) -> Result<(Vec<u64>, bool), Error> {
    if placed_on(ctx, node)?.is_some() {
        return Ok((Vec::new(), false));
    }
    let limit = limit.clamp(1, u64::from(MAX_PAGE));
    let theirs = ASSIGNED.prefix_of(&node.to_vec()).limit(limit + 1);
    let mut ids: Vec<u64> = (ASSIGNED.scan(ctx, theirs)?.into_iter())
        .map(|(_, id)| id)
        .collect();
    let more = ids.len() as u64 > limit;
    ids.truncate(limit as usize);
    Ok((ids, more))
}

pub async fn lose_left(ctx: &Ctx, node: &[u8], id: u64) -> Result<(), Error> {
    let why = format!(
        "node {} left with request {id} open: it no longer runs {}",
        abi::hex(node),
        ctx.env().program
    );
    lose(ctx, id, why).await
}

pub async fn withdraw_delivering(ctx: &Ctx, delivery: &Delivery) -> Result<u64, Error> {
    let requester = ctx.env().sending_program()?;
    let id = delivered_as(ctx, &requester, delivery)?;
    let reason = format!("{requester} withdrew request {id}");
    match waiting(ctx, id)? {
        Some(_) => withdraw(ctx, id, reason).await?,
        None => cut(ctx, id, reason).await?,
    }
    Ok(id)
}

pub fn expire(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    expire_saying(ctx, id, no_last_word)
}

pub fn expire_saying(ctx: &ExecCtx, id: u64, last_word: LastWord) -> Result<(), Error> {
    let env = ctx.env();
    if let Some(waiting) = queued_at(ctx, id)? {
        let entry = scheduled_entry(ctx)?;
        if waiting.expiry != Some(entry) {
            return Err(not_its_expiry(entry, id));
        }
        let waited = env.height.saturating_sub(waiting.queued.made);
        let expired = Error::new(
            EXPIRED,
            format!("request {id} expired unclaimed after {waited} blocks"),
        );
        return unqueue(ctx, id, waiting, expired, last_word);
    }
    let stored = its_expiry(ctx, id)?;
    let waited = env.height.saturating_sub(stored.row.assigned);
    let expired = Error::new(
        EXPIRED,
        format!("request {id} expired after {waited} blocks"),
    );
    close(ctx, Open::Timed(stored), Err(expired), last_word)
}

pub fn left(ctx: &QueryCtx, id: u64) -> Result<bool, Error> {
    let node = ctx.env().signer()?;
    if placed_on(ctx, &node)?.is_none() {
        return Ok(false);
    }
    let named = call_of(ctx, id)?.map(|call| call.node);
    Ok(named.is_none_or(|named| named != node))
}

fn scheduled_entry(ctx: &ExecCtx) -> Result<EntryId, Error> {
    let env = ctx.env();
    let Cause::Scheduled { entry } = &env.cause else {
        return Err(unauthorized(
            "a request expires only by its own scheduled run",
        ));
    };
    let from_itself = env.origin == Origin::Program(env.program.clone());
    if !from_itself {
        return Err(unauthorized(
            "a request expires only by the run its program scheduled",
        ));
    }
    Ok(*entry)
}

fn not_its_expiry(entry: EntryId, id: u64) -> Error {
    unauthorized(format!("entry {entry} is not request {id}'s expiry"))
}

fn its_expiry(ctx: &ExecCtx, id: u64) -> Result<Stored, Error> {
    let entry = scheduled_entry(ctx)?;
    let stored = open(ctx, id)?;
    if expiry_of(ctx, &stored.row)? != entry {
        return Err(not_its_expiry(entry, id));
    }
    Ok(stored)
}

fn open(ctx: &QueryCtx, id: u64) -> Result<Stored, Error> {
    stored_at(ctx, id)?.ok_or_else(|| not_found(format!("no open request {id}")))
}

fn expiry_of(ctx: &QueryCtx, row: &Row) -> Result<EntryId, Error> {
    Ok(EXPIRIES.get(ctx, &row.id)?.unwrap_or(row.expiry))
}

fn current(ctx: &QueryCtx, mut row: Row) -> Result<Row, Error> {
    row.expiry = expiry_of(ctx, &row)?;
    Ok(row)
}

fn opened(ctx: &QueryCtx, id: u64) -> Result<Open, Error> {
    if let Some(stored) = stored_at(ctx, id)? {
        return Ok(Open::Timed(stored));
    }
    held_call(ctx, id)?
        .map(Open::Untimed)
        .ok_or_else(|| not_found(format!("no open request {id}")))
}

async fn unbooked(ctx: &Ctx, opened: &Open) -> Result<(), Error> {
    if let Open::Timed(stored) = opened {
        ctx.cancel(expiry_of(ctx, &stored.row)?).await?;
    }
    Ok(())
}

fn from_its_node(ctx: &QueryCtx, id: u64) -> Result<Open, Error> {
    let key = ctx.env().signer()?;
    let opened = opened(ctx, id)?;
    if opened.node() != key.as_slice() {
        return Err(unauthorized(format!("request {id} is another node's")));
    }
    let same_block = ctx.env().height <= opened.assigned();
    if same_block {
        return Err(wrong_state(format!(
            "request {id} is answered in a later block than the one that assigned it"
        )));
    }
    Ok(opened)
}

fn deliver_of(id: u64, delivery: &Delivery) -> Result<&[u8], Error> {
    match delivery {
        Delivery::Events { deliver } | Delivery::Batches { deliver } => Ok(deliver),
        Delivery::Named { .. } => Ok(&[]),
        Delivery::Whole => Err(wrong_state(format!(
            "request {id} asked for its answer whole: send a whole answer instead of events"
        ))),
    }
}

fn deliver_ready(
    ctx: &ExecCtx,
    requester: &ProgramId,
    delivery: &Delivery,
    deliver: Vec<u8>,
    ready: Vec<Event>,
    reply: Reply,
) {
    let asked_to_hear_none = deliver.is_empty();
    let nothing_to_tell = ready.is_empty() || asked_to_hear_none;
    if nothing_to_tell {
        return;
    }
    if let Delivery::Batches { .. } = delivery {
        let mut payload = deliver;
        payload.extend(abi::encode(&ready));
        ctx.emit_raw(requester.clone(), payload, reply);
        return;
    }
    for event in ready {
        let mut payload = deliver.clone();
        payload.extend(abi::encode(&event));
        ctx.emit_raw(requester.clone(), payload, reply);
    }
}

fn hear(
    ctx: &ExecCtx,
    id: u64,
    ready: &mut Vec<Event>,
    stream: &mut Stream,
    event: Event,
) -> Result<(), Error> {
    let restarted = event.seq == 0 && stream.next > 0;
    if restarted {
        drop_early(ctx, id)?;
        stream.next = 0;
        stream.ending = None;
        return due(ctx, id, ready, stream, event);
    }
    match event.seq.cmp(&stream.next) {
        std::cmp::Ordering::Less => Ok(()),
        std::cmp::Ordering::Equal => due(ctx, id, ready, stream, event),
        std::cmp::Ordering::Greater => {
            EARLY.put(ctx, &(id, event.seq), &event.data);
            Ok(())
        }
    }
}

fn due(
    ctx: &ExecCtx,
    id: u64,
    ready: &mut Vec<Event>,
    stream: &mut Stream,
    event: Event,
) -> Result<(), Error> {
    let mut event = event;
    loop {
        stream.next = event.seq + 1;
        ready.push(event);
        let following = (id, stream.next);
        let Some(data) = EARLY.get(ctx, &following)? else {
            return Ok(());
        };
        EARLY.remove(ctx, &following);
        event = Event {
            id,
            seq: stream.next,
            data,
        };
    }
}

async fn finish(
    ctx: &Ctx,
    opened: Open,
    events: u64,
    end: End,
    last_word: LastWord,
) -> Result<(), Error> {
    unbooked(ctx, &opened).await?;
    let ended = match end {
        End::Complete(output) => Ok(output),
        End::Cut(reason) => Err(Error::new(
            CUT,
            format!("the stream broke off after {events} events: {reason}"),
        )),
        End::Lost(reason) => Err(Error::new(
            NODE_LOST,
            format!("the node lost the stream after {events} events: {reason}"),
        )),
    };
    close(ctx, opened, ended, last_word)
}

fn drop_stream(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    STREAMS.remove(ctx, &id);
    drop_early(ctx, id)
}

fn drop_early(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    for (key, _) in EARLY.scan(ctx, EARLY.prefix_of(&id))? {
        EARLY.remove(ctx, &key);
    }
    Ok(())
}

pub fn tell_queued(ctx: &ExecCtx, id: u64, data: Vec<u8>) -> Result<(), Error> {
    let missing = || not_found(format!("request {id} is not queued"));
    let queued = waiting(ctx, id)?.ok_or_else(missing)?;
    let (requester, delivery) = (&queued.requester, &queued.delivery);
    tell(ctx, id, requester, delivery, data, Reply::None)
}

fn tell(
    ctx: &ExecCtx,
    id: u64,
    requester: &ProgramId,
    delivery: &Delivery,
    data: Vec<u8>,
    reply: Reply,
) -> Result<(), Error> {
    let Ok(deliver) = deliver_of(id, delivery) else {
        return Ok(());
    };
    let seq = STREAMS.get(ctx, &id)?.unwrap_or_default().next;
    let said = Event { id, seq, data };
    let deliver = deliver.to_vec();
    deliver_ready(ctx, requester, delivery, deliver, vec![said], reply);
    Ok(())
}

fn close(
    ctx: &ExecCtx,
    opened: Open,
    mut answer: Result<Vec<u8>, Error>,
    last_word: LastWord,
) -> Result<(), Error> {
    let call = opened.call();
    let id = call.id;
    if let Some(data) = last_word(ctx, id, &mut answer) {
        let (requester, delivery) = (&call.requester, &call.delivery);
        tell(ctx, id, requester, delivery, data, Reply::Wanted)?;
    }
    REQUESTS.remove(ctx, &id);
    EXPIRIES.remove(ctx, &id);
    CALLS.remove(ctx, &id);
    holds::let_go(ctx, id);
    ASSIGNED.remove(ctx, &(call.node, id));
    if let Some(key) = delivering_key(ctx, &call.requester, &call.delivery)? {
        DELIVERING.remove(ctx, &(key, id));
    }
    drop_stream(ctx, id)?;
    let ticket = match opened {
        Open::Timed(stored) => stored.ticket,
        Open::Untimed(held) => held.ticket,
    };
    ctx.resolve(ticket, answer)?;
    Ok(())
}
