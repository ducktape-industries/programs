//! What is said in an encrypted conversation of one person and one agent: each message as text whose
//! parts the person's devices encrypted, and what the agent posted there in the clear from elsewhere.
use super::*;

/// What stands of a message.
#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Kept {
    /// Parts of text, each encrypted, which only the person's devices open.
    Sealed(String) = 0,
    /// Words that everybody reads.
    Clear(String) = 1,
    Deleted = 2,
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub struct AgentWord {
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
    pub said: Vec<AgentWord>,
}

/// What an agent answered: `words` are parts of text and nothing beside them, each encrypted by a name
/// that begins with the agent's number.
#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub struct AnswerSealed {
    pub resource: Resource,
    pub message_id: String,
    pub words: String,
}

pub(crate) fn unsealed<T>(ctx: &QueryCtx) -> Result<T, Error> {
    let program = ctx.env().program.clone();
    let sentence = format!("{program} keeps no conversation encrypted for an agent");
    Err(Error::new(code::UNSUPPORTED, sentence))
}

/// What was said after a seq in an encrypted conversation of one person and one agent, which `reader` is
/// one of; none for any other conversation.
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
    match ask::<Op>(ctx, &query)? {
        Reply::AgentWords(said) => Ok(said),
        other => Err(unexpected_reply(NAME, "AgentWords", &other)),
    }
}
