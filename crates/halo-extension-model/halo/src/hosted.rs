//! The host calls the model placement makes: its secrets (the accounts it holds, their grants, a value
//! sealed to it or another node), its randomness, this placement, the node's ops landed, queries, a
//! lane's streams and feeds, HOLD and a lock.
use abi::role::halo::{
    BLOBS_READ, BlobsRead, Capability, HOLD, LAND, LANE, LOCK, LaneAsk, Lock, LockAsk, PLACEMENT,
    Placement, QUERY, QUERY_AT, QUERY_HERE, QueryAsk, QueryAt, QueryHere, SECRETS, SecretAsk,
    StreamId,
};
use abi::{Blob, BlobId};
use borsh::{BorshDeserialize, BorshSerialize};
use contract::Op;
use program::{Ctx, Error, decoded, invalid, wrong_state};

fn read<T: BorshDeserialize>(shape: &str, bytes: &[u8]) -> Result<T, Error> {
    decoded(contract::PROGRAM, shape, bytes)
}

pub(crate) async fn blobs(ctx: &Ctx, ids: Vec<BlobId>) -> Result<Vec<Option<Blob>>, Error> {
    let answer = ctx
        .call_raw(BLOBS_READ, abi::encode(&BlobsRead { ids }))
        .await?;
    read("Vec<Option<Blob>>", &answer)
}

pub(crate) async fn secret(ctx: &Ctx, name: &str) -> Result<Option<Vec<u8>>, Error> {
    let ask = SecretAsk::Get {
        name: name.to_owned(),
    };
    let answer = ctx.call_raw(SECRETS, abi::encode(&ask)).await?;
    read("Option<Vec<u8>>", &answer)
}

pub(crate) async fn opened(ctx: &Ctx, sealed: Vec<u8>) -> Result<Vec<u8>, Error> {
    let answer = ctx
        .call_raw(SECRETS, abi::encode(&SecretAsk::Open { sealed }))
        .await?;
    read("Vec<u8>", &answer)
}

pub(crate) async fn sealed(ctx: &Ctx, to: Vec<u8>, plain: Vec<u8>) -> Result<Vec<u8>, Error> {
    let answer = ctx
        .call_raw(SECRETS, abi::encode(&SecretAsk::Seal { to, plain }))
        .await?;
    read("Vec<u8>", &answer)
}

/// `value` as `opened` opens it for this program, on the computer `node` alone.
pub(crate) async fn sealed_here(ctx: &Ctx, node: &[u8], value: Vec<u8>) -> Result<Vec<u8>, Error> {
    let ed25519: [u8; 32] = node
        .try_into()
        .map_err(|_| wrong_state(format!("node {} is no ed25519 key", abi::hex(node))))?;
    let recipient = delivery::node_recipient(&ed25519)
        .map_err(|refused| wrong_state(format!("node {}: {refused}", abi::hex(node))))?;
    let plain = abi::encode(&(ctx.env().program.clone(), value));
    sealed(ctx, recipient.to_vec(), plain).await
}

pub(crate) async fn keep(ctx: &Ctx, name: &str, value: Vec<u8>) -> Result<(), Error> {
    let ask = SecretAsk::Put {
        name: name.to_owned(),
        value,
    };
    ctx.call_raw(SECRETS, abi::encode(&ask)).await.map(drop)
}

pub(crate) async fn forget(ctx: &Ctx, name: &str) -> Result<(), Error> {
    let ask = SecretAsk::Remove {
        name: name.to_owned(),
    };
    ctx.call_raw(SECRETS, abi::encode(&ask)).await.map(drop)
}

pub(crate) async fn placement(ctx: &Ctx) -> Result<Placement, Error> {
    let answer = ctx.call_raw(PLACEMENT, Vec::new()).await?;
    read("Placement", &answer)
}

/// Whether this computer lets model keep secrets. One that doesn't holds only accounts that need
/// nothing, such as a server of its owner's.
pub(crate) fn keeps_secrets(placement: &Placement) -> bool {
    placement.grants.contains(&Capability::Secrets)
}

pub(crate) fn land(
    ctx: &Ctx,
    op: &Op,
) -> impl std::future::Future<Output = Result<Vec<u8>, Error>> + use<> {
    let asked = (ctx.env().program.clone(), abi::encode(op));
    ctx.call_raw(LAND, abi::encode(&asked))
}

pub(crate) async fn hold(ctx: &Ctx) -> Result<(), Error> {
    ctx.call_raw(HOLD, Vec::new()).await.map(drop)
}

pub(crate) async fn lock(ctx: &Ctx, name: &str) -> Result<Lock, Error> {
    let ask = LockAsk::Take {
        name: name.as_bytes().to_vec(),
    };
    let answer = ctx.call_raw(LOCK, abi::encode(&ask)).await?;
    read("Lock", &answer)
}

pub(crate) async fn unlock(ctx: &Ctx, name: &str) -> Result<(), Error> {
    let ask = LockAsk::Release {
        name: name.as_bytes().to_vec(),
    };
    ctx.call_raw(LOCK, abi::encode(&ask)).await.map(drop)
}

pub(crate) async fn random(ctx: &Ctx, len: u8) -> Result<Vec<u8>, Error> {
    let ask = SecretAsk::Random { len };
    let answer = ctx.call_raw(SECRETS, abi::encode(&ask)).await?;
    read("Vec<u8>", &answer)
}

/// Bytes nobody else can know, as many as a key has.
pub(crate) async fn drawn(ctx: &Ctx) -> Result<[u8; 32], Error> {
    let drawn = random(ctx, 32).await?;
    drawn
        .try_into()
        .map_err(|_| invalid("this computer drew fewer bytes than it was asked for"))
}

pub(crate) async fn lane(ctx: &Ctx, ask: &LaneAsk) -> Result<Vec<u8>, Error> {
    ctx.call_raw(LANE, abi::encode(ask)).await
}

pub(crate) async fn queried(ctx: &Ctx, program: &str, query: Vec<u8>) -> Result<Vec<u8>, Error> {
    let asked = QueryAsk {
        program: program.to_owned(),
        query,
    };
    ctx.call_raw(QUERY, abi::encode(&asked)).await
}

pub(crate) async fn asked<Q: BorshSerialize, R: BorshDeserialize>(
    ctx: &Ctx,
    program: &str,
    query: &Q,
) -> Result<R, Error> {
    let answer = queried(ctx, program, abi::encode(query)).await?;
    abi::decode(&answer).map_err(program::kernel::error_from)
}

pub(crate) async fn asked_here(ctx: &Ctx, asked: &QueryHere) -> Result<Vec<u8>, Error> {
    ctx.call_raw(QUERY_HERE, abi::encode(asked)).await
}

pub(crate) async fn asked_from<Q: BorshSerialize, R: BorshDeserialize>(
    ctx: &Ctx,
    height: u64,
    program: &str,
    query: &Q,
) -> Result<R, Error> {
    let asked = QueryAt {
        height,
        program: program.to_owned(),
        query: abi::encode(query),
    };
    let answer = ctx.call_raw(QUERY_AT, abi::encode(&asked)).await?;
    abi::decode(&answer).map_err(program::kernel::error_from)
}

/// What the far end of `stream` said, at most `most` bytes.
pub(crate) async fn lane_read(ctx: &Ctx, stream: StreamId, most: usize) -> Result<Vec<u8>, Error> {
    let mut whole = Vec::new();
    loop {
        let bytes = lane(ctx, &LaneAsk::Read { stream }).await?;
        if bytes.is_empty() {
            return Ok(whole);
        }
        whole.extend(bytes);
        if whole.len() > most {
            return Err(invalid(format!(
                "an ask on this lane has at most {most} bytes"
            )));
        }
    }
}
