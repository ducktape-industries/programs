//! The `activity` trait: what an account signed and sent to the network, as whoever keeps it lists it.
use abi::open::Open;
use abi::{AccountNumber, ProgramId};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::within::Nothing;
use program::{Error, ExecCtx, QueryCtx};
use store::{PageRequest, PageRows};

program::within!("activity");

/// The trait as a view asks it.
pub type Asked = program::within::ByTrait<Op>;

/// An op an account sent: its block and its place there, when, the program it went to, and whether
/// it applied.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Sent {
    pub height: u64,
    pub position: u32,
    pub time: u64,
    pub program: ProgramId,
    pub applied: bool,
}

/// Nothing is done here: an op is listed as it runs.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Op(pub Nothing);

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Ask,
)]
#[ask(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// What an account sent, newest first. An account that signs nothing, as an agent's, has none.
    #[ask(Reply::Sent(PageRows<Open<crate::Sent>>))]
    Sent {
        account: AccountNumber,
        page: PageRequest,
    } = 0,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Sent(PageRows<Open<crate::Sent>>) = 0,
}

pub trait Activity {
    fn sent(
        ctx: &QueryCtx,
        account: AccountNumber,
        page: PageRequest,
    ) -> Result<PageRows<Open<Sent>>, Error>;
}

pub fn take<P: Activity>(_: &ExecCtx, op: Op) -> Result<(), Error> {
    match op.0 {}
}

pub fn answer<P: Activity>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {
        Query::Sent { account, page } => P::sent(ctx, account, page).map(Reply::Sent),
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
