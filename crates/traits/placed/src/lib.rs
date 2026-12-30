//! The `placed` trait: a program with code on computers is told when one of them takes less of its work,
//! so that it gives out again what it had given that computer, and clears what it kept of one that is
//! gone. Whichever program fills the role `halo` tells it. A program that implements no such trait has
//! nothing to clear, and its refusal stops nothing.
use std::future::Future;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::awaiting::Root;
use program::implements::Called;
use program::implements::Taken as _;
use program::within::Nothing;
use program::{Ctx, Error, QueryCtx, unauthorized};

program::within!("placed", of_an_address);

/// The role whose program alone tells a program this.
pub const TOLD_BY: &str = abi::role::HALO;

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// The computer whose key this is stopped running the program, runs it with less, takes other calls
    /// than before, or left the network. Which of them it is, halo answers: it may be another by the time
    /// this is heard.
    TakesLess { node: Vec<u8> } = 0,
}

pub type Query = Nothing;
pub type Reply = Nothing;

pub trait Placed {
    /// Says ok where there is nothing to do, since it may hear the same again.
    fn takes_less(ctx: &Ctx, node: Vec<u8>) -> impl Future<Output = Result<(), Error>> + 'static;
}

pub fn take<P: Placed>(ctx: &Ctx, op: Op) -> Root {
    match told(ctx) {
        Ok(()) => {
            let Op::TakesLess { node } = op;
            Box::pin(P::takes_less(ctx, node))
        }
        refused => refused.root(),
    }
}

pub fn answer<P: Placed>(_: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {}
}

fn told(ctx: &Ctx) -> Result<(), Error> {
    let halo = ctx.env().role(TOLD_BY)?.clone();
    match ctx.sent_by_program(&halo)? {
        true => Ok(()),
        false => Err(unauthorized(format!(
            "only {halo} tells {} that a computer takes less of its work",
            ctx.env().program
        ))),
    }
}

/// What a program is sent as `node` takes less of its work.
pub fn takes_less(node: Vec<u8>) -> Vec<u8> {
    Called::sealed(NAME, &Op::TakesLess { node })
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
