//! The host calls this placement makes: where it is placed, what the chain holds, an address read
//! over HTTP, and an op of the node's own landed.
use abi::role::halo::http::{Head, Method, Response};
use abi::role::halo::{HTTP, LAND, PLACEMENT, Placement, QUERY, QueryAsk};
use borsh::BorshDeserialize;
use feeds::{FeedId, Got, Op, Query, Reply};
use program::{Ctx, Error, decoded, unexpected_reply};

fn read<T: BorshDeserialize>(shape: &str, bytes: &[u8]) -> Result<T, Error> {
    decoded(feeds::PROGRAM, shape, bytes)
}

pub(crate) async fn placement(ctx: &Ctx) -> Result<Placement, Error> {
    let answer = ctx.call_raw(PLACEMENT, Vec::new()).await?;
    read("Placement", &answer)
}

pub(crate) async fn land(ctx: &Ctx, feed: FeedId, look: u64, got: Got) -> Result<(), Error> {
    let op = Op::Read { feed, look, got };
    let asked = (ctx.env().program.clone(), abi::encode(&op));
    ctx.call_raw(LAND, abi::encode(&asked)).await.map(drop)
}

pub(crate) async fn ask(ctx: &Ctx, query: &Query) -> Result<Reply, Error> {
    let ask = QueryAsk {
        program: ctx.env().program.clone(),
        query: abi::encode(query),
    };
    let answer = ctx.call_raw(QUERY, abi::encode(&ask)).await?;
    read("Reply", &answer)
}

pub(crate) fn unexpected(query: &str, reply: &Reply) -> Error {
    unexpected_reply(feeds::PROGRAM, query, reply)
}

pub(crate) async fn get(
    ctx: &Ctx,
    target: &str,
    headers: Vec<(String, String)>,
) -> Result<Response, Error> {
    let head = Head {
        method: Method::Get,
        target: target.to_owned(),
        headers,
    };
    let answer = ctx
        .call_raw(HTTP, abi::encode(&(head, Vec::<u8>::new())))
        .await?;
    read("Response", &answer)
}
