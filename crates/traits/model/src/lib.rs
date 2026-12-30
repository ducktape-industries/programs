//! The `model` trait: what the `harness-provider` trait was called while only AI providers answered it, for
//! the harness of a network that has not taken an update since. It holds what such a harness asks and grows
//! no more. A program that takes the turns of agents answers it by naming this crate beside that one in its
//! `implements!`: each question here goes on to the same work. Nothing in this repository asks by it.
use abi::BlobId;
use abi::role::halo::http::Head;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use harness_provider_trait::{self as provider, HarnessProvider};
pub use harness_provider_trait::{Capability, Feed};
use pending_trait::Delivery;
use program::awaiting::Root;
use program::{Ctx, Error, QueryCtx};

program::within!("model");

/// One question to a provider, by the word for it. Where nobody can take it now but somebody will, it
/// waits, and it is answered with an HTTP response.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Request {
    pub provider: String,
    pub needs: Option<Capability>,
    pub head: Head,
    /// Parts joined in order.
    pub body: Vec<BlobId>,
    pub delivery: Delivery,
}

impl From<Request> for provider::Request {
    fn from(request: Request) -> provider::Request {
        let Request {
            provider,
            needs,
            head,
            body,
            delivery,
        } = request;
        provider::Request {
            provider,
            talk: None,
            needs,
            head,
            body,
            delivery,
        }
    }
}

/// Whether a provider answers now.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Answering {
    /// At once, and by this many: another takes over where one fails.
    Now(u64) = 0,
    /// A request waits until one can take it.
    Later = 1,
    /// A request goes unanswered, and why, in words the asker shows as they are.
    Held(String) = 2,
    /// The network has no such provider.
    Never = 3,
}

impl From<provider::Answering> for Answering {
    fn from(answering: provider::Answering) -> Answering {
        match answering {
            provider::Answering::Now(count) => Answering::Now(count),
            provider::Answering::Later => Answering::Later,
            provider::Answering::Held(why) | provider::Answering::Refused(why) => {
                Answering::Held(why)
            }
            provider::Answering::Never => Answering::Never,
        }
    }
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

pub fn take<T: HarnessProvider>(ctx: &Ctx, op: Op) -> Root {
    let Op::Request(request) = op;
    Box::pin(T::request(ctx, request.into()))
}

pub fn answer<T: HarnessProvider>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {
        Query::Answering { provider, needs } => {
            let answering = T::answering(ctx, provider, needs, None, None)?;
            Ok(Reply::Answering(answering.into()))
        }
        Query::Waits { delivery } => {
            let asker = ctx.env().sending_program()?.clone();
            let waiting = T::waiting(ctx, asker, vec![delivery])?;
            Ok(Reply::Waits(!waiting.is_empty()))
        }
        Query::Feed { delivery } => {
            let asker = ctx.env().sending_program()?;
            T::feed(ctx, asker, delivery).map(Reply::Feed)
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
