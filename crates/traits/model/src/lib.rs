//! The `model` trait: what the `harness-provider` trait was called while only AI providers answered it, for
//! the harness of a network that has not taken an update since. A program that takes the turns of agents
//! answers it by naming this crate beside that one in its `implements!`: each question here goes on to
//! the same work. Nothing in this repository asks by it.
use abi::BlobId;
use abi::open::Open;
use abi::role::halo::http::Head;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use harness_provider_trait::{self as provider, HarnessProvider};
pub use harness_provider_trait::{Capability, Feed, Returned, Turns};
use pending_trait::Delivery;
use program::awaiting::Root;
use program::{AccountNumber, Ctx, Error, QueryCtx};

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

/// What whoever asks a provider has to know of it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Provider {
    /// How long, in milliseconds, it holds a conversation it was sent, so that sending it again costs
    /// less. None: as long as nobody knows.
    pub remembers: Option<u64>,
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

pub fn take<T: HarnessProvider>(ctx: &Ctx, op: Op) -> Root {
    match op {
        Op::Request(request) => Box::pin(T::request(ctx, request.into())),
        Op::Returned(returned) => Box::pin(T::returned(ctx, returned)),
    }
}

pub fn answer<T: HarnessProvider>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    let waiting = |deliveries| {
        let asker = ctx.env().sending_program()?.clone();
        T::waiting(ctx, asker, deliveries)
    };
    match query {
        Query::Answering { provider, needs } => {
            let answering = T::answering(ctx, provider, needs, None, None)?;
            Ok(Reply::Answering(answering.into()))
        }
        Query::Waiting { deliveries } => waiting(deliveries).map(Reply::Waiting),
        Query::Waits { delivery } => {
            waiting(vec![delivery]).map(|waiting| Reply::Waits(!waiting.is_empty()))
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
            Ok(Reply::Provider(provider.map(|provider| {
                Open::of(&Provider {
                    remembers: provider.remembers,
                })
            })))
        }
        Query::Choice { needs, asker } => T::choice(ctx, needs, asker).map(Reply::Choice),
        Query::Draws {
            provider,
            offered,
            asked,
        } => T::draws(ctx, provider, offered, asked).map(Reply::Draws),
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
