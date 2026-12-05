//! The host calls the rank placement makes: a jev ask over http, a ranker's key sealed to this
//! node opened, this placement, a hold on its handed rows, and the node's own ops.
use abi::role::halo::http::{Head, Response};
use abi::role::halo::{HOLD, HTTP, PLACEMENT, Placement, SECRETS, SUBMIT, SecretAsk};
use borsh::BorshDeserialize;
use contract::Op;
use program::{Ctx, Error, decoded};

fn read<T: BorshDeserialize>(shape: &str, bytes: &[u8]) -> Result<T, Error> {
    decoded(contract::PROGRAM, shape, bytes)
}

pub(crate) async fn fetched(ctx: &Ctx, head: Head, body: Vec<u8>) -> Result<Response, Error> {
    let answer = ctx.call_raw(HTTP, abi::encode(&(head, body))).await?;
    read("Response", &answer)
}

pub(crate) async fn opened(ctx: &Ctx, sealed: Vec<u8>) -> Result<Vec<u8>, Error> {
    let answer = ctx
        .call_raw(SECRETS, abi::encode(&SecretAsk::Open { sealed }))
        .await?;
    read("Vec<u8>", &answer)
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
