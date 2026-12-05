//! The host calls the model placement makes: http opened and read a chunk at a time, its secrets
//! (the accounts and opener secret it holds, their grants, a value sealed to it or another node),
//! this placement, the node's own ops, HOLD and a grant's lock.
use abi::role::halo::http::{Head, Opened};
use abi::role::halo::{
    BLOBS_READ, BlobsRead, HOLD, HTTP_NEXT, HTTP_OPEN, LOCK, Lock, LockAsk, PLACEMENT, Placement,
    SECRETS, SUBMIT, SecretAsk,
};
use abi::{Blob, BlobId};
use borsh::BorshDeserialize;
use contract::Op;
use program::{Ctx, Error, decoded};

fn read<T: BorshDeserialize>(shape: &str, bytes: &[u8]) -> Result<T, Error> {
    decoded(contract::PROGRAM, shape, bytes)
}

pub(crate) async fn open(ctx: &Ctx, head: &Head, body: Vec<u8>) -> Result<Opened, Error> {
    let answer = ctx
        .call_raw(HTTP_OPEN, abi::encode(&(head.clone(), body)))
        .await?;
    read("Opened", &answer)
}

pub(crate) async fn next(ctx: &Ctx, stream: u64) -> Result<Option<Vec<u8>>, Error> {
    let answer = ctx.call_raw(HTTP_NEXT, abi::encode(&stream)).await?;
    read("Option<Vec<u8>>", &answer)
}

pub(crate) async fn blobs(ctx: &Ctx, ids: Vec<BlobId>) -> Result<Vec<Option<Blob>>, Error> {
    let answer = ctx
        .call_raw(BLOBS_READ, abi::encode(&BlobsRead { ids }))
        .await?;
    read("Vec<Option<Blob>>", &answer)
}

pub(crate) async fn whole(ctx: &Ctx, stream: u64) -> Result<Vec<u8>, Error> {
    let mut body = Vec::new();
    while let Some(chunk) = next(ctx, stream).await? {
        body.extend_from_slice(&chunk);
    }
    Ok(body)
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

pub(crate) async fn keep(ctx: &Ctx, name: &str, value: Vec<u8>) -> Result<(), Error> {
    let ask = SecretAsk::Put {
        name: name.to_owned(),
        value,
    };
    ctx.call_raw(SECRETS, abi::encode(&ask)).await.map(drop)
}

pub(crate) async fn placement(ctx: &Ctx) -> Result<Placement, Error> {
    let answer = ctx.call_raw(PLACEMENT, Vec::new()).await?;
    read("Placement", &answer)
}

pub(crate) async fn submit(ctx: &Ctx, op: &Op) -> Result<(), Error> {
    let asked = (contract::PROGRAM.to_owned(), abi::encode(op));
    ctx.call_raw(SUBMIT, abi::encode(&asked)).await.map(drop)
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
