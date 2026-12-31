//! The `sealed-talk` trait: an encrypted direct conversation of one person and one agent, as whoever runs the
//! agent tells the person of it: who answers there, where the answer being written is heard, what the agent
//! keeps of it, and why it gave the newest message there no answer. A view asks it of the program in the role
//! `agents`; one that implements none of it answers nothing encrypted, so nobody encrypts for its agents.
use std::future::Future;

use abi::open::Open;
pub use agents_trait::{AccountNumber, LiveFeed, Resource};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::awaiting::Root;
use program::within::Within;
use program::{Ctx, Error, QueryCtx};

program::within!("sealed-talk", of_an_address);

/// The trait as a view asks it, of whichever program runs the agents.
pub struct Asked;

impl program::Interface for Asked {
    const NAME: &'static str = NAME;
    const ROLE: Option<&'static str> = Some(<agents_trait::Op as Within>::NAME);
    const TRAIT: Option<&'static str> = Some(NAME);
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
}

/// Why the newest message there has no answer.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum NotAnswered {
    /// What failed: asked again, the agent answers it.
    Failed(String) = 0,
    /// The model refused it for good: it is asked of it no more, and the next message is answered.
    Refused = 1,
    /// The agent takes no turns now: it is paused, or nobody runs it any more.
    Paused = 2,
    /// Whoever manages the agent has it answer others than this person.
    Unheard = 3,
    /// The agent ended its turn on no words, asked once more too: it hears the next message as ever.
    Silent = 4,
}

/// How an agent stands in one encrypted direct conversation. The words are as they were encrypted.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct SealedTalk {
    pub agent: AccountNumber,
    /// What people call the provider whose model answers.
    pub provider: String,
    /// The computers that may answer, by their keys. Whichever does reads the conversation as it answers,
    /// and keeps none of it.
    pub computers: Vec<Vec<u8>>,
    pub notes: Option<String>,
    pub stopped: Option<NotAnswered>,
    /// Where the answer being written now is heard. It is said encrypted (`sealed_words::feed`), so it is
    /// named here and to nobody who hears replies said in the clear. Its key goes by the agent, the
    /// conversation and the call that posts the text the reply ends on: `21/41/answer-12/heard`.
    pub feed: Option<LiveFeed>,
}

/// What a person does in their own encrypted direct conversation with an agent.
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

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Ask,
)]
#[ask(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// How an agent stands in the encrypted direct conversation of one person and it, before the first word
    /// too. None where it can answer nothing encrypted there, so that nobody encrypts for it, and to whoever
    /// is none of the two. With no `resource`, how it would stand in one the asker has not opened yet.
    #[ask(Reply::SealedTalk(Option<Open<crate::SealedTalk>>))]
    SealedTalk {
        agent: AccountNumber,
        resource: Option<Resource>,
    } = 0,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    SealedTalk(Option<Open<crate::SealedTalk>>) = 0,
}

pub trait SealedTalks {
    fn ask_again(
        ctx: &Ctx,
        resource: Resource,
    ) -> impl Future<Output = Result<(), Error>> + 'static;

    fn clear_notes(
        ctx: &Ctx,
        resource: Resource,
    ) -> impl Future<Output = Result<(), Error>> + 'static;

    fn sealed_talk(
        ctx: &QueryCtx,
        agent: AccountNumber,
        resource: Option<Resource>,
    ) -> Result<Option<SealedTalk>, Error>;
}

pub fn take<T: SealedTalks>(ctx: &Ctx, op: Op) -> Root {
    match op {
        Op::AskAgain { resource } => Box::pin(T::ask_again(ctx, resource)),
        Op::ClearNotes { resource } => Box::pin(T::clear_notes(ctx, resource)),
    }
}

pub fn answer<T: SealedTalks>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {
        Query::SealedTalk { agent, resource } => {
            let talk = T::sealed_talk(ctx, agent, resource)?;
            Ok(Reply::SealedTalk(talk.as_ref().map(Open::of)))
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
