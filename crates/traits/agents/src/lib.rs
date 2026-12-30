//! The `agents` trait: what whoever runs the network's agents tells a person who watches them:
//! whom of them an account may ask, who is at work where and on what, what each is doing and
//! writing, and what led to a post. How it runs, prompts and pays for them is its own. An agent works
//! in conversations, each known by its number, and a place is an address with its thread in it.
mod at_work;
mod fate;
pub mod link;
mod live_reply;
pub mod post_input;
mod told;

pub use abi::AccountNumber;
pub use at_work::{
    ActivityState, AskableAgent, AskedIn, Draft, DraftHeld, Made, Mark, Origin, ProviderWait,
    Standing, Stood, TurnNow, Work,
};
pub use fate::{PostFate, PostHeard};
pub use live_reply::{LiveFeed, LivePost, LiveReply};
pub use resource_trait::{Address, Resource};
pub use store::{PageRequest, PageRows};
pub use told::{CallPart, Gist, Since, Stretch, Told, ToolKind};

use std::future::Future;

use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::awaiting::Root;
use program::{Ctx, Error, QueryCtx};

program::within!("agents");

/// The trait as a view asks it.
pub type Asked = program::within::ByTrait<Op>;

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Act,
)]
#[act(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// Asks the model again in a conversation that stopped on an ask that failed.
    Retry { conversation: u64 } = 0,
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

/// Where the work a mark says goes on.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Where {
    /// At this place, its threads counted.
    At(Address) = 0,
    /// At any part of this resource, and not at the whole of it.
    PartsOf(Resource) = 1,
}

/// Whose work is asked for.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Whose {
    /// That of every conversation at work.
    AtWork = 0,
    /// That of these, whether at work or not.
    These(Vec<u64>) = 1,
    /// That of every open conversation of an agent, newest first.
    Agents(AccountNumber) = 2,
}

/// Which open conversations are asked about.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Which {
    /// Those held for this place, its threads counted.
    At(Address) = 0,
    /// Those at what a duck:// link names: the resource's own, or the one conversation it links.
    Link(String) = 1,
    These(Vec<u64>) = 2,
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
    /// Who is at work there, who stopped there with what it was asked unanswered, and who holds what
    /// was said there.
    #[ask(Reply::Marks(PageRows<Open<Mark>>))]
    Marks { of: Where, page: PageRequest } = 1,
    /// What open conversations are on.
    #[ask(Reply::Works(PageRows<Open<Work>>))]
    Works { of: Whose, page: PageRequest } = 2,
    #[ask(Reply::Standing(PageRows<Open<crate::Standing>>))]
    Standing { of: Which, page: PageRequest } = 3,
    /// The turn of each of these that has called a tool in it.
    #[ask(Reply::Turns(Vec<Open<TurnNow>>))]
    Turns { conversations: Vec<u64> } = 4,
    /// Those of these whose ask of their model no account answers.
    #[ask(Reply::Unanswered(Vec<Open<ProviderWait>>))]
    Unanswered { conversations: Vec<u64> } = 5,
    /// The posts these are writing, each without what the reader holds of it. One it may not read is
    /// left out.
    #[ask(Reply::Drafts(Vec<Open<Draft>>))]
    Drafts { held: Vec<DraftHeld> } = 6,
    /// Where the replies these are writing are heard as they form. What is heard is only for eyes.
    #[ask(Reply::Feeds(Vec<Open<LiveFeed>>))]
    Feeds { conversations: Vec<u64> } = 7,
    /// The number of the reply a conversation is writing; every one before it is over.
    #[ask(Reply::Forming(Option<u64>))]
    Forming { conversation: u64 } = 8,
    /// A conversation's frames from one on, oldest first.
    #[ask(Reply::Told(PageRows<Open<Gist>>))]
    Told {
        conversation: u64,
        from: u64,
        page: PageRequest,
    } = 9,
    /// The frames of each stretch, its place among those asked beside each, newest first.
    #[ask(Reply::ToldBetween(PageRows<(u32, Open<Gist>)>))]
    ToldBetween {
        stretches: Vec<Stretch>,
        page: PageRequest,
    } = 10,
    /// What the posts of these message ids came from; one no agent wrote is left out.
    #[ask(Reply::Origins(PageRows<Open<Origin>>))]
    Origins {
        messages: Vec<String>,
        page: PageRequest,
    } = 11,
    /// What became of posts heard as they were written, in the order asked, all told of one block.
    #[ask(Reply::Fates(Vec<PostFate>))]
    Fates { posts: Vec<PostHeard> } = 12,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Askable(PageRows<AskableAgent>) = 0,
    Marks(PageRows<Open<Mark>>) = 1,
    Works(PageRows<Open<Work>>) = 2,
    Standing(PageRows<Open<crate::Standing>>) = 3,
    Turns(Vec<Open<TurnNow>>) = 4,
    Unanswered(Vec<Open<ProviderWait>>) = 5,
    Drafts(Vec<Open<Draft>>) = 6,
    Feeds(Vec<Open<LiveFeed>>) = 7,
    Forming(Option<u64>) = 8,
    Told(PageRows<Open<Gist>>) = 9,
    ToldBetween(PageRows<(u32, Open<Gist>)>) = 10,
    Origins(PageRows<Open<Origin>>) = 11,
    Fates(Vec<PostFate>) = 12,
}

pub trait Agents {
    fn retry(ctx: &Ctx, conversation: u64) -> impl Future<Output = Result<(), Error>> + 'static;

    fn askable(
        ctx: &QueryCtx,
        account: AccountNumber,
        of: Whom,
        page: PageRequest,
    ) -> Result<PageRows<AskableAgent>, Error>;

    fn marks(ctx: &QueryCtx, of: Where, page: PageRequest) -> Result<PageRows<Open<Mark>>, Error>;

    fn works(ctx: &QueryCtx, of: Whose, page: PageRequest) -> Result<PageRows<Open<Work>>, Error>;

    fn standing(
        ctx: &QueryCtx,
        of: Which,
        page: PageRequest,
    ) -> Result<PageRows<Open<Standing>>, Error>;

    fn turns(ctx: &QueryCtx, conversations: Vec<u64>) -> Result<Vec<Open<TurnNow>>, Error>;

    fn unanswered(
        ctx: &QueryCtx,
        conversations: Vec<u64>,
    ) -> Result<Vec<Open<ProviderWait>>, Error>;

    fn drafts(ctx: &QueryCtx, held: Vec<DraftHeld>) -> Result<Vec<Open<Draft>>, Error>;

    fn feeds(ctx: &QueryCtx, conversations: Vec<u64>) -> Result<Vec<Open<LiveFeed>>, Error>;

    fn forming(ctx: &QueryCtx, conversation: u64) -> Result<Option<u64>, Error>;

    fn told(
        ctx: &QueryCtx,
        conversation: u64,
        from: u64,
        page: PageRequest,
    ) -> Result<PageRows<Open<Gist>>, Error>;

    fn told_between(
        ctx: &QueryCtx,
        stretches: Vec<Stretch>,
        page: PageRequest,
    ) -> Result<PageRows<(u32, Open<Gist>)>, Error>;

    fn origins(
        ctx: &QueryCtx,
        messages: Vec<String>,
        page: PageRequest,
    ) -> Result<PageRows<Open<Origin>>, Error>;

    fn fates(ctx: &QueryCtx, posts: Vec<PostHeard>) -> Result<Vec<PostFate>, Error>;
}

pub fn take<A: Agents>(ctx: &Ctx, op: Op) -> Root {
    let Op::Retry { conversation } = op;
    Box::pin(A::retry(ctx, conversation))
}

pub fn answer<A: Agents>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    Ok(match query {
        Query::Askable { account, of, page } => Reply::Askable(A::askable(ctx, account, of, page)?),
        Query::Marks { of, page } => Reply::Marks(A::marks(ctx, of, page)?),
        Query::Works { of, page } => Reply::Works(A::works(ctx, of, page)?),
        Query::Standing { of, page } => Reply::Standing(A::standing(ctx, of, page)?),
        Query::Turns { conversations } => Reply::Turns(A::turns(ctx, conversations)?),
        Query::Unanswered { conversations } => {
            Reply::Unanswered(A::unanswered(ctx, conversations)?)
        }
        Query::Drafts { held } => Reply::Drafts(A::drafts(ctx, held)?),
        Query::Feeds { conversations } => Reply::Feeds(A::feeds(ctx, conversations)?),
        Query::Forming { conversation } => Reply::Forming(A::forming(ctx, conversation)?),
        Query::Told {
            conversation,
            from,
            page,
        } => Reply::Told(A::told(ctx, conversation, from, page)?),
        Query::ToldBetween { stretches, page } => {
            Reply::ToldBetween(A::told_between(ctx, stretches, page)?)
        }
        Query::Origins { messages, page } => Reply::Origins(A::origins(ctx, messages, page)?),
        Query::Fates { posts } => Reply::Fates(A::fates(ctx, posts)?),
    })
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
