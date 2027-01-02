//! The host calls this placement makes: the approved command started, written to, read and stopped, the
//! asks its `ducktape` makes heard and answered, blobs read, a query of acp's own now or at a height to
//! come, another program's code asked here, and an op of the node's own landed.
use abi::role::halo::{
    ApprovedAsk, ApprovedSaid, ApprovedStart, BLOBS_READ, BlobsRead, LAND, PLACEMENT, PROCESS,
    Placement, ProcessAsk, QUERY, QUERY_AT, QUERY_HERE, QueryAsk, QueryAt, QueryHere, Started,
    Stopped,
};
use abi::{Blob, BlobId};
use acp::{Op, PROGRAM, Query, Reply};
use borsh::BorshDeserialize;
use model_wire::{Request, named};
use program::{Ctx, Error, all, decoded, wrong_state};
use serde_json::{Value, json};

pub(crate) async fn placement(ctx: &Ctx) -> Result<Placement, Error> {
    let answer = ctx.call_raw(PLACEMENT, Vec::new()).await?;
    decoded(PROGRAM, "Placement", &answer)
}

pub(crate) async fn land(ctx: &Ctx, op: &Op) -> Result<(), Error> {
    let asked = (ctx.env().program.clone(), abi::encode(op));
    ctx.call_raw(LAND, abi::encode(&asked)).await.map(drop)
}

async fn process<T: BorshDeserialize>(ctx: &Ctx, ask: &ProcessAsk) -> Result<T, Error> {
    let answer = ctx.call_raw(PROCESS, abi::encode(ask)).await?;
    abi::decode(&answer).map_err(program::kernel::error_from)
}

/// The command that was started under a name, which a turn's own is its number, while it stands on this
/// computer.
pub(crate) async fn held(ctx: &Ctx, name: impl ToString) -> Result<Option<Started>, Error> {
    let name = name.to_string();
    process(ctx, &ProcessAsk::Held { name }).await
}

pub(crate) async fn start(
    ctx: &Ctx,
    name: impl ToString,
    command: String,
) -> Result<ApprovedStart, Error> {
    let name = name.to_string();
    process(ctx, &ProcessAsk::StartApproved { name, command }).await
}

pub(crate) async fn write(ctx: &Ctx, id: u64, line: &Value) -> Result<(), Error> {
    let bytes = format!("{line}\n").into_bytes();
    process(ctx, &ProcessAsk::WriteApproved { id, bytes }).await
}

pub(crate) async fn read(ctx: &Ctx, id: u64, from: u64) -> Result<ApprovedSaid, Error> {
    process(ctx, &ProcessAsk::ReadApproved { id, from }).await
}

pub(crate) async fn next_ask(
    ctx: &Ctx,
    id: u64,
    held: Vec<String>,
) -> Result<Option<ApprovedAsk>, Error> {
    process(ctx, &ProcessAsk::HearApproved { id, held }).await
}

pub(crate) async fn answer(
    ctx: &Ctx,
    id: u64,
    ask: String,
    answer: Result<Value, &str>,
) -> Result<(), Error> {
    let answer = match answer {
        Ok(answered) => json!({ "answered": answered }),
        Err(why) => json!({ "refused": why }),
    };
    let answer = answer.to_string().into_bytes();
    process(ctx, &ProcessAsk::AnswerApproved { id, ask, answer }).await
}

/// Answers once the command has ended.
pub(crate) async fn stop(ctx: &Ctx, id: u64) -> Result<(), Error> {
    let _how_it_ended: Option<Stopped> = process(ctx, &ProcessAsk::Stop { id }).await?;
    Ok(())
}

pub(crate) async fn blobs(ctx: &Ctx, ids: Vec<BlobId>) -> Result<Vec<u8>, Error> {
    let answer = ctx
        .call_raw(BLOBS_READ, abi::encode(&BlobsRead { ids }))
        .await?;
    let blobs: Vec<Option<Blob>> = decoded(PROGRAM, "Vec<Option<Blob>>", &answer)?;
    let mut joined = Vec::new();
    for blob in blobs {
        let blob = blob.ok_or_else(|| wrong_state("a blob it is in is no longer held"))?;
        joined.extend(blob.body);
    }
    Ok(joined)
}

/// Puts the pictures a request names in place of carrying them back in it, each that can't be read here
/// as words.
pub(crate) async fn with_its_pictures(ctx: &Ctx, request: &mut Request) -> Result<(), String> {
    let kept = named::kept(request);
    let read = all(kept.iter().map(|blob| picture(ctx, blob))).await;
    let read = kept.into_iter().zip(read).collect();
    named::show(request, &read).map_err(|failure| failure.message)
}

async fn picture(ctx: &Ctx, blob: &str) -> Result<Vec<u8>, String> {
    let digest = abi::unhex(blob).and_then(|digest| digest.try_into().ok());
    let id = BlobId::Sha256(digest.ok_or("it is no blob's id")?);
    let read = blobs(ctx, vec![id]).await;
    read.map_err(|error| format!("this computer could not read it: {}", error.message))
}

pub(crate) async fn asked(ctx: &Ctx, query: &Query) -> Result<Reply, Error> {
    let ask = QueryAsk {
        program: ctx.env().program.clone(),
        query: abi::encode(query),
    };
    let answer = ctx.call_raw(QUERY, abi::encode(&ask)).await?;
    decoded(PROGRAM, "Reply", &answer)
}

pub(crate) async fn asked_here(ctx: &Ctx, ask: &QueryHere) -> Result<Vec<u8>, Error> {
    ctx.call_raw(QUERY_HERE, abi::encode(ask)).await
}

/// Whether whoever asked for the turn would have it end where it stands. Unread, it goes on.
pub(crate) async fn is_enough(ctx: &Ctx, id: u64) -> bool {
    says_yes(ctx, &Query::Enough { id }).await
}

/// Whether whoever asked for the turn has something for its agent that can't wait for its end.
pub(crate) async fn is_interrupted(ctx: &Ctx, id: u64, has_worked: bool) -> bool {
    says_yes(ctx, &Query::Interrupts { id, has_worked }).await
}

async fn says_yes(ctx: &Ctx, query: &Query) -> bool {
    matches!(asked(ctx, query).await, Ok(Reply::Enough(true)))
}

/// What came of these calls by the block at that height, answered once the network is there.
pub(crate) async fn returned(
    ctx: &Ctx,
    height: u64,
    id: u64,
    calls: Vec<String>,
) -> Result<Vec<Option<Vec<BlobId>>>, Error> {
    let ask = QueryAt {
        height,
        program: ctx.env().program.clone(),
        query: abi::encode(&Query::Returned { id, calls }),
    };
    let answer = ctx.call_raw(QUERY_AT, abi::encode(&ask)).await?;
    match decoded(PROGRAM, "Reply", &answer)? {
        Reply::Returned(returned) => Ok(returned),
        _ => Err(wrong_state("acp answered Returned with another reply")),
    }
}
