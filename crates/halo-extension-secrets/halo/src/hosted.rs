//! The host calls the mover makes: its placement, secrets' queries at its head, the follows it
//! hears, its ops landed as the node, the files in its folder and the host's randomness.
use abi::role::halo::{
    FOLLOW, FollowAsk, LAND, PLACEMENT, Placement, QUERY, QueryAsk, SECRETS, SecretAsk,
};
use borsh::BorshDeserialize;
use program::kernel::error_from;
use program::{Ctx, Error, code, invalid};
use secret_copy::RANDOM;
use secrets::{Op, Query, Reply};

fn decoded<T: BorshDeserialize>(bytes: &[u8]) -> Result<T, Error> {
    abi::decode(bytes).map_err(error_from)
}

pub(crate) async fn placement(ctx: &Ctx) -> Result<Placement, Error> {
    decoded(&ctx.call_raw(PLACEMENT, Vec::new()).await?)
}

fn own(ctx: &Ctx) -> String {
    ctx.env().program.to_string()
}

pub(crate) async fn ours(ctx: &Ctx, asked: &Query) -> Result<Reply, Error> {
    let asked = QueryAsk {
        program: own(ctx),
        query: abi::encode(asked),
    };
    decoded(&ctx.call_raw(QUERY, abi::encode(&asked)).await?)
}

pub(crate) async fn follow(ctx: &Ctx, id: u32, prefix: Vec<u8>) -> Result<(), Error> {
    let asked = FollowAsk {
        id,
        program: own(ctx),
        prefixes: vec![prefix],
    };
    ctx.call_raw(FOLLOW, abi::encode(&asked)).await.map(drop)
}

pub(crate) async fn land(ctx: &Ctx, op: &Op) -> Result<(), Error> {
    let asked = (own(ctx), abi::encode(op));
    ctx.call_raw(LAND, abi::encode(&asked)).await.map(drop)
}

/// Whether it is refused for how things stand now, on the host or the chain, and not for good.
pub(crate) fn passes(error: &Error) -> bool {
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

pub(crate) async fn remove(ctx: &Ctx, file: &str) -> Result<(), Error> {
    let ask = SecretAsk::Remove {
        name: file.to_owned(),
    };
    secret(ctx, &ask).await.map(drop)
}

pub(crate) async fn opened(ctx: &Ctx, sealed: Vec<u8>) -> Result<Vec<u8>, Error> {
    decoded(&secret(ctx, &SecretAsk::Open { sealed }).await?)
}

pub(crate) async fn random(ctx: &Ctx) -> Result<[u8; RANDOM], Error> {
    let ask = SecretAsk::Random { len: RANDOM as u8 };
    let random: Vec<u8> = decoded(&secret(ctx, &ask).await?)?;
    let random = random.try_into();
    random.map_err(|_| invalid("the host answered Random with another length"))
}
