//! The `deeds` trait: what an op of a program's own does that whoever carries it for someone has to know,
//! such as what it says and where, or whom it asks to sign, and how an op sealed by a trait reads in the
//! program's own words and one of its own by a trait. The program the op goes to is asked, so nobody else
//! reads its ops or writes them. What an op sealed by a trait does that trait says, whoever takes it.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::implements::Called;
use program::within::{Nothing, Sealed, Within, asked_of};
use program::{Error, ExecCtx, ProgramId, QueryCtx, unexpected_reply};
pub use resource_trait::Address;

program::within!("deeds", of_an_address);

/// Nothing is done to a program by this trait: it is only asked.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Op(pub Nothing);

/// One thing an op does. An op may do several.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Deed {
    /// Says something new at a place, whose thread is in the address.
    Says {
        at: Address,
        /// The id the program that fills the role `messaging` answers it by from then on.
        message_id: String,
        /// Each duck:// link in what it says.
        links: Vec<String>,
    } = 0,
    /// Changes or takes back what was said in a thread, or the message the thread is of.
    Rewords { thread: Address } = 1,
    /// Does something at a place without a word there, as a reaction does.
    Touches { at: Address } = 2,
    /// Sets something of whoever sends it and of nobody else, in words like "what an account hears".
    Sets { what: String } = 3,
    /// Has somebody hear all that is said at a place from now on.
    Listens { at: Address } = 4,
    /// Puts ops, each with the program it goes to, before somebody who alone may send them.
    AsksToSign { ops: Vec<(ProgramId, Vec<u8>)> } = 5,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// What an op of the asked program's own would do sent now. Bytes it reads none in do nothing.
    Of { op: Vec<u8> } = 0,
    /// The op of the asked program's own that does what this one, sealed by a trait, does: for whoever
    /// writes it out for somebody else to read or to send. None where it has no such op.
    InItsOwn { op: Vec<u8> } = 1,
    /// The way back: the op sealed by the trait `of` that does what this one of the asked program's own
    /// does, for whoever does it another way than by sending it. None where that trait has no such op.
    ByTrait { of: String, op: Vec<u8> } = 2,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Of(Vec<Deed>) = 0,
    InItsOwn(Option<Vec<u8>>) = 1,
    ByTrait(Option<Vec<u8>>) = 2,
}

pub trait Deeds {
    fn deeds(ctx: &QueryCtx, op: Vec<u8>) -> Result<Vec<Deed>, Error>;

    fn in_its_own(_: &QueryCtx, _: Vec<u8>) -> Result<Option<Vec<u8>>, Error> {
        Ok(None)
    }

    fn by_trait(_: &QueryCtx, _: &str, _: Vec<u8>) -> Result<Option<Vec<u8>>, Error> {
        Ok(None)
    }
}

pub fn take<D: Deeds>(_: &ExecCtx, op: Op) -> Result<(), Error> {
    match op.0 {}
}

pub fn answer<D: Deeds>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {
        Query::Of { op } => D::deeds(ctx, op).map(Reply::Of),
        Query::InItsOwn { op } => D::in_its_own(ctx, op).map(Reply::InItsOwn),
        Query::ByTrait { of, op } => D::by_trait(ctx, &of, op).map(Reply::ByTrait),
    }
}

/// What an op of `program` does. One of a program without the trait does nothing its carrier has to know.
pub fn of(ctx: &QueryCtx, program: &str, op: &[u8]) -> Result<Vec<Deed>, Error> {
    let asked = Query::Of { op: op.to_vec() };
    match asked_of::<Op>(ctx, program.to_owned(), &asked)? {
        None => Ok(Vec::new()),
        Some(Reply::Of(deeds)) => Ok(deeds),
        Some(reply) => Err(unexpected_reply(NAME, "Of", &reply)),
    }
}

/// The bytes that ask `program` for `asked` in its own words, or by the trait where it has none.
pub fn in_its_own<W: Within>(ctx: &QueryCtx, program: &str, asked: &W) -> Result<Vec<u8>, Error> {
    let op = Sealed::of::<W>(asked).bytes();
    let query = Query::InItsOwn { op: op.clone() };
    match asked_of::<Op>(ctx, program.to_owned(), &query)? {
        None => Ok(op),
        Some(Reply::InItsOwn(own)) => Ok(own.unwrap_or(op)),
        Some(reply) => Err(unexpected_reply(NAME, "InItsOwn", &reply)),
    }
}

/// What the trait `W` calls an op of `program`, sealed by it or in the program's own words. None where the
/// trait has no such op, or the program doesn't say.
pub fn by_trait<W: Within>(ctx: &QueryCtx, program: &str, op: &[u8]) -> Result<Option<W>, Error> {
    if let Some(asked) = Called::opened::<W, W>(op) {
        return Ok(Some(asked));
    }
    let query = Query::ByTrait {
        of: W::NAME.to_owned(),
        op: op.to_vec(),
    };
    match asked_of::<Op>(ctx, program.to_owned(), &query)? {
        None | Some(Reply::ByTrait(None)) => Ok(None),
        Some(Reply::ByTrait(Some(sealed))) => Ok(Called::opened::<W, W>(&sealed)),
        Some(reply) => Err(unexpected_reply(NAME, "ByTrait", &reply)),
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
