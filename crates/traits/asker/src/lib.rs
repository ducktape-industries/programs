//! The `asker` trait: what a program that asked for an answer is asked while the answer is still
//! given. Whoever gives it asks where a whole part of it has landed, or where nothing is left to say
//! before something comes that it waits for (`Enough`), and where it could stop its work without taking
//! back a word anybody read (`Interrupts`). It names the call as the asker did (`Delivery`, of the
//! `pending` trait), finishes what it has begun by then, and ends the answer itself, so that what it
//! came to until then is said as of any other.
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
    /// Whether the work on the answer to the call so delivered is to stop for something its asker heard
    /// that can't wait for its end. It is asked where none of that work is under way and nobody has
    /// read the answer it is about to write. `has_worked`: some of the work is done, so to stop here
    /// loses nothing but what would come next; else all of the answer is to be given anew.
    Interrupts {
        delivery: Delivery,
        has_worked: bool,
    } = 1,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Enough(bool) = 0,
}

pub trait Asker {
    fn enough(ctx: &QueryCtx, delivery: Delivery) -> Result<bool, Error>;
    fn interrupts(ctx: &QueryCtx, delivery: Delivery, has_worked: bool) -> Result<bool, Error>;
}

pub fn take<A: Asker>(_: &ExecCtx, op: Op) -> Result<(), Error> {
    match op.0 {}
}

pub fn answer<A: Asker>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {
        Query::Enough { delivery } => A::enough(ctx, delivery).map(Reply::Enough),
        Query::Interrupts {
            delivery,
            has_worked,
        } => A::interrupts(ctx, delivery, has_worked).map(Reply::Enough),
    }
}

pub fn enough(ctx: &QueryCtx, asker: &ProgramId, delivery: Delivery) -> bool {
    says_yes(ctx, asker, &Query::Enough { delivery })
}

pub fn interrupts(ctx: &QueryCtx, asker: &ProgramId, delivery: Delivery, has_worked: bool) -> bool {
    let asked = Query::Interrupts {
        delivery,
        has_worked,
    };
    says_yes(ctx, asker, &asked)
}

/// An asker that doesn't say, as one without the trait or with an older one, hears its answer to the end.
fn says_yes(ctx: &QueryCtx, asker: &ProgramId, asked: &Query) -> bool {
    let said = ask_of::<Op>(ctx, asker.clone(), asked);
    said.is_ok_and(|Reply::Enough(enough)| enough)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
