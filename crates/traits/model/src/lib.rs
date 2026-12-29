//! The `model` trait: a question to an AI provider, answered by whichever account of the network's
//! can. The words between the asker and the provider are theirs, carried here as an HTTP request.
use std::future::Future;

use abi::BlobId;
use abi::role::halo::http::Head;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use pending_trait::Delivery;
use program::awaiting::Root;
use program::within::ask;
use program::{Ctx, Error, ProgramId, QueryCtx, unexpected_reply};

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
    /// Whether the asking program's request, delivered so, is open and no account has it yet.
    Waits { delivery: Delivery } = 1,
    /// Where the asking program's request, delivered so, is heard as its answer forms.
    Feed { delivery: Delivery } = 2,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Answering(Answering) = 0,
    Waits(bool) = 1,
    Feed(Option<Feed>) = 2,
}

pub trait Model {
    fn request(ctx: &Ctx, request: Request) -> impl Future<Output = Result<(), Error>> + 'static;

    fn answering(
        ctx: &QueryCtx,
        provider: String,
        needs: Option<Capability>,
    ) -> Result<Answering, Error>;

    fn waits(ctx: &QueryCtx, asker: ProgramId, delivery: Delivery) -> Result<bool, Error>;

    /// None where nobody may hear it, or nothing says it as it forms.
    fn feed(ctx: &QueryCtx, asker: ProgramId, delivery: Delivery) -> Result<Option<Feed>, Error>;
}

pub fn take<T: Model>(ctx: &Ctx, op: Op) -> Root {
    match op {
        Op::Request(request) => Box::pin(T::request(ctx, request)),
    }
}

pub fn answer<T: Model>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {
        Query::Answering { provider, needs } => {
            T::answering(ctx, provider, needs).map(Reply::Answering)
        }
        Query::Waits { delivery } => {
            let asker = ctx.env().sending_program()?.clone();
            T::waits(ctx, asker, delivery).map(Reply::Waits)
        }
        Query::Feed { delivery } => {
            let asker = ctx.env().sending_program()?;
            T::feed(ctx, asker, delivery).map(Reply::Feed)
        }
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
