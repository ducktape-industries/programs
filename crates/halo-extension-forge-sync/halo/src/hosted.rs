//! What the placed code asks its host: this placement and who else is placed, its locks, the blobs it
//! puts and lets go, and the ops it lands, telling a pack that moved on from a failure.
use abi::BlobId;
use abi::role::halo::{
    BLOBS_PUT, BlobsAsk, BlobsPut, LAND, LOCK, LockAsk, PLACEMENT, Placement, QUERY, QueryAsk,
};
use blob::contract::{Op as Blobs, Released};
use borsh::{BorshDeserialize, BorshSerialize};
use forge_contract::PACK_KIND;
use halo_contract::{Query as HaloQuery, Reply as HaloReply};
use program::{Ctx, Error, ProgramId, code, kernel::error_from, unexpected_reply, wrong_state};

fn decoded<T: BorshDeserialize>(bytes: &[u8]) -> Result<T, Error> {
    abi::decode(bytes).map_err(error_from)
}

pub(crate) async fn query<Q: BorshSerialize, R: BorshDeserialize>(
    ctx: &Ctx,
    program: &ProgramId,
    query: &Q,
) -> Result<R, Error> {
    let ask = QueryAsk {
        program: program.clone(),
        query: abi::encode(query),
    };
    decoded(&ctx.call_raw(QUERY, abi::encode(&ask)).await?)
}

pub(crate) async fn node(ctx: &Ctx) -> Result<Vec<u8>, Error> {
    let placement: Placement = decoded(&ctx.call_raw(PLACEMENT, []).await?)?;
    Ok(placement.node)
}

pub(crate) async fn is_placed(ctx: &Ctx, node: &[u8]) -> Result<bool, Error> {
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    let asked = HaloQuery::SlotOf {
        program: ctx.env().program.clone(),
        node: node.to_vec(),
    };
    match query(ctx, &halo, &asked).await? {
        HaloReply::SlotOf(slot) => Ok(slot.is_some()),
        other => Err(unexpected_reply(&halo, "SlotOf", &other)),
    }
}

pub(crate) async fn lock<T: BorshDeserialize>(ctx: &Ctx, ask: LockAsk) -> Result<T, Error> {
    decoded(&ctx.call_raw(LOCK, abi::encode(&ask)).await?)
}

pub(crate) async fn put(ctx: &Ctx, pack: Vec<u8>) -> Result<(u64, BlobId), Error> {
    let ask = BlobsAsk {
        blobs: vec![(PACK_KIND.to_owned(), pack)],
    };
    let put: BlobsPut = decoded(&ctx.call_raw(BLOBS_PUT, abi::encode(&ask)).await?)?;
    match (put.bundle, put.blobs.as_slice()) {
        (Some(bundle), [blob]) => Ok((bundle, *blob)),
        _ => Err(wrong_state(
            "the node put a pack as other than one blob of one bundle",
        )),
    }
}

async fn land(ctx: &Ctx, program: ProgramId, op: Vec<u8>) -> Result<Vec<u8>, Error> {
    ctx.call_raw(LAND, abi::encode(&(program, op))).await
}

pub(crate) async fn landed(ctx: &Ctx, op: &forge_sync::Op) -> Result<bool, Error> {
    match land(ctx, ctx.env().program.clone(), abi::encode(op)).await {
        Ok(_) => Ok(true),
        Err(refused) if [code::NOT_FOUND, code::WRONG_STATE].contains(&refused.code.as_str()) => {
            Ok(false)
        }
        Err(refused) => Err(refused),
    }
}

pub(crate) async fn release(ctx: &Ctx, bundle: u64) -> Result<(), Error> {
    let blobs = ctx.env().role(abi::role::BLOBS)?.clone();
    let mut from = Some(bundle);
    while let Some(at) = from {
        let op = Blobs::Release {
            from: at,
            to: bundle + 1,
            kind: PACK_KIND.to_owned(),
        };
        let released: Released = decoded(&land(ctx, blobs.clone(), abi::encode(&op)).await?)?;
        from = released.next;
    }
    Ok(())
}
