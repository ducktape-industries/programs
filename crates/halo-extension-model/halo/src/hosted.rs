//! The host calls the model placement makes: its secrets (the accounts and opener secret it holds,
//! their grants, a value sealed to it or another node), its randomness, a command in a folder of the
//! placement, this placement, the node's ops landed, queries, HOLD and a lock.
use abi::role::halo::{
    BLOBS_READ, BlobsRead, HOLD, LAND, LOCK, Lock, LockAsk, PLACEMENT, PROCESS, Placement,
    ProcessAsk, QUERY, QueryAsk, SECRETS, SecretAsk,
};
use abi::{Blob, BlobId};
use borsh::{BorshDeserialize, BorshSerialize};
use contract::Op;
use program::{Ctx, Error, decoded};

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

pub(crate) async fn made(ctx: &Ctx, name: &str, len: u8) -> Result<Vec<u8>, Error> {
    let ask = SecretAsk::Make {
        name: name.to_owned(),
        len,
    };
    let answer = ctx.call_raw(SECRETS, abi::encode(&ask)).await?;
    read("Vec<u8>", &answer)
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

pub(crate) async fn keep(ctx: &Ctx, name: &str, value: Vec<u8>) -> Result<(), Error> {
    let ask = SecretAsk::Put {
        name: name.to_owned(),
        value,
    };
    ctx.call_raw(SECRETS, abi::encode(&ask)).await.map(drop)
}

pub(crate) async fn process<T: BorshDeserialize>(ctx: &Ctx, ask: &ProcessAsk) -> Result<T, Error> {
    let answer = ctx.call_raw(PROCESS, abi::encode(ask)).await?;
    read("a process answer", &answer)
}

pub(crate) async fn placement(ctx: &Ctx) -> Result<Placement, Error> {
    let answer = ctx.call_raw(PLACEMENT, Vec::new()).await?;
    read("Placement", &answer)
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

pub(crate) async fn asked<Q: BorshSerialize, R: BorshDeserialize>(
    ctx: &Ctx,
    program: &str,
    query: &Q,
) -> Result<R, Error> {
    let asked = QueryAsk {
        program: program.to_owned(),
        query: abi::encode(query),
    };
    let answer = ctx.call_raw(QUERY, abi::encode(&asked)).await?;
    abi::decode(&answer).map_err(program::kernel::error_from)
}
