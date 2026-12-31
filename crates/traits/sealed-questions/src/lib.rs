//! What the program that takes questions can do without seeing their words: take an encrypted name,
//! and say which titles belong to devices.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{Error, ExecCtx, QueryCtx};
use questions_trait::Resource;
pub use store::{PageRequest, PageRows};

program::within!("sealed-questions", of_an_address);

pub type Asked = program::within::ByTrait<Op>;

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Act,
)]
#[act(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// A name given by either peer, encrypted with the conversation's key.
    Name { at: Resource, words: String } = 0,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Ask,
)]
#[ask(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// True where a public label must not replace a title already known on the reader's devices.
    /// One answer per listed path in order. No name, key or message goes to the caller.
    #[ask(Reply::LocalTitles(PageRows<bool>))]
    LocalTitles {
        paths: Vec<Vec<String>>,
        page: PageRequest,
    } = 0,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    LocalTitles(PageRows<bool>) = 0,
}

pub trait SealedQuestions {
    fn name(ctx: &ExecCtx, at: Resource, words: String) -> Result<(), Error>;
    fn local_title(ctx: &QueryCtx, path: &[String]) -> Result<bool, Error>;
}

pub fn take<Q: SealedQuestions>(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
    match op {
        Op::Name { at, words } => Q::name(ctx, at, words),
    }
}

pub fn answer<Q: SealedQuestions>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    Ok(match query {
        Query::LocalTitles { paths, page } => {
            let scope = PageRequest::scope_of(&(NAME, &paths));
            let part = page.listing(ctx, scope)?.slice(&paths)?;
            Reply::LocalTitles(part.try_map(|path| Q::local_title(ctx, &path))?.into())
        }
    })
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
