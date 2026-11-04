//! The host calls the tools make: the computer's commands (`process`) and files (`workdir`), the
//! service's settings (`secrets`) and the chain's answers (`chain`), each failure a refusal.
use abi::role::egress::{PROCESS, ProcessAsk, SECRETS, SecretAsk, WORKDIR, WorkdirAsk};
use borsh::{BorshDeserialize, BorshSerialize};
use program::Ctx;

use crate::answer::Refused;

pub(crate) const SETTINGS: &str = "settings";

fn read<T: BorshDeserialize>(shape: &str, bytes: &[u8]) -> Result<T, Refused> {
    abi::decode(bytes).map_err(|fault| {
        Refused::new(
            500,
            format!("the host's {shape} did not decode: {}", fault.sentence),
        )
    })
}

async fn awaited<T: BorshDeserialize>(
    ctx: &Ctx,
    target: &str,
    ask: Vec<u8>,
    shape: &str,
) -> Result<T, Refused> {
    let answer = ctx.call_raw(target, ask).await.map_err(Refused::of)?;
    read(shape, &answer)
}

pub(crate) async fn process<T: BorshDeserialize>(
    ctx: &Ctx,
    ask: &ProcessAsk,
) -> Result<T, Refused> {
    awaited(ctx, PROCESS, abi::encode(ask), "process answer").await
}

pub(crate) async fn workdir<T: BorshDeserialize>(
    ctx: &Ctx,
    ask: &WorkdirAsk,
) -> Result<T, Refused> {
    awaited(ctx, WORKDIR, abi::encode(ask), "workdir answer").await
}

pub(crate) async fn settings(ctx: &Ctx) -> Result<Option<Vec<u8>>, Refused> {
    let ask = SecretAsk::Get {
        name: SETTINGS.to_owned(),
    };
    awaited(ctx, SECRETS, abi::encode(&ask), "settings").await
}

pub(crate) fn queried<Q: BorshSerialize, R: BorshDeserialize>(
    ctx: &Ctx,
    role: &str,
    query: &Q,
) -> Result<R, Refused> {
    let unread = |error: program::Error| {
        Refused::new(503, format!("{role} could not be read: {}", error.message))
    };
    let program = ctx.env().role(role).map_err(unread)?.clone();
    let answer = ctx.query_raw(program, abi::encode(query)).map_err(unread)?;
    read(role, &answer)
}
