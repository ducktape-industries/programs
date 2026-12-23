//! The host calls the vault makes: its placement, secrets' queries at its head, the follows it
//! hears, its ops landed as the node, the values in its folder, and the seals it makes.
use abi::role::halo::{
    FOLLOW, FollowAsk, LAND, PLACEMENT, Placement, QUERY, QueryAsk, SECRETS, SecretAsk,
};
use borsh::BorshDeserialize;
use program::kernel::error_from;
use program::{Ctx, Error, code, invalid, wrong_state};
use secrets::{AccountNumber, NodeValue, Op, Query, Reply};

fn decoded<T: BorshDeserialize>(bytes: &[u8]) -> Result<T, Error> {
    abi::decode(bytes).map_err(error_from)
}

pub(crate) async fn placement(ctx: &Ctx) -> Result<Placement, Error> {
    decoded(&ctx.call_raw(PLACEMENT, Vec::new()).await?)
}

pub(crate) fn own(ctx: &Ctx) -> String {
    ctx.env().program.to_string()
}

pub(crate) async fn ours(ctx: &Ctx, asked: &Query) -> Result<Reply, Error> {
    let asked = QueryAsk {
        program: own(ctx),
        query: abi::encode(asked),
    };
    decoded(&ctx.call_raw(QUERY, abi::encode(&asked)).await?)
}

pub(crate) async fn held_at(
    ctx: &Ctx,
    owner: AccountNumber,
    name: &str,
) -> Result<Option<NodeValue>, Error> {
    let asked = Query::Value {
        owner,
        name: name.to_owned(),
    };
    match ours(ctx, &asked).await? {
        Reply::Value(standing) => Ok(standing.held),
        _ => Err(invalid("secrets answered Value with another reply")),
    }
}

pub(crate) async fn follow(
    ctx: &Ctx,
    id: u32,
    program: &str,
    prefix: Vec<u8>,
) -> Result<(), Error> {
    let asked = FollowAsk {
        id,
        program: program.to_owned(),
        prefixes: vec![prefix],
    };
    ctx.call_raw(FOLLOW, abi::encode(&asked)).await.map(drop)
}

pub(crate) async fn land(ctx: &Ctx, op: &Op) -> Result<(), Error> {
    let asked = (own(ctx), abi::encode(op));
    ctx.call_raw(LAND, abi::encode(&asked)).await.map(drop)
}

pub(crate) fn trouble(error: &Error) -> bool {
    error.code == code::WRONG_STATE
}

async fn secret(ctx: &Ctx, ask: &SecretAsk) -> Result<Vec<u8>, Error> {
    ctx.call_raw(SECRETS, abi::encode(ask)).await
}

pub(crate) async fn value(ctx: &Ctx, file: &str) -> Result<Option<Vec<u8>>, Error> {
    let ask = SecretAsk::Get {
        name: file.to_owned(),
    };
    decoded(&secret(ctx, &ask).await?)
}

pub(crate) async fn put(ctx: &Ctx, file: &str, value: Vec<u8>) -> Result<(), Error> {
    let ask = SecretAsk::Put {
        name: file.to_owned(),
        value,
    };
    secret(ctx, &ask).await.map(drop)
}

pub(crate) async fn remove(ctx: &Ctx, file: &str) -> Result<(), Error> {
    let ask = SecretAsk::Remove {
        name: file.to_owned(),
    };
    secret(ctx, &ask).await.map(drop)
}

pub(crate) async fn opened(ctx: &Ctx, sealed: Vec<u8>) -> Result<Vec<u8>, Error> {
    decoded(&secret(ctx, &SecretAsk::Open { sealed }).await?)
}

pub(crate) async fn seal(ctx: &Ctx, to: [u8; 32], plain: Vec<u8>) -> Result<Vec<u8>, Error> {
    let ask = SecretAsk::Seal {
        to: to.to_vec(),
        plain,
    };
    decoded(&secret(ctx, &ask).await?)
}

pub(crate) fn recipient(node: &[u8]) -> Result<[u8; 32], Error> {
    let ed25519: [u8; 32] = node
        .try_into()
        .map_err(|_| wrong_state(format!("node {} is no ed25519 key", abi::hex(node))))?;
    delivery::node_recipient(&ed25519)
        .map_err(|refused| wrong_state(format!("node {}: {refused}", abi::hex(node))))
}
