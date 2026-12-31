//! The `sealed-answers` trait: what is said in an encrypted conversation of one person and one agent, each
//! message as text whose parts are encrypted beside what the agent posted there in the clear from
//! elsewhere, and what the agent answers there. It is asked of the program that keeps the network's
//! conversations, whichever it is, by whichever runs the agent; one that keeps none so does not implement it.
use abi::AccountNumber;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use messaging_trait::Principal;
use program::within::{Sealed, ask_of, filler};
use program::{Error, ExecCtx, QueryCtx};
use resource_trait::Resource;

program::within!("sealed-answers", of_an_address);

/// What stands of a message.
#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Kept {
    /// Parts of text, each encrypted, which only the devices open that have the conversation's key.
    Sealed(String) = 0,
    /// Words that everybody reads.
    Clear(String) = 1,
    Deleted = 2,
}

/// One message of an encrypted conversation.
#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub struct EncryptedWord {
    pub seq: u64,
    pub message_id: String,
    pub author: Principal,
    pub words: Kept,
}

/// A page of what was said, oldest first, beside whom it is said between and `since` which message it is
/// encrypted: the newest from before, or 0.
#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub struct AgentWords {
    pub person: AccountNumber,
    pub agent: AccountNumber,
    pub since: u64,
    pub said: Vec<EncryptedWord>,
}

/// What an agent answered: `words` are parts of text and nothing beside them, each encrypted by a name
/// that begins with the agent's number.
#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub struct AnswerSealed {
    pub resource: Resource,
    pub message_id: String,
    pub words: String,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// As the agent of an encrypted conversation with one person, whom the calling program runs.
    AnswerSealed(crate::AnswerSealed) = 0,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// What was said after a seq in the encrypted conversation of one person and one agent, to those two;
    /// none for any other conversation.
    AgentWords {
        resource: Resource,
        after: u64,
        limit: u32,
        reader: Option<AccountNumber>,
    } = 0,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    AgentWords(Option<crate::AgentWords>) = 0,
}

pub trait SealedAnswers {
    fn answer_sealed(ctx: &ExecCtx, said: AnswerSealed) -> Result<(), Error>;

    /// `from` is the seq they were said after and how many are asked for.
    fn agent_words(
        ctx: &QueryCtx,
        resource: Resource,
        from: (u64, u32),
        reader: Option<AccountNumber>,
    ) -> Result<Option<AgentWords>, Error>;
}

pub fn take<A: SealedAnswers>(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
    match op {
        Op::AnswerSealed(said) => A::answer_sealed(ctx, said),
    }
}

pub fn answer<A: SealedAnswers>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {
        Query::AgentWords {
            resource,
            after,
            limit,
            reader,
        } => A::agent_words(ctx, resource, (after, limit), reader).map(Reply::AgentWords),
    }
}

/// What was said after a seq in an encrypted conversation of one person and one agent, which `reader` is
/// one of; none for any other conversation. Asked of the program that keeps the conversations.
pub fn agent_words(
    ctx: &QueryCtx,
    resource: Resource,
    (after, limit): (u64, u32),
    reader: Option<AccountNumber>,
) -> Result<Option<AgentWords>, Error> {
    let query = Query::AgentWords {
        resource,
        after,
        limit,
        reader,
    };
    let keeps_them = filler::<messaging_trait::Op>(ctx)?;
    let Reply::AgentWords(said) = ask_of::<Op>(ctx, keeps_them, &query)?;
    Ok(said)
}

/// The bytes that say `said` to that program.
pub fn answering(said: AnswerSealed) -> Sealed {
    Sealed::of::<Op>(&Op::AnswerSealed(said))
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
