//! The host calls the speech placement makes: the session created over http, a value sealed to
//! this node opened, the answer sealed to the app, this placement, and the node's own ops.
use abi::role::egress::http::{Head, Response};
use abi::role::halo::{HTTP, PLACEMENT, Placement, SECRETS, SUBMIT, SecretAsk};
use borsh::BorshDeserialize;
use program::{Ctx, Error, decoded};
use speech::Op;

fn read<T: BorshDeserialize>(shape: &str, bytes: &[u8]) -> Result<T, Error> {
    decoded(speech::PROGRAM, shape, bytes)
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

pub(crate) async fn sealed(ctx: &Ctx, to: Vec<u8>, plain: Vec<u8>) -> Result<Vec<u8>, Error> {
    let answer = ctx
        .call_raw(SECRETS, abi::encode(&SecretAsk::Seal { to, plain }))
        .await?;
    read("Vec<u8>", &answer)
}

pub(crate) async fn placement(ctx: &Ctx) -> Result<Placement, Error> {
    let answer = ctx.call_raw(PLACEMENT, Vec::new()).await?;
    read("Placement", &answer)
}

pub(crate) async fn submit(ctx: &Ctx, op: &Op) -> Result<(), Error> {
    let asked = (speech::PROGRAM.to_owned(), abi::encode(op));
    ctx.call_raw(SUBMIT, abi::encode(&asked)).await.map(drop)
}
