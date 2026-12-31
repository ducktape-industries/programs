//! The `sealed-asks` trait: a request whose words nobody on the network reads. They stand in its body
//! encrypted, each a part by the name of the thing whose key it is under (`sealed-words`), and an app of the
//! person whose words they are tells them to the computer that answers, past the chain. That computer has them
//! for as long as the talk goes on (`Op::OwnRests`), so no app has to stay for its later requests, and it
//! encrypts each answer with the public half of the thing's key, which opens nothing. It is asked of the
//! program that a request in the clear is (`harness-provider`); one that does not implement it answers no
//! such request.
use std::future::Future;

use abi::AccountNumber;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use harness_provider_trait::Request;
use pending_trait::Delivery;
use program::awaiting::Root;
use program::implements::Taken as _;
use program::within::{ask_of, asked_of};
use program::{Ctx, Error, ExecCtx, ProgramId, QueryCtx, unexpected_reply};
use resource_trait::Resource;

program::within!("sealed-asks", of_an_address);

/// Whose words those are, and what the answer to them goes under.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Own {
    /// The one whose app tells the words.
    pub person: AccountNumber,
    /// The agent they were said to. Refused unless whoever asks runs it.
    pub agent: AccountNumber,
    /// What they were said in, whose key they are encrypted under and the answer will be.
    pub of: Resource,
    /// The asker's own name for the talk, one of this agent's: a computer that was told the words of one
    /// request of a talk answers the next ones by them.
    pub talk: String,
    /// What the names of the answer's parts begin with, itself beginning with the agent's number: `21/12`.
    pub item: String,
    /// The tools whose calls the answer leaves readable, since whoever asked has to read what they are
    /// called with.
    pub readable: Vec<String>,
}

impl Own {
    /// Whether the part by the name `item` may be one of this talk's: a name begins with the number of
    /// whoever said it. One copied from what either said elsewhere passes here too and opens for nobody,
    /// since it is under the key of that place.
    pub fn is_told(&self, item: &str) -> bool {
        is_of(self.person, item) | is_of(self.agent, item)
    }
}

/// Whether the part by the name `item` was said by `account`.
pub fn is_of(account: AccountNumber, item: &str) -> bool {
    let named = item.split_once('/');
    named.is_some_and(|(named, rest)| (named == account.to_string()) & !rest.is_empty())
}

/// What an agent looks up, for the computer that answers: `input` as the words of a request stand, and
/// `asks`, the start of a query of the asking program that `input`, opened, and a [`LookupStep`] end. That
/// program answers it with the bytes of a [`LookupSaid`].
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Lookup {
    pub asks: Vec<u8>,
    pub input: String,
}

/// How far a look-up has come as that computer asks.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum LookupStep {
    Begins = 0,
    /// One of the reads it was given, as it was given it.
    Reads(Vec<u8>) = 1,
    /// What each of them answered, in the order they were given, and what was given beside them.
    GoesOn {
        so_far: Vec<u8>,
        read: Vec<Result<Vec<u8>, Error>>,
    } = 2,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum LookupSaid {
    /// What was found, or why nothing was.
    Found { text: String, failed: bool } = 0,
    /// More than one query has the fuel for: that computer asks each of `reads` by itself, and with
    /// what they answered goes on.
    Reads {
        reads: Vec<Vec<u8>>,
        so_far: Vec<u8>,
    } = 1,
    /// What one of them answered.
    Read(Vec<u8>) = 2,
}

/// What was found, a part as the answer to a request is, as of block `at` or a later one. That it failed
/// stands in the clear, and why does not, since a refusal repeats what was asked.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct LookedUp {
    pub found: String,
    pub failed: bool,
    pub at: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// `request` for one whose words are encrypted ([`Own`]). It waits until an app of the person's tells
    /// them to the computer that answers, unless that one has them since an earlier request of the talk.
    /// The answer lands encrypted, in parts named `<own.item>/<n>`. Refused unless the asking program runs
    /// the agent.
    RequestOwn { request: Request, own: Own } = 0,
    /// Has a computer that answers `provider`'s requests ask the asking program what an agent looks up
    /// ([`Lookup`]), whose words are told and answered as `RequestOwn`'s. Answered with a [`LookedUp`].
    LookUpOwn {
        provider: String,
        lookup: Lookup,
        own: Own,
        delivery: Delivery,
    } = 1,
    /// Nothing of the talk goes on any more, neither a request nor anything the agent started that it hears
    /// the end of: a computer that has its words lets go of them. The next request is told anew. Refused
    /// unless the asking program runs the agent.
    OwnRests { agent: AccountNumber, talk: String } = 2,
    /// The person said more in a talk whose request is open, and the next one holds it: `words` as they stand
    /// there. A computer that has the talk's words is told them at once, so no app has to stay until then.
    /// Refused unless the asking program runs the agent, and nothing where no request of the talk is open.
    OwnSaid {
        agent: AccountNumber,
        talk: String,
        words: String,
    } = 3,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// Whether it answers such requests of `provider`.
    AnswersOwn { provider: String } = 0,
    /// The computers that may answer what `person` said to `agent`: each that does reads it.
    OwnAnsweredOn {
        provider: String,
        person: AccountNumber,
        agent: AccountNumber,
    } = 1,
    /// The computer that answers the asking program's request, delivered so. A look-up is answered to that
    /// one alone.
    AnsweredAt { delivery: Delivery } = 2,
    /// Whether a computer has the words of an agent's talk ([`Own`]), so that its next request waits for no
    /// app of the person's.
    OwnHeld { agent: AccountNumber, talk: String } = 3,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    AnswersOwn(bool) = 0,
    OwnAnsweredOn(Vec<Vec<u8>>) = 1,
    /// None while nobody has it, or where no such request is open.
    AnsweredAt(Option<Vec<u8>>) = 2,
    OwnHeld(bool) = 3,
}

pub trait SealedAsks {
    /// From `own.agent`'s runner alone.
    fn request_own(
        ctx: &Ctx,
        request: Request,
        own: Own,
    ) -> impl Future<Output = Result<(), Error>> + 'static;

    fn look_up_own(
        ctx: &Ctx,
        provider: String,
        lookup: Lookup,
        own: Own,
        delivery: Delivery,
    ) -> impl Future<Output = Result<(), Error>> + 'static;

    fn own_rests(ctx: &ExecCtx, agent: AccountNumber, talk: String) -> Result<(), Error>;

    fn own_said(
        ctx: &ExecCtx,
        agent: AccountNumber,
        talk: String,
        words: String,
    ) -> Result<(), Error>;

    fn answers_own(ctx: &QueryCtx, provider: String) -> Result<bool, Error>;

    fn own_answered_on(
        ctx: &QueryCtx,
        provider: String,
        person: AccountNumber,
        agent: AccountNumber,
    ) -> Result<Vec<Vec<u8>>, Error>;

    fn answered_at(
        ctx: &QueryCtx,
        asker: ProgramId,
        delivery: Delivery,
    ) -> Result<Option<Vec<u8>>, Error>;

    fn own_held(ctx: &QueryCtx, agent: AccountNumber, talk: String) -> Result<bool, Error>;
}

pub fn take<T: SealedAsks>(ctx: &Ctx, op: Op) -> Root {
    match op {
        Op::RequestOwn { request, own } => Box::pin(T::request_own(ctx, request, own)),
        Op::LookUpOwn {
            provider,
            lookup,
            own,
            delivery,
        } => Box::pin(T::look_up_own(ctx, provider, lookup, own, delivery)),
        Op::OwnRests { agent, talk } => T::own_rests(ctx, agent, talk).root(),
        Op::OwnSaid { agent, talk, words } => T::own_said(ctx, agent, talk, words).root(),
    }
}

pub fn answer<T: SealedAsks>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {
        Query::AnswersOwn { provider } => T::answers_own(ctx, provider).map(Reply::AnswersOwn),
        Query::OwnAnsweredOn {
            provider,
            person,
            agent,
        } => T::own_answered_on(ctx, provider, person, agent).map(Reply::OwnAnsweredOn),
        Query::AnsweredAt { delivery } => {
            let asker = ctx.env().sending_program()?.clone();
            T::answered_at(ctx, asker, delivery).map(Reply::AnsweredAt)
        }
        Query::OwnHeld { agent, talk } => T::own_held(ctx, agent, talk).map(Reply::OwnHeld),
    }
}

/// Whether `program` answers a request of `provider` whose words are encrypted. No for one that knows nothing
/// of this trait.
pub fn answers_own(ctx: &QueryCtx, program: ProgramId, provider: String) -> Result<bool, Error> {
    match asked_of::<Op>(ctx, program.clone(), &Query::AnswersOwn { provider })? {
        None => Ok(false),
        Some(Reply::AnswersOwn(answers)) => Ok(answers),
        Some(other) => Err(unexpected_reply(&program, "AnswersOwn", &other)),
    }
}

/// The computer that answers the request of the asking program that `provider` was asked, delivered so.
pub fn answered_at(
    ctx: &QueryCtx,
    provider: ProgramId,
    delivery: Delivery,
) -> Result<Option<Vec<u8>>, Error> {
    match ask_of::<Op>(ctx, provider.clone(), &Query::AnsweredAt { delivery })? {
        Reply::AnsweredAt(node) => Ok(node),
        other => Err(unexpected_reply(&provider, "AnsweredAt", &other)),
    }
}

/// Whether a computer has the words of `agent`'s `talk`, so that the next request of it waits for no app. No
/// where the program does not say.
pub fn own_is_held(
    ctx: &QueryCtx,
    provider: ProgramId,
    (agent, talk): (AccountNumber, String),
) -> bool {
    let said = ask_of::<Op>(ctx, provider, &Query::OwnHeld { agent, talk });
    matches!(said, Ok(Reply::OwnHeld(true)))
}

/// The computers that may answer what `person` said to `agent`, by the program that knows `provider`.
pub fn own_answered_on(
    ctx: &QueryCtx,
    program: ProgramId,
    provider: String,
    (person, agent): (AccountNumber, AccountNumber),
) -> Result<Vec<Vec<u8>>, Error> {
    let asked = Query::OwnAnsweredOn {
        provider,
        person,
        agent,
    };
    match ask_of::<Op>(ctx, program.clone(), &asked)? {
        Reply::OwnAnsweredOn(nodes) => Ok(nodes),
        other => Err(unexpected_reply(&program, "OwnAnsweredOn", &other)),
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
