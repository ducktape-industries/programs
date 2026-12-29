//! The `runner` trait: a command that ends, such as a build or a test, run on a computer of the
//! network's, what it says on the way and what became of it.
mod job;
mod told;

use std::future::Future;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use job::{
    Cache, File, Forge, Id, Input, Job, Keep, Outputs, Source, Target, Turn, label_of,
    toolchain_of, turn_of,
};
use program::awaiting::Root;
use program::within::{Nothing, wait};
use program::{Ctx, Error, QueryCtx};
pub use told::{
    Accepted, Alive, Ended, KeptAt, Logged, Note, Outcome, Put, Refused, Requeued, Told,
};

program::within!("runner");

/// One command to run. The call is answered once it is over; each `Told` of the way there comes
/// first, sent as an op of the asker's own whose bytes are `deliver` and a `pending_trait::Event`.
/// The asker stops it with the `pending` trait's `Withdraw`, by `Delivery::Events { deliver }`.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Run {
    /// A [`Job`] as JSON. An asker passes on one a person wrote as it is, and the runner refuses a
    /// field it does not know by its name.
    pub job: Vec<u8>,
    /// The computers it may run on, by the labels their owners gave them; none is any.
    pub labels: Vec<String>,
    /// The folder of files its log and what it leaves are kept under.
    pub keep: String,
    pub deliver: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    Run(Run) = 0,
}

pub type Query = Nothing;
pub type Reply = Nothing;

pub trait Runner {
    fn run(ctx: &Ctx, run: Run) -> impl Future<Output = Result<(), Error>> + 'static;
}

pub fn take<T: Runner>(ctx: &Ctx, op: Op) -> Root {
    match op {
        Op::Run(run) => Box::pin(T::run(ctx, run)),
    }
}

pub fn answer<T: Runner>(_: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {}
}

/// Runs a command and waits until it is over. How it went is in the `Told::Ended` that came first.
pub async fn run(ctx: &Ctx, run: Run) -> Result<(), Error> {
    wait(ctx, &Op::Run(run)).await.map(drop)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
