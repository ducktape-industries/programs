//! The `agents` trait: what whoever runs the network's agents tells a person who watches them:
//! whom of them an account may ask, who works where and on what, what each does and writes now, and
//! what it did. How it runs, prompts and pays for them is its own, and so is what is done to one: that
//! stands on its screen, which `link` opens. An agent works in conversations, each known by its
//! number, and a place is an address with its thread in it.
pub mod link;
mod live_reply;
mod now;
pub mod post_input;
mod sealed_talk;
mod told;
mod work;

pub use abi::AccountNumber;
pub use live_reply::{LiveFeed, LivePost, LiveReply};
pub use now::{ActivityState, Draft, Followed, Now, PostFate, PostHeld, Turn};
pub use resource_trait::{Address, Resource};
pub use sealed_talk::{NotAnswered, SealedTalk};
pub use store::{PageRequest, PageRows};
pub use told::{CallPart, Gist, Since, Stretch, Told, ToolKind};
pub use work::{AskableAgent, AskedIn, Made, Stood, Which, Work, Wrote};

use std::future::Future;

use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::awaiting::Root;
use program::{Ctx, Error, QueryCtx};

program::within!("agents");

/// The trait as a view asks it.
pub type Asked = program::within::ByTrait<Op>;

/// What a person does in their own encrypted direct conversation with an agent, which stands on the screen
/// of the program that keeps it. Anywhere else an agent is only talked to, where it is askable, and what is
/// done to one is done on the screen of the program that runs it.
#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Act,
)]
#[act(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// Has the agent try again to answer the newest message there, after an ask that failed.
    AskAgain { resource: Resource } = 0,
    /// Clears what the agent noted there.
    ClearNotes { resource: Resource } = 1,
}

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
    /// How an agent stands in the encrypted direct conversation of one person and it, before the first word
    /// too. None where it can answer nothing encrypted there, so that nobody encrypts for it, and to whoever
    /// is none of the two.
    #[ask(Reply::SealedTalk(Option<Open<crate::SealedTalk>>))]
    SealedTalk {
        agent: AccountNumber,
        resource: Resource,
    } = 4,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Askable(PageRows<AskableAgent>) = 0,
    At(PageRows<Open<Work>>) = 1,
    Now(Vec<Open<crate::Now>>) = 2,
    Told(PageRows<(u32, Open<Gist>)>) = 3,
    SealedTalk(Option<Open<crate::SealedTalk>>) = 4,
}

pub trait Agents {
    fn ask_again(
        ctx: &Ctx,
        resource: Resource,
    ) -> impl Future<Output = Result<(), Error>> + 'static;

    fn clear_notes(
        ctx: &Ctx,
        resource: Resource,
    ) -> impl Future<Output = Result<(), Error>> + 'static;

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

    fn sealed_talk(
        ctx: &QueryCtx,
        agent: AccountNumber,
        resource: Resource,
    ) -> Result<Option<SealedTalk>, Error>;
}

pub fn take<A: Agents>(ctx: &Ctx, op: Op) -> Root {
    match op {
        Op::AskAgain { resource } => Box::pin(A::ask_again(ctx, resource)),
        Op::ClearNotes { resource } => Box::pin(A::clear_notes(ctx, resource)),
    }
}

pub fn answer<A: Agents>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    Ok(match query {
        Query::Askable { account, of, page } => Reply::Askable(A::askable(ctx, account, of, page)?),
        Query::At { which, page } => Reply::At(A::at(ctx, which, page)?),
        Query::Now { of } => Reply::Now(A::now(ctx, of)?),
        Query::Told { stretches, page } => Reply::Told(A::told(ctx, stretches, page)?),
        Query::SealedTalk { agent, resource } => {
            let talk = A::sealed_talk(ctx, agent, resource)?;
            Reply::SealedTalk(talk.as_ref().map(Open::of))
        }
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub mod mock;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
