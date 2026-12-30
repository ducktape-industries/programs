//! The `model` trait: a question to an AI provider, answered by whichever account of the network's
//! can. The words between the asker and the provider are theirs, carried here as an HTTP request.
use std::future::Future;

use abi::BlobId;
use abi::open::Open;
use abi::role::halo::http::Head;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use pending_trait::Delivery;
use program::awaiting::Root;
use program::within::ask;
use program::{AccountNumber, Ctx, Error, ProgramId, QueryCtx, unexpected_reply};

program::within!("model");

/// What a provider does beside answering in words, which not each of its accounts can.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    ::program::Described,
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Capability {
    Image,
}

impl Capability {
    pub const ALL: &[Self] = &[Self::Image];
}

/// One question. Where no account can take it now but one will, it waits, and it is answered with
/// the provider's HTTP response.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Request {
    pub provider: String,
    pub needs: Option<Capability>,
    pub head: Head,
    /// Parts joined in order.
    pub body: Vec<BlobId>,
    pub delivery: Delivery,
}

/// Whether a provider answers now.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Answering {
    /// At once, and by this many accounts: another takes over where one fails.
    Now(u64) = 0,
    /// A request waits until an account can take it.
    Later = 1,
    /// A request goes unanswered, and why.
    Held(String) = 2,
    /// The network has no such provider.
    Never = 3,
}

/// What one request of a provider is.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Turns {
    /// One reply to the whole conversation. Its calls are the asker's to run, and the asker asks again
    /// with their results.
    Replies = 0,
    /// All that is done until the turn is over, by whoever keeps the conversation itself. It is sent
    /// only what is new, and is never sent the same turn twice, since its work may be half done. A
    /// call it makes of the asker's tools stands in the answer while that still forms, and it goes on
    /// once `Op::Returned` brings the result. `knows_the_talk` is whether it still has what was said
    /// before in the talk asked of; where it has not, it is told all of it.
    Whole { knows_the_talk: bool } = 1,
}

/// What came of a call that an answer still forming made of its asker's tools.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Returned {
    /// The request's own.
    pub delivery: Delivery,
    pub call: String,
    /// The result in the words the request's body is written in, in parts joined in order.
    pub result: Vec<BlobId>,
}

/// What whoever asks a provider has to know of it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Provider {
    /// How long, in milliseconds, it holds a conversation it was sent, so that sending it again costs
    /// less. None: as long as nobody knows.
    pub remembers: Option<u64>,
}

/// Where an answer is heard as it forms: a lane, the node that says it there, and what to ask of it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Feed {
    pub lane: String,
    pub node: Vec<u8>,
    pub ask: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    Request(Request) = 0,
    /// Refused where the turn goes on without it: its asker brings it with the next request.
    Returned(Returned) = 1,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// Asked before a request by whoever has more than one provider to choose from.
    Answering {
        provider: String,
        needs: Option<Capability>,
    } = 0,
    Waiting {
        deliveries: Vec<Delivery>,
    } = 4,
    /// Whether the asking program's request, delivered so, is open and no account has it yet.
    Waits {
        delivery: Delivery,
    } = 1,
    /// Where the asking program's request, delivered so, is heard as its answer forms.
    Feed {
        delivery: Delivery,
    } = 2,
    /// `talk` is the asker's own name for the conversation, the one its requests carry. A program
    /// built before this query refuses it, and answers with `Turns::Replies`.
    Turns {
        provider: String,
        agent: AccountNumber,
        talk: String,
    } = 3,
    Provider {
        provider: String,
    } = 5,
    /// The provider to ask for what is needed, where nobody named one. `asker` is the account the
    /// request will be sent as, since an account may lie on a computer that takes only some calls.
    Choice {
        needs: Option<Capability>,
        asker: Option<AccountNumber>,
    } = 6,
    /// The model a turn that draws goes to, of those a provider offers, each as the JSON its list of
    /// models holds.
    Draws {
        provider: String,
        offered: Vec<Vec<u8>>,
        asked: Option<String>,
    } = 7,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Answering(Answering) = 0,
    /// Those of the requests asked about that wait, each named as it was asked.
    Waiting(Vec<Delivery>) = 4,
    Waits(bool) = 1,
    Feed(Option<Feed>) = 2,
    Turns(Turns) = 3,
    /// None: the network has no such provider.
    Provider(Option<Open<Provider>>) = 5,
    Choice(Option<String>) = 6,
    /// The model's name, or why it draws with none.
    Draws(Result<String, String>) = 7,
}

pub trait Model {
    fn request(ctx: &Ctx, request: Request) -> impl Future<Output = Result<(), Error>> + 'static;

    /// What came of a call of the open request `returned.delivery` names, from the program that asked it.
    fn returned(ctx: &Ctx, returned: Returned)
    -> impl Future<Output = Result<(), Error>> + 'static;

    fn answering(
        ctx: &QueryCtx,
        provider: String,
        needs: Option<Capability>,
    ) -> Result<Answering, Error>;

    fn waits(ctx: &QueryCtx, asker: ProgramId, delivery: Delivery) -> Result<bool, Error>;

    fn waiting(
        ctx: &QueryCtx,
        asker: ProgramId,
        deliveries: Vec<Delivery>,
    ) -> Result<Vec<Delivery>, Error> {
        let mut waiting = Vec::new();
        for delivery in deliveries {
            if Self::waits(ctx, asker.clone(), delivery.clone())? {
                waiting.push(delivery);
            }
        }
        Ok(waiting)
    }

    /// None where nobody may hear it, or nothing says it as it forms.
    fn feed(ctx: &QueryCtx, asker: ProgramId, delivery: Delivery) -> Result<Option<Feed>, Error>;

    fn turns(
        ctx: &QueryCtx,
        provider: String,
        agent: AccountNumber,
        talk: String,
    ) -> Result<Turns, Error>;

    fn provider(ctx: &QueryCtx, provider: String) -> Result<Option<Provider>, Error>;

    /// One that answers `asker` now, else one that will, else one that says why it doesn't. None where
    /// no provider the network has an account of does what is needed for them.
    fn choice(
        ctx: &QueryCtx,
        needs: Option<Capability>,
        asker: Option<AccountNumber>,
    ) -> Result<Option<String>, Error>;

    fn draws(
        ctx: &QueryCtx,
        provider: String,
        offered: Vec<Vec<u8>>,
        asked: Option<String>,
    ) -> Result<Result<String, String>, Error>;
}

pub fn take<T: Model>(ctx: &Ctx, op: Op) -> Root {
    match op {
        Op::Request(request) => Box::pin(T::request(ctx, request)),
        Op::Returned(returned) => Box::pin(T::returned(ctx, returned)),
    }
}

pub fn answer<T: Model>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {
        Query::Answering { provider, needs } => {
            T::answering(ctx, provider, needs).map(Reply::Answering)
        }
        Query::Waiting { deliveries } => {
            let asker = ctx.env().sending_program()?.clone();
            T::waiting(ctx, asker, deliveries).map(Reply::Waiting)
        }
        Query::Waits { delivery } => {
            let asker = ctx.env().sending_program()?.clone();
            T::waits(ctx, asker, delivery).map(Reply::Waits)
        }
        Query::Feed { delivery } => {
            let asker = ctx.env().sending_program()?;
            T::feed(ctx, asker, delivery).map(Reply::Feed)
        }
        Query::Turns {
            provider,
            agent,
            talk,
        } => T::turns(ctx, provider, agent, talk).map(Reply::Turns),
        Query::Provider { provider } => {
            let provider = T::provider(ctx, provider)?;
            Ok(Reply::Provider(provider.as_ref().map(Open::of)))
        }
        Query::Choice { needs, asker } => T::choice(ctx, needs, asker).map(Reply::Choice),
        Query::Draws {
            provider,
            offered,
            asked,
        } => T::draws(ctx, provider, offered, asked).map(Reply::Draws),
    }
}

pub fn answering(
    ctx: &QueryCtx,
    provider: &str,
    needs: Option<Capability>,
) -> Result<Answering, Error> {
    let provider = provider.to_owned();
    match ask::<Op>(ctx, &Query::Answering { provider, needs })? {
        Reply::Answering(answering) => Ok(answering),
        other => Err(unexpected_reply(NAME, "Answering", &other)),
    }
}

pub fn waits(ctx: &QueryCtx, delivery: Delivery) -> Result<bool, Error> {
    match ask::<Op>(ctx, &Query::Waits { delivery })? {
        Reply::Waits(waits) => Ok(waits),
        other => Err(unexpected_reply(NAME, "Waits", &other)),
    }
}

pub fn feed(ctx: &QueryCtx, delivery: Delivery) -> Result<Option<Feed>, Error> {
    match ask::<Op>(ctx, &Query::Feed { delivery })? {
        Reply::Feed(feed) => Ok(feed),
        other => Err(unexpected_reply(NAME, "Feed", &other)),
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
