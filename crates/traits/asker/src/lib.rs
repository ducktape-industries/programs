//! The `asker` trait: what a program that asked for an answer is asked while the answer is still
//! given. Whoever gives it asks where a whole part of it has landed, or where nothing is left to say
//! before something comes that it waits for. It names the call as the asker did (`Delivery`, of the
//! `pending` trait), and finishes what it has begun by then.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use pending_trait::Delivery;
use program::within::{Nothing, ask_of};
use program::{Error, ExecCtx, ProgramId, QueryCtx};

program::within!("asker", of_an_address);

/// Nothing is done to a program by this trait: it is only asked.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Op(pub Nothing);

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// Whether the answer to the call so delivered may end here, since its asker would rather ask
    /// again now, as with something it heard meanwhile, than hear the rest.
    Enough { delivery: Delivery } = 0,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Enough(bool) = 0,
}

pub trait Asker {
    fn enough(ctx: &QueryCtx, delivery: Delivery) -> Result<bool, Error>;
}

pub fn take<A: Asker>(_: &ExecCtx, op: Op) -> Result<(), Error> {
    match op.0 {}
}

pub fn answer<A: Asker>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {
        Query::Enough { delivery } => A::enough(ctx, delivery).map(Reply::Enough),
    }
}

/// An asker that doesn't say, as one without the trait, hears its answer to the end.
pub fn enough(ctx: &QueryCtx, asker: &ProgramId, delivery: Delivery) -> bool {
    let said = ask_of::<Op>(ctx, asker.clone(), &Query::Enough { delivery });
    said.is_ok_and(|Reply::Enough(enough)| enough)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
