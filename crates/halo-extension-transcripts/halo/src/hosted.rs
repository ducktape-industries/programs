//! The host calls this placement makes: a run confined on the computer and waited on, or found by
//! its name when an earlier load left it, blobs read, a hold, an op of the node's own landed, and
//! what its runs left let go of.
use abi::role::halo::{
    BLOBS_READ, BlobsRead, HOLD, KeptFiles, LAND, PLACEMENT, PROCESS, Placement, ProcessAsk, QUERY,
    QueryAsk, Started, Steps, Waited,
};
use abi::{Blob, BlobId};
use blob::contract::{Op as Blobs, Query, Reply};
use blob::parts::KIND;
use borsh::{BorshDeserialize, BorshSerialize};
use program::{Ctx, Error, ProgramId, decoded, wrong_state};

fn read<T: BorshDeserialize>(shape: &str, bytes: &[u8]) -> Result<T, Error> {
    decoded(transcripts::PROGRAM, shape, bytes)
}

pub(crate) async fn placement(ctx: &Ctx) -> Result<Placement, Error> {
    let answer = ctx.call_raw(PLACEMENT, Vec::new()).await?;
    read("Placement", &answer)
}

pub(crate) async fn hold(ctx: &Ctx) -> Result<(), Error> {
    ctx.call_raw(HOLD, Vec::new()).await.map(drop)
}

pub(crate) async fn land(
    ctx: &Ctx,
    program: &ProgramId,
    op: &impl BorshSerialize,
) -> Result<(), Error> {
    let asked = (program.clone(), abi::encode(op));
    ctx.call_raw(LAND, abi::encode(&asked)).await.map(drop)
}

/// Ends the node's custody of all each of these runs left, by its log. What cannot be let go of
/// stays held, and nobody waits on it.
pub(crate) async fn let_go(ctx: &Ctx, logs: Vec<BlobId>) {
    program::all(logs.into_iter().map(|log| released(ctx, log))).await;
}

async fn released(ctx: &Ctx, log: BlobId) -> Result<(), Error> {
    let blobs = ctx.env().role(abi::role::BLOBS)?.clone();
    let ask = QueryAsk {
        program: blobs.clone(),
        query: abi::encode(&Query::Held { blob: log }),
    };
    let answer = ctx.call_raw(QUERY, abi::encode(&ask)).await?;
    let Reply::Held(Some(holding)) = read("Reply", &answer)? else {
        return Ok(());
    };
    let release = Blobs::Release {
        from: holding.bundle,
        to: holding.bundle + 1,
        kind: KIND.to_owned(),
    };
    land(ctx, &blobs, &release).await
}

pub(crate) async fn blobs(ctx: &Ctx, ids: Vec<BlobId>) -> Result<Vec<u8>, Error> {
    let answer = ctx
        .call_raw(BLOBS_READ, abi::encode(&BlobsRead { ids }))
        .await?;
    let blobs: Vec<Option<Blob>> = read("Vec<Option<Blob>>", &answer)?;
    let mut joined = Vec::new();
    for blob in blobs {
        let blob = blob.ok_or_else(|| wrong_state("a blob it is in is no longer held"))?;
        joined.extend(blob.body);
    }
    Ok(joined)
}

async fn process<T: BorshDeserialize>(ctx: &Ctx, ask: &ProcessAsk) -> Result<T, Error> {
    let answer = ctx.call_raw(PROCESS, abi::encode(ask)).await?;
    abi::decode(&answer).map_err(program::kernel::error_from)
}

pub(crate) async fn ran(ctx: &Ctx, steps: Steps) -> Result<KeptFiles, Error> {
    let name = steps.name.clone();
    let held: Option<Started> = process(ctx, &ProcessAsk::Held { name }).await?;
    let started = match held {
        Some(started) => started,
        None => process(ctx, &ProcessAsk::Steps(steps)).await?,
    };
    let next = ProcessAsk::NextFiles {
        id: started.id,
        every_ms: None,
    };
    loop {
        match process(ctx, &next).await? {
            Waited::KeptFiles(kept) => return Ok(kept),
            Waited::Beat | Waited::Logged { .. } | Waited::Phase(_) => continue,
            _ => {
                return Err(wrong_state(
                    "the host answered a confined run as it answers a command",
                ));
            }
        }
    }
}
