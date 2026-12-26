//! The host calls the relay makes: its lane's streams and kept peers (`lane`), proofs of its rows
//! (`prove`, `prove.from`), the set changes its node kept (`prove.changes`), other programs' answers
//! (`query`), the rows it hears of (`follow`), the node's own ops (`submit`, `land`), its node, locks
//! and blobs.
use abi::BlobId;
use abi::prove::{Changes, Prove, ProveChanges, Proved};
use abi::role;
use abi::role::halo::{
    BLOBS_PUT, BlobsAsk, BlobsPut, Coordinator, FOLLOW, FollowAsk, KeptPeer, LAND,
    LANE as LANE_TARGET, LOCK, LaneAsk, Lock, LockAsk, MAX_PAGE, PLACEMENT, PROVE, PROVE_CHANGES,
    PROVE_FROM, Placement, QUERY, QueryAsk, SUBMIT, StreamId,
};
use blob::contract::Op as Blobs;
use borsh::{BorshDeserialize, BorshSerialize};
use crosspond_contract::{Carriage, Coordinators, Op};
use program::awaiting::Call;
use program::{Ctx, Error};

use crate::LANE;

fn decoded<T: BorshDeserialize>(bytes: &[u8]) -> Result<T, Error> {
    abi::decode(bytes).map_err(program::kernel::error_from)
}

pub(crate) fn crosspond(ctx: &Ctx) -> Result<String, Error> {
    let env = ctx.env();
    let bound = env
        .roles
        .bound(role::CROSSPOND)
        .map_err(program::kernel::error_from)?;
    Ok(bound.clone())
}

pub(crate) async fn follow(ctx: &Ctx, ask: &FollowAsk) -> Result<(), Error> {
    ctx.call_raw(FOLLOW, abi::encode(ask)).await.map(drop)
}

async fn lane(ctx: &Ctx, ask: &LaneAsk) -> Result<Vec<u8>, Error> {
    ctx.call_raw(LANE_TARGET, abi::encode(ask)).await
}

pub(crate) async fn open(
    ctx: &Ctx,
    to: &[u8],
    at: Option<&str>,
    meta: &[u8],
) -> Result<StreamId, Error> {
    let ask = LaneAsk::Open {
        lane: LANE.to_owned(),
        to: to.to_vec(),
        at: at.map(str::to_owned),
        meta: meta.to_vec(),
    };
    decoded(&lane(ctx, &ask).await?)
}

pub(crate) async fn read(ctx: &Ctx, stream: StreamId) -> Result<Vec<u8>, Error> {
    lane(ctx, &LaneAsk::Read { stream }).await
}

pub(crate) async fn write(ctx: &Ctx, stream: StreamId, bytes: Vec<u8>) -> Result<(), Error> {
    lane(ctx, &LaneAsk::Write { stream, bytes }).await.map(drop)
}

pub(crate) async fn finish(ctx: &Ctx, stream: StreamId) -> Result<(), Error> {
    lane(ctx, &LaneAsk::Finish { stream }).await.map(drop)
}

pub(crate) async fn prove(ctx: &Ctx, asked: &Prove) -> Result<(u64, Proved), Error> {
    let answer = ctx.call_raw(PROVE, abi::encode(asked)).await?;
    decoded(&answer)
}

pub(crate) async fn proves_from(ctx: &Ctx, height: u64) -> Result<(), Error> {
    ctx.call_raw(PROVE_FROM, abi::encode(&height))
        .await
        .map(drop)
}

pub(crate) async fn asked<Q: BorshSerialize, R: BorshDeserialize>(
    ctx: &Ctx,
    program: &str,
    query: &Q,
) -> Result<R, Error> {
    let asked = QueryAsk {
        program: program.to_owned(),
        query: abi::encode(query),
    };
    decoded(&ctx.call_raw(QUERY, abi::encode(&asked)).await?)
}

pub(crate) async fn changes(ctx: &Ctx, after: Option<u64>) -> Result<Changes, Error> {
    let asked = ProveChanges {
        program: crosspond(ctx)?,
        after,
        limit: MAX_PAGE,
    };
    let answer = ctx.call_raw(PROVE_CHANGES, abi::encode(&asked)).await?;
    decoded(&answer)
}

pub(crate) async fn submit(ctx: &Ctx, op: &Op) -> Result<(), Error> {
    let asked = (crosspond(ctx)?, abi::encode(op));
    ctx.call_raw(SUBMIT, abi::encode(&asked)).await.map(drop)
}

pub(crate) async fn land(ctx: &Ctx, op: &Op) -> Result<(), Error> {
    landed(ctx, op).await.map(drop)
}

pub(crate) async fn landed(ctx: &Ctx, op: &Op) -> Result<Vec<u8>, Error> {
    landing(ctx, op)?.await
}

pub(crate) fn landing(ctx: &Ctx, op: &Op) -> Result<Call, Error> {
    let asked = (crosspond(ctx)?, abi::encode(op));
    let mut sent = ctx.call_raw(LAND, abi::encode(&asked));
    sent.ticket()?;
    Ok(sent)
}

pub(crate) async fn keep(
    ctx: &Ctx,
    peers: Vec<KeptPeer>,
    coordinators: Vec<Coordinator>,
) -> Result<(), Error> {
    let ask = LaneAsk::Keep {
        peers,
        coordinators,
    };
    lane(ctx, &ask).await.map(drop)
}

pub(crate) async fn coordinators(ctx: &Ctx) -> Result<Coordinators, Error> {
    match of_halo(ctx, &halo_contract::Query::Coordinators).await? {
        halo_contract::Reply::Coordinators(coordinators) => Ok(coordinators),
        _ => Err(program::wrong_state(
            "halo answered Coordinators with another reply",
        )),
    }
}

pub(crate) async fn runs(ctx: &Ctx, node: &[u8]) -> Result<bool, Error> {
    let ask = halo_contract::Query::SlotOf {
        program: crosspond(ctx)?,
        node: node.to_vec(),
    };
    match of_halo(ctx, &ask).await? {
        halo_contract::Reply::SlotOf(slot) => Ok(slot.is_some()),
        _ => Err(program::wrong_state(
            "halo answered SlotOf with another reply",
        )),
    }
}

async fn of_halo(ctx: &Ctx, ask: &halo_contract::Query) -> Result<halo_contract::Reply, Error> {
    let env = ctx.env();
    let halo = env
        .roles
        .bound(role::HALO)
        .map_err(program::kernel::error_from)?;
    asked(ctx, halo, ask).await
}

pub(crate) async fn holds(ctx: &Ctx, carriage: &Carriage) -> Result<bool, Error> {
    use blob::contract::{Query, Reply};
    let blobs = ctx.env().role(role::BLOBS)?.clone();
    let query = Query::Held {
        blob: carriage.blob,
    };
    let holding = match asked::<Query, Reply>(ctx, &blobs, &query).await? {
        Reply::Held(holding) => holding,
        other => return Err(program::unexpected_reply(&blobs, "Held", &other)),
    };
    Ok(holding.is_some_and(|holding| {
        let header = blob::header(&holding.kind, carriage.len).len() as u64;
        holding.len.checked_sub(header) == Some(carriage.len)
    }))
}

pub(crate) async fn placement(ctx: &Ctx) -> Result<Placement, Error> {
    decoded(&ctx.call_raw(PLACEMENT, Vec::new()).await?)
}

pub(crate) async fn named(ctx: &Ctx) -> Result<bool, Error> {
    let node = placement(ctx).await?.node;
    let named = crosspond::placed::named(ctx, &crosspond(ctx)?)?;
    Ok(named.iter().any(|relay| relay.key == node))
}

pub(crate) async fn lock(ctx: &Ctx, name: Vec<u8>) -> Result<Lock, Error> {
    decoded(
        &ctx.call_raw(LOCK, abi::encode(&LockAsk::Take { name }))
            .await?,
    )
}

pub(crate) async fn unlock(ctx: &Ctx, name: Vec<u8>) -> Result<(), Error> {
    let ask = LockAsk::Release { name };
    ctx.call_raw(LOCK, abi::encode(&ask)).await.map(drop)
}

pub(crate) fn not_yet(why: impl Into<String>) -> Error {
    Error::new(program::code::NOT_YET, why)
}

pub(crate) async fn alone(
    ctx: &Ctx,
    name: &str,
    work: impl Future<Output = Result<(), Error>>,
) -> Result<(), Error> {
    if lock(ctx, name.into()).await? == Lock::Busy {
        return Err(not_yet(format!("another run is at {name}")));
    }
    let ran = work.await;
    unlock(ctx, name.into()).await?;
    ran
}

pub(crate) async fn put(ctx: &Ctx, kind: String, body: Vec<u8>) -> Result<u64, Error> {
    let ask = BlobsAsk {
        blobs: vec![(kind, body)],
    };
    let put: BlobsPut = decoded(&ctx.call_raw(BLOBS_PUT, abi::encode(&ask)).await?)?;
    let bundled = put.bundle;
    bundled.ok_or_else(|| program::wrong_state("the node put a blob in no bundle"))
}

pub(crate) async fn taken(ctx: &Ctx, blobs: Vec<BlobId>) -> Result<(), Error> {
    match blobs.is_empty() {
        true => Ok(()),
        false => of_blobs(ctx, &Blobs::Taken { blobs }).await,
    }
}

pub(crate) async fn release(ctx: &Ctx, bundle: u64, kind: String) -> Result<(), Error> {
    let its_own = Blobs::Release {
        from: bundle,
        to: bundle + 1,
        kind,
    };
    of_blobs(ctx, &its_own).await
}

async fn of_blobs(ctx: &Ctx, op: &Blobs) -> Result<(), Error> {
    let asked = (ctx.env().role(role::BLOBS)?.clone(), abi::encode(op));
    ctx.call_raw(SUBMIT, abi::encode(&asked)).await.map(drop)
}
