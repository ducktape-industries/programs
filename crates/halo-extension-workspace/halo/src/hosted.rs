//! The host calls the tools make: the computer's commands (`process`) and files (`workdir`), this
//! placement (`placement`) and the node's own ops (`submit`), each tool failure a refusal.
use abi::role::halo::{PLACEMENT, PROCESS, Placement, ProcessAsk, SUBMIT, WORKDIR, WorkdirAsk};
use borsh::BorshDeserialize;
use contract::Op;
use program::{Ctx, Error};

use crate::answer::Refused;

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

pub(crate) async fn placement(ctx: &Ctx) -> Result<Placement, Error> {
    let answer = ctx.call_raw(PLACEMENT, Vec::new()).await?;
    abi::decode(&answer).map_err(program::kernel::error_from)
}

pub(crate) async fn submit(ctx: &Ctx, op: &Op) -> Result<(), Error> {
    let asked = (contract::PROGRAM.to_owned(), abi::encode(op));
    ctx.call_raw(SUBMIT, abi::encode(&asked)).await.map(drop)
}
