//! One queue of requests a program's halo placements answer: a program's call parks on a ticket,
//! named to a placed node, or queued until one claims it or its program assigns it, handed on or put back in the queue by that
//! node, and its answer, its events in order and their end, its expiry if it has one, or a
//! withdrawal resolves it.
mod state;
#[cfg(test)]
mod tests;

use ::program::kernel::error_from;
use ::program::{
    Cause, Ctx, Error, ExecCtx, Origin, ProgramId, QueryCtx, Reply, Ticket, invalid, not_found,
    unauthorized, wrong_state,
};
use abi::role::halo::{Event as Handed, FOLLOW, FollowAsk, MAX_PAGE, Placement, SUBMIT, Seeding};
use awaits_contract::Resolve as _;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use halo::Terms;
use halo::{Query as HaloQuery, Reply as HaloReply};
use programs_contract::renames::Renames;
use scheduler_contract::EntryId;
use scheduler_contract::Schedule as _;
use store::{PageRequest, PageResponse};

use state::{
    ASSIGNED, CALLS, COUNT, DELIVERING, EARLY, EXPIRIES, Held, QUEUED, REQUESTS, STREAMS, Stored,
    Stream, Waiting,
};

pub const EXPIRED: &str = "queue_expired";
pub const CUT: &str = "queue_stream_cut";
pub const WITHDRAWN: &str = "queue_withdrawn";
pub const NODE_LOST: &str = "queue_node_lost";
pub const REJOINED: &str = "queue_rejoined";
pub const DEFAULT_WAIT: u64 = 64;

pub use egress_contract::{Delivery, Event};

pub type LastWord = fn(&ExecCtx, u64, &Result<Vec<u8>, Error>) -> Option<Vec<u8>>;

fn no_last_word(_: &ExecCtx, _: u64, _: &Result<Vec<u8>, Error>) -> Option<Vec<u8>> {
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

pub trait AssignedAt {
    fn assigned(&self) -> u64;
}

impl AssignedAt for Row {
    fn assigned(&self) -> u64 {
        self.assigned
    }
}

impl AssignedAt for Call {
    fn assigned(&self) -> u64 {
        self.assigned
    }
}

enum Open {
    Timed(Stored),
    Untimed(Held),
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

pub fn chain_places(ctx: &QueryCtx, node: &[u8]) -> Result<bool, Error> {
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    let asked = HaloQuery::Hosting { key: node.to_vec() };
    let answer = ctx.query_raw(halo, abi::encode(&asked))?;
    match abi::decode(&answer).map_err(error_from)? {
        HaloReply::Hosting(hosting) => Ok(hosting.is_some_and(|hosting| hosting.chain_places)),
        _ => Err(wrong_state("halo answered Hosting with another reply")),
    }
}

pub fn claimed_owner(ctx: &QueryCtx, node: &[u8]) -> Result<Option<u64>, Error> {
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    let asked = HaloQuery::Node { key: node.to_vec() };
    let answer = ctx.query_raw(halo, abi::encode(&asked))?;
    match abi::decode(&answer).map_err(error_from)? {
        HaloReply::Node(listed) => Ok(listed.and_then(|listed| listed.owner)),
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
    let mut after = None;
    loop {
        let asked = HaloQuery::Placements {
            node: node.to_vec(),
            after,
            limit: Some(MAX_PAGE),
        };
        let answer = ctx.query_raw(halo.clone(), abi::encode(&asked))?;
        let HaloReply::Placements {
            placements, next, ..
        } = abi::decode(&answer).map_err(error_from)?
        else {
            return Err(wrong_state("halo answered Placements with another reply"));
        };
        let mine = placements
            .into_iter()
            .find(|placement| placement.program == program);
        if mine.is_some() {
            return Ok(mine);
        }
        match next {
            Some(next) => after = Some(next),
            None => return Ok(None),
        }
    }
}

pub async fn request<O: BorshSerialize>(
    ctx: &Ctx,
    asked: Asked,
    expire: impl Fn(u64) -> O,
) -> Result<u64, Error> {
    let requester = called(ctx)?;
    let wait = asked.wait.unwrap_or(DEFAULT_WAIT);
    let id = next_id(ctx)?;
    let expiry = scheduled(ctx, id, wait, expire).await?;
    let ticket = ctx.defer()?;
    let row = Row {
        id,
        requester,
        ask: asked.ask,
        node: asked.node,
        delivery: asked.delivery,
        assigned: ctx.env().height,
        expiry,
    };
    ASSIGNED.insert(ctx, &(row.node.clone(), id));
    if let Some(key) = delivering_key(&row.requester, &row.delivery) {
        DELIVERING.insert(ctx, &(key, id));
    }
    REQUESTS.put(ctx, &id, &Stored { row, ticket, wait });
    Ok(id)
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
    let Some(stored) = REQUESTS.get(ctx, &id)? else {
        return Ok(());
    };
    let entry = expiry_of(ctx, &stored.row)?;
    let running = matches!(ctx.env().cause, Cause::Scheduled { entry: due } if due == entry);
    if !running {
        ctx.cancel(entry).await?;
    }
    REQUESTS.remove(ctx, &id);
    EXPIRIES.remove(ctx, &id);
    let Stored { row, ticket, .. } = stored;
    let call = Call::from(row);
    CALLS.put(ctx, &id, &Held { call, ticket });
    Ok(())
}

pub async fn queue<O: BorshSerialize>(
    ctx: &Ctx,
    queue: Queue,
    expire: impl Fn(u64) -> O,
) -> Result<u64, Error> {
    queue_to(ctx, queue, None, expire).await
}

pub async fn queue_to<O: BorshSerialize>(
    ctx: &Ctx,
    queue: Queue,
    node: Option<Vec<u8>>,
    expire: impl Fn(u64) -> O,
) -> Result<u64, Error> {
    let requester = called(ctx)?;
    let made = ctx.env().height;
    let wait = queue.wait.unwrap_or(DEFAULT_WAIT);
    let id = next_id(ctx)?;
    if let Some(node) = node {
        let expiry = scheduled(ctx, id, wait, expire).await?;
        let ticket = ctx.defer()?;
        if let Some(key) = delivering_key(&requester, &queue.delivery) {
            DELIVERING.insert(ctx, &(key, id));
        }
        let row = Row {
            id,
            requester,
            ask: queue.ask,
            node,
            delivery: queue.delivery,
            assigned: made,
            expiry,
        };
        ASSIGNED.insert(ctx, &(row.node.clone(), id));
        REQUESTS.put(ctx, &id, &Stored { row, ticket, wait });
        return Ok(id);
    }
    let expiry = match queue.unclaimed {
        Some(unclaimed) => Some(scheduled(ctx, id, unclaimed, expire).await?),
        None => None,
    };
    let ticket = ctx.defer()?;
    if let Some(key) = delivering_key(&requester, &queue.delivery) {
        DELIVERING.insert(ctx, &(key, id));
    }
    let queued = Queued {
        id,
        requester,
        ask: queue.ask,
        delivery: queue.delivery,
        made,
    };
    QUEUED.put(
        ctx,
        &id,
        &Waiting {
            queued,
            ticket,
            wait,
            expiry,
        },
    );
    Ok(id)
}

pub fn queued(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Queued>, Error> {
    let page = page.bounded(u64::from(MAX_PAGE));
    Ok(QUEUED.range(ctx, &page)?.map(|(_, waiting)| waiting.queued))
}

pub fn placed_owner(ctx: &QueryCtx, node: &[u8]) -> Result<Option<u64>, Error> {
    let program = ctx.env().role(abi::role::HALO)?.clone();
    let listed = halo::NODES.row_of(ctx, &program, &node.to_vec())?;
    Ok(listed.and_then(|listed| listed.owner))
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

pub fn placed_terms(
    ctx: &QueryCtx,
    id: abi::role::halo::PlacementId,
) -> Result<halo::Terms, Error> {
    let program = ctx.env().role(abi::role::HALO)?.clone();
    let terms = halo::TERMS.row_of(ctx, &program, &id)?;
    Ok(terms.unwrap_or_default())
}

pub const FOLLOWED: u32 = 0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Assigned<R = Row> {
    pub due: Vec<R>,
    pub left: Vec<R>,
    pub refused: Vec<(R, String)>,
}

impl<R> Default for Assigned<R> {
    fn default() -> Self {
        Assigned {
            due: Vec::new(),
            left: Vec::new(),
            refused: Vec::new(),
        }
    }
}

impl<R> Assigned<R> {
    pub fn lost(&mut self, restarted: &str) -> Vec<(R, String)> {
        let left = std::mem::take(&mut self.left).into_iter();
        let left = left.map(|row| (row, restarted.to_owned()));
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
    assigned_in(event, |keys| rows_assigned(ctx, &ctx.env().program, keys))
}

pub fn placed_calls_assigned(
    ctx: &QueryCtx,
    event: Handed,
) -> Result<Option<Assigned<Call>>, Error> {
    assigned_in(event, |keys| calls_assigned(ctx, &ctx.env().program, keys))
}

fn assigned_in<R: AssignedAt>(
    event: Handed,
    rows_of: impl Fn(Vec<Vec<u8>>) -> Result<Vec<R>, Error>,
) -> Result<Option<Assigned<R>>, Error> {
    let assigned = match event {
        Handed::Seeded {
            id: FOLLOWED,
            since,
            height,
            entries,
            after,
        } => {
            let keys = entries.into_iter().map(|(key, _)| key).collect();
            let rows = rows_of(keys)?;
            let (due, left) = match after {
                Seeding::Load => split_at_load(rows, since, height),
                Seeding::Cut => (in_window(rows, since, height), Vec::new()),
            };
            Assigned {
                due,
                left,
                refused: Vec::new(),
            }
        }
        Handed::Changed {
            id: FOLLOWED,
            since,
            height,
            writes,
        } => Assigned {
            due: in_window(rows_of(added(writes).collect())?, since, height),
            ..Assigned::default()
        },
        Handed::Unanswered {
            id: FOLLOWED,
            since,
            height,
            why,
            writes,
        } => {
            let rows = in_window(rows_of(added(writes).collect())?, since, height);
            let refused = rows.into_iter().map(|row| (row, why.clone())).collect();
            Assigned {
                refused,
                ..Assigned::default()
            }
        }
        _ => return Ok(None),
    };
    Ok(Some(assigned))
}

pub fn in_window<R: AssignedAt>(rows: Vec<R>, since: u64, height: u64) -> Vec<R> {
    rows.into_iter()
        .filter(|row| (since < row.assigned()) & (row.assigned() <= height))
        .collect()
}

pub fn split_at_load<R: AssignedAt>(rows: Vec<R>, since: u64, height: u64) -> (Vec<R>, Vec<R>) {
    let (left, after): (Vec<R>, Vec<R>) = rows.into_iter().partition(|row| row.assigned() <= since);
    (in_window(after, since, height), left)
}

fn added(writes: Vec<(Vec<u8>, Option<Vec<u8>>)>) -> impl Iterator<Item = Vec<u8>> {
    (writes.into_iter()).filter_map(|(key, value)| value.map(|_| key))
}

fn assigned_ids(keys: impl IntoIterator<Item = Vec<u8>>) -> Result<Vec<u64>, Error> {
    (keys.into_iter())
        .filter(|key| ASSIGNED.owns(key))
        .map(|key| ASSIGNED.key_of(&key).map(|(_, id)| id))
        .collect()
}

pub fn placed_assigned_to(ctx: &QueryCtx, node: &[u8]) -> Result<Vec<Row>, Error> {
    let program = &ctx.env().program;
    let newest = ASSIGNED.prefix_of(&node.to_vec()).reverse();
    let page = newest.limit(u64::from(MAX_PAGE));
    let ids = ASSIGNED
        .rows_of(ctx, program, page)?
        .into_iter()
        .map(|(_, id)| id);
    rows_by_id(ctx, program, ids)
}

fn rows_assigned(
    ctx: &QueryCtx,
    program: &str,
    keys: impl IntoIterator<Item = Vec<u8>>,
) -> Result<Vec<Row>, Error> {
    rows_by_id(ctx, program, assigned_ids(keys)?)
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

fn rows_by_id(
    ctx: &QueryCtx,
    program: &str,
    ids: impl IntoIterator<Item = u64>,
) -> Result<Vec<Row>, Error> {
    let mut rows = Vec::new();
    for id in ids {
        let Some(stored) = REQUESTS.row_of(ctx, program, &id)? else {
            continue;
        };
        let mut row = stored.row;
        if let Some(expiry) = EXPIRIES.row_of(ctx, program, &id)? {
            row.expiry = expiry;
        }
        rows.push(row);
    }
    Ok(rows)
}

fn calls_assigned(ctx: &QueryCtx, program: &str, keys: Vec<Vec<u8>>) -> Result<Vec<Call>, Error> {
    let mut calls = Vec::new();
    for id in assigned_ids(keys)? {
        if let Some(stored) = REQUESTS.row_of(ctx, program, &id)? {
            calls.push(Call::from(stored.row));
            continue;
        }
        if let Some(held) = CALLS.row_of(ctx, program, &id)? {
            calls.push(held.call);
        }
    }
    Ok(calls)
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
    Ok(rows
        .into_iter()
        .map(|(_, waiting)| waiting.queued)
        .collect())
}

pub fn queued_rows() -> Vec<u8> {
    QUEUED.prefix_of(&()).start
}

pub fn waiting(ctx: &QueryCtx, id: u64) -> Result<Option<Queued>, Error> {
    Ok(QUEUED.get(ctx, &id)?.map(|waiting| waiting.queued))
}

pub async fn claim<O: BorshSerialize>(
    ctx: &Ctx,
    id: u64,
    expire: impl Fn(u64) -> O,
) -> Result<Row, Error> {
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
) -> Result<Row, Error> {
    let Waiting {
        queued,
        ticket,
        wait,
        expiry: unclaimed,
    } = QUEUED
        .get(ctx, &id)?
        .ok_or_else(|| not_found(format!("request {id} is not queued")))?;
    if let Some(unclaimed) = unclaimed {
        ctx.cancel(unclaimed).await?;
    }
    let expiry = scheduled(ctx, id, wait, expire).await?;
    let row = Row {
        id,
        requester: queued.requester,
        ask: queued.ask,
        node,
        delivery: queued.delivery,
        assigned: ctx.env().height,
        expiry,
    };
    QUEUED.remove(ctx, &id);
    ASSIGNED.insert(ctx, &(row.node.clone(), id));
    let stored = Stored {
        row: row.clone(),
        ticket,
        wait,
    };
    REQUESTS.put(ctx, &id, &stored);
    Ok(row)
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
    let waiting = QUEUED
        .get(ctx, &id)?
        .ok_or_else(|| not_found(format!("request {id} is not queued")))?;
    if let Some(unclaimed) = waiting.expiry {
        ctx.cancel(unclaimed).await?;
    }
    let queued = waiting.queued;
    let call = Call {
        id,
        requester: queued.requester,
        ask: ask.unwrap_or(queued.ask),
        node,
        delivery: queued.delivery,
        assigned: ctx.env().height,
    };
    QUEUED.remove(ctx, &id);
    ASSIGNED.insert(ctx, &(call.node.clone(), id));
    let held = Held {
        call: call.clone(),
        ticket: waiting.ticket,
    };
    CALLS.put(ctx, &id, &held);
    Ok(call)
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
    let waiting = QUEUED
        .get(ctx, &id)?
        .ok_or_else(|| not_found(format!("request {id} is not queued")))?;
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
    let answer = Err(refused);
    let queued = &waiting.queued;
    if let Some(data) = last_word(ctx, id, &answer) {
        tell(ctx, id, &queued.requester, &queued.delivery, data)?;
    }
    QUEUED.remove(ctx, &id);
    if let Some(key) = delivering_key(&queued.requester, &queued.delivery) {
        DELIVERING.remove(ctx, &(key, id));
    }
    ctx.resolve(waiting.ticket, answer)?;
    Ok(())
}

fn delivering_key(requester: &ProgramId, delivery: &Delivery) -> Option<Vec<u8>> {
    match delivery {
        Delivery::Whole => None,
        Delivery::Events { deliver } | Delivery::Batches { deliver } => {
            Some(abi::encode(&(requester.clone(), deliver.clone())))
        }
    }
}

pub fn delivering(
    ctx: &QueryCtx,
    requester: &ProgramId,
    delivery: &Delivery,
) -> Result<bool, Error> {
    let Some(key) = delivering_key(requester, delivery) else {
        return Ok(false);
    };
    let open = DELIVERING.range_of(ctx, &key, &PageRequest::first(1))?;
    Ok(!open.items.is_empty())
}

pub fn delivering_calls(
    ctx: &QueryCtx,
    requester: &ProgramId,
    delivery: &Delivery,
    page: &PageRequest,
) -> Result<PageResponse<u64>, Error> {
    let Some(key) = delivering_key(requester, delivery) else {
        return Err(invalid("a call delivered whole is named by no delivery"));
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
    let open = delivering_calls(ctx, &requester, delivery, &PageRequest::first(2))?.items;
    let id = match open.as_slice() {
        [id] => *id,
        [] => {
            return Err(not_found(format!(
                "{requester} has no open call delivered as it names"
            )));
        }
        _ => {
            return Err(wrong_state(format!(
                "{requester} has more than one open call delivered as it names"
            )));
        }
    };
    let ticket = ctx.defer()?;
    let waited_before = waited_on_by(ctx, id, ticket)?;
    let rejoined = Error::new(
        REJOINED,
        format!("{requester} waits on call {id} from a later run"),
    );
    ctx.resolve(waited_before, Err(rejoined))?;
    Ok(id)
}

fn waited_on_by(ctx: &ExecCtx, id: u64, ticket: Ticket) -> Result<Ticket, Error> {
    if let Some(mut stored) = REQUESTS.get(ctx, &id)? {
        let waited_before = std::mem::replace(&mut stored.ticket, ticket);
        REQUESTS.put(ctx, &id, &stored);
        return Ok(waited_before);
    }
    if let Some(mut held) = CALLS.get(ctx, &id)? {
        let waited_before = std::mem::replace(&mut held.ticket, ticket);
        CALLS.put(ctx, &id, &held);
        return Ok(waited_before);
    }
    let Some(mut waiting) = QUEUED.get(ctx, &id)? else {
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
    let assigned = ASSIGNED.range_of(ctx, &node.to_vec(), &page)?;
    let mut timed = Vec::new();
    for (_, id) in assigned.items {
        if let Some(stored) = REQUESTS.get(ctx, &id)? {
            timed.push(current(ctx, stored.row)?);
        }
    }
    Ok(PageResponse {
        height: assigned.height,
        items: timed,
        next: assigned.next,
    })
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

pub fn held(ctx: &QueryCtx, node: &[u8], up_to: u64) -> Result<u64, Error> {
    if up_to == 0 {
        return Ok(0);
    }
    let held = ASSIGNED.prefix_of(&node.to_vec()).limit(up_to);
    Ok(ASSIGNED.scan(ctx, held)?.len() as u64)
}

pub fn call_of(ctx: &QueryCtx, id: u64) -> Result<Option<Call>, Error> {
    if let Some(stored) = REQUESTS.get(ctx, &id)? {
        return Ok(Some(Call::from(stored.row)));
    }
    Ok(CALLS.get(ctx, &id)?.map(|held| held.call))
}

pub fn stream_next(ctx: &QueryCtx, id: u64) -> Result<u64, Error> {
    Ok(STREAMS.get(ctx, &id)?.unwrap_or_default().next)
}

pub fn delivered(ctx: &QueryCtx, id: u64) -> Result<bool, Error> {
    Ok(STREAMS.get(ctx, &id)?.is_some_and(|stream| stream.next > 0))
}

pub fn follow(
    ctx: &ExecCtx,
    renamed: &Renames,
    first: Option<u64>,
    last: Option<u64>,
) -> Result<(), Error> {
    let mut open = REQUESTS.prefix_of(&());
    let mut waiting = QUEUED.prefix_of(&());
    let mut calls = CALLS.prefix_of(&());
    if let Some(first) = first {
        open.start = REQUESTS.key(&first);
        waiting.start = QUEUED.key(&first);
        calls.start = CALLS.key(&first);
    }
    if let Some(last) = last {
        open.end = Some([REQUESTS.key(&last), vec![0]].concat());
        waiting.end = Some([QUEUED.key(&last), vec![0]].concat());
        calls.end = Some([CALLS.key(&last), vec![0]].concat());
    }
    for (id, mut stored) in REQUESTS.scan(ctx, open)? {
        if let Some(to) = renamed.moved(&stored.row.requester) {
            moved(ctx, id, &mut stored.row.requester, &stored.row.delivery, to);
            REQUESTS.put(ctx, &id, &stored);
        }
    }
    for (id, mut held) in QUEUED.scan(ctx, waiting)? {
        if let Some(to) = renamed.moved(&held.queued.requester) {
            moved(
                ctx,
                id,
                &mut held.queued.requester,
                &held.queued.delivery,
                to,
            );
            QUEUED.put(ctx, &id, &held);
        }
    }
    for (id, mut held) in CALLS.scan(ctx, calls)? {
        if let Some(to) = renamed.moved(&held.call.requester) {
            moved(ctx, id, &mut held.call.requester, &held.call.delivery, to);
            CALLS.put(ctx, &id, &held);
        }
    }
    Ok(())
}

fn moved(ctx: &ExecCtx, id: u64, requester: &mut ProgramId, delivery: &Delivery, to: &ProgramId) {
    if let Some(key) = delivering_key(requester, delivery) {
        DELIVERING.remove(ctx, &(key, id));
    }
    *requester = to.clone();
    if let Some(key) = delivering_key(requester, delivery) {
        DELIVERING.insert(ctx, &(key, id));
    }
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
        if let Some(mut stored) = REQUESTS.get(ctx, &id)?
            && let Some(ask) = recode(&stored.row.ask)?
        {
            stored.row.ask = ask;
            REQUESTS.put(ctx, &id, &stored);
        }
        if let Some(mut waiting) = QUEUED.get(ctx, &id)?
            && let Some(ask) = recode(&waiting.queued.ask)?
        {
            waiting.queued.ask = ask;
            QUEUED.put(ctx, &id, &waiting);
        }
        if let Some(mut held) = CALLS.get(ctx, &id)?
            && let Some(ask) = recode(&held.call.ask)?
        {
            held.call.ask = ask;
            CALLS.put(ctx, &id, &held);
        }
    }
    Ok((through < last).then_some(through))
}

pub fn row(ctx: &QueryCtx, id: u64) -> Result<Option<Row>, Error> {
    REQUESTS
        .get(ctx, &id)?
        .map(|stored| current(ctx, stored.row))
        .transpose()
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
        deliver_ready(ctx, opened.requester(), opened.delivery(), deliver, ready);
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
            (held.call, held.ticket, DEFAULT_WAIT)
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
    QUEUED.put(ctx, &id, &waiting);
    Ok(())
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

pub fn expire(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    expire_saying(ctx, id, no_last_word)
}

pub fn expire_saying(ctx: &ExecCtx, id: u64, last_word: LastWord) -> Result<(), Error> {
    let env = ctx.env();
    if let Some(waiting) = QUEUED.get(ctx, &id)? {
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

pub fn unheard(ctx: &ExecCtx, id: u64) -> Result<Option<Row>, Error> {
    if QUEUED.get(ctx, &id)?.is_some() {
        return Ok(None);
    }
    let stored = its_expiry(ctx, id)?;
    let whole = matches!(stored.row.delivery, Delivery::Whole);
    let delivered = STREAMS.get(ctx, &id)?.is_some_and(|stream| stream.next > 0);
    match whole || delivered {
        true => Ok(None),
        false => current(ctx, stored.row).map(Some),
    }
}

pub fn left(ctx: &QueryCtx, id: u64) -> Result<bool, Error> {
    let node = ctx.env().signer()?;
    if placed_on(ctx, &node)?.is_none() {
        return Ok(false);
    }
    let named = call_of(ctx, id)?.map(|call| call.node);
    Ok(named.is_none_or(|named| named != node))
}

pub async fn hand_unheard<O: BorshSerialize>(
    ctx: &Ctx,
    id: u64,
    node: Vec<u8>,
    ask: Vec<u8>,
    expire: impl Fn(u64) -> O,
) -> Result<Row, Error> {
    let Some(row) = unheard(ctx, id)? else {
        return Err(wrong_state(format!(
            "request {id} is not a call its node left unheard with nothing delivered"
        )));
    };
    let mut stored = open(ctx, id)?;
    let expiry = scheduled(ctx, id, stored.wait, expire).await?;
    ASSIGNED.remove(ctx, &(row.node, id));
    EXPIRIES.remove(ctx, &id);
    stored.row.node = node;
    stored.row.ask = ask;
    stored.row.assigned = ctx.env().height;
    stored.row.expiry = expiry;
    ASSIGNED.insert(ctx, &(stored.row.node.clone(), id));
    REQUESTS.put(ctx, &id, &stored);
    current(ctx, stored.row)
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
    REQUESTS
        .get(ctx, &id)?
        .ok_or_else(|| not_found(format!("no open request {id}")))
}

fn expiry_of(ctx: &QueryCtx, row: &Row) -> Result<EntryId, Error> {
    Ok(EXPIRIES.get(ctx, &row.id)?.unwrap_or(row.expiry))
}

fn current(ctx: &QueryCtx, mut row: Row) -> Result<Row, Error> {
    row.expiry = expiry_of(ctx, &row)?;
    Ok(row)
}

fn opened(ctx: &QueryCtx, id: u64) -> Result<Open, Error> {
    if let Some(stored) = REQUESTS.get(ctx, &id)? {
        return Ok(Open::Timed(stored));
    }
    CALLS
        .get(ctx, &id)?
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
) {
    if ready.is_empty() {
        return;
    }
    if let Delivery::Batches { .. } = delivery {
        let mut payload = deliver;
        payload.extend(abi::encode(&ready));
        ctx.emit_raw(requester.clone(), payload, Reply::Wanted);
        return;
    }
    for event in ready {
        let mut payload = deliver.clone();
        payload.extend(abi::encode(&event));
        ctx.emit_raw(requester.clone(), payload, Reply::Wanted);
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
    tell(ctx, id, &queued.requester, &queued.delivery, data)
}

fn tell(
    ctx: &ExecCtx,
    id: u64,
    requester: &ProgramId,
    delivery: &Delivery,
    data: Vec<u8>,
) -> Result<(), Error> {
    let Ok(deliver) = deliver_of(id, delivery) else {
        return Ok(());
    };
    let seq = STREAMS.get(ctx, &id)?.unwrap_or_default().next;
    let said = Event { id, seq, data };
    deliver_ready(ctx, requester, delivery, deliver.to_vec(), vec![said]);
    Ok(())
}

fn close(
    ctx: &ExecCtx,
    opened: Open,
    answer: Result<Vec<u8>, Error>,
    last_word: LastWord,
) -> Result<(), Error> {
    let call = opened.call();
    let id = call.id;
    if let Some(data) = last_word(ctx, id, &answer) {
        tell(ctx, id, &call.requester, &call.delivery, data)?;
    }
    REQUESTS.remove(ctx, &id);
    EXPIRIES.remove(ctx, &id);
    CALLS.remove(ctx, &id);
    ASSIGNED.remove(ctx, &(call.node, id));
    if let Some(key) = delivering_key(&call.requester, &call.delivery) {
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
