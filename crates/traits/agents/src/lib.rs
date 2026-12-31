//! The `agents` trait: what whoever runs the network's agents tells a person who watches them:
//! whom of them an account may ask, who works where and on what, what each does and writes now, and
//! what it did. How it runs, prompts and pays for them is its own, and so is what is done to one: that
//! stands on its screen, which `link` opens. An agent works in conversations, each known by its
//! number, and a place is an address with its thread in it.
pub mod link;
mod live_reply;
mod now;
pub mod post_input;
mod told;
mod work;

pub use abi::AccountNumber;
pub use live_reply::{LiveFeed, LivePost, LiveReply};
pub use now::{ActivityState, Draft, Followed, Now, PostFate, PostHeld, Turn};
pub use resource_trait::{Address, Resource};
pub use store::{PageRequest, PageRows};
pub use told::{CallPart, Gist, Since, Stretch, Told, ToolKind};
pub use work::{AskableAgent, AskedIn, Made, Stood, Which, Work, Wrote};

use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::within::Nothing;
use program::{Error, ExecCtx, QueryCtx};

program::within!("agents");

/// The trait as a view asks it.
pub type Asked = program::within::ByTrait<Op>;

/// Nothing is done to an agent by this trait: it is talked to where it is askable, and anything else
/// is done on the screen of the program that runs it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Op(pub Nothing);

/// Which agents a list of those to ask holds.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Whom {
    Anyone = 0,
    /// Those with a word in their name that begins so.
    Named(String) = 1,
    These(Vec<AccountNumber>) = 2,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Ask,
)]
#[ask(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// The agents that hear `account`.
    #[ask(Reply::Askable(PageRows<AskableAgent>))]
    Askable {
        account: AccountNumber,
        of: Whom,
        page: PageRequest,
    } = 0,
    /// Who works where, and on what, and who stopped with what it was asked there unanswered. No step of a
    /// turn moves the answer.
    #[ask(Reply::At(PageRows<Open<Work>>))]
    At { which: Which, page: PageRequest } = 1,
    /// What each of these does now, all told of one block. The words of what its reader may not read
    /// are left out.
    #[ask(Reply::Now(Vec<Open<crate::Now>>))]
    Now { of: Vec<Followed> } = 2,
    /// The frames of each stretch, its place among those asked beside each, newest first.
    #[ask(Reply::Told(PageRows<(u32, Open<Gist>)>))]
    Told {
        stretches: Vec<Stretch>,
        page: PageRequest,
    } = 3,
    /// Calls between the two ends, excluding the posts named, in order; none where not known.
    #[ask(Reply::Steps(Vec<Option<u64>>))]
    Steps { stretches: Vec<Stretch> } = 4,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Askable(PageRows<AskableAgent>) = 0,
    At(PageRows<Open<Work>>) = 1,
    Now(Vec<Open<crate::Now>>) = 2,
    Told(PageRows<(u32, Open<Gist>)>) = 3,
    Steps(Vec<Option<u64>>) = 4,
}

pub trait Agents {
    fn askable(
        ctx: &QueryCtx,
        account: AccountNumber,
        of: Whom,
        page: PageRequest,
    ) -> Result<PageRows<AskableAgent>, Error>;

    fn at(ctx: &QueryCtx, which: Which, page: PageRequest) -> Result<PageRows<Open<Work>>, Error>;

    fn now(ctx: &QueryCtx, of: Vec<Followed>) -> Result<Vec<Open<Now>>, Error>;

    fn told(
        ctx: &QueryCtx,
        stretches: Vec<Stretch>,
        page: PageRequest,
    ) -> Result<PageRows<(u32, Open<Gist>)>, Error>;

    fn steps(ctx: &QueryCtx, stretches: Vec<Stretch>) -> Result<Vec<Option<u64>>, Error>;
}

pub fn take<A: Agents>(_: &ExecCtx, op: Op) -> Result<(), Error> {
    match op.0 {}
}

pub fn answer<A: Agents>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    Ok(match query {
        Query::Askable { account, of, page } => Reply::Askable(A::askable(ctx, account, of, page)?),
        Query::At { which, page } => Reply::At(A::at(ctx, which, page)?),
        Query::Now { of } => Reply::Now(A::now(ctx, of)?),
        Query::Told { stretches, page } => Reply::Told(A::told(ctx, stretches, page)?),
        Query::Steps { stretches } => Reply::Steps(A::steps(ctx, stretches)?),
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub mod mock;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
