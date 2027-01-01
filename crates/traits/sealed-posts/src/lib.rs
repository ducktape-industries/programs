//! What one person and one agent say to each other encrypted at a resource: a post by either, and what was
//! said there. Address it to whoever keeps the conversation (`messaging`); one that keeps none so does not
//! implement it. Its two peers and its key belong to that conversation: the caller chooses neither an author
//! nor a list of readers.
use abi::AccountNumber;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use conversation::PostedFile;
use messaging_trait::Principal;
use program::within::{Sealed, ask_of, filler};
use program::{Error, ExecCtx, QueryCtx};
use resource_trait::Resource;

program::within!("sealed-posts", of_an_address);

pub type Asked = program::within::ByTrait<Op>;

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

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Act,
)]
#[act(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// Post at the root, as the person from a device of theirs, or as the agent, sent by the program that
    /// runs it. `words` are encrypted parts of text and nothing beside them, under the current key. The
    /// person's go by `<person>/<message_id>`, and their file descriptions by the same with `/files` after it;
    /// each of the agent's by a name that begins with its number. Only the encrypted chunks of a file and
    /// the ids under which they were kept are named outside the seal.
    Post {
        at: Resource,
        message_id: String,
        words: String,
        files: Vec<PostedFile>,
    } = 0,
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

pub trait SealedPosts {
    fn post(
        ctx: &ExecCtx,
        at: Resource,
        message_id: String,
        words: String,
        files: Vec<PostedFile>,
    ) -> Result<(), Error>;

    /// `from` is the seq they were said after and how many are asked for.
    fn agent_words(
        ctx: &QueryCtx,
        resource: Resource,
        from: (u64, u32),
        reader: Option<AccountNumber>,
    ) -> Result<Option<AgentWords>, Error>;
}

pub fn take<P: SealedPosts>(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
    let Op::Post {
        at,
        message_id,
        words,
        files,
    } = op;
    P::post(ctx, at, message_id, words, files)
}

pub fn answer<P: SealedPosts>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    let Query::AgentWords {
        resource,
        after,
        limit,
        reader,
    } = query;
    P::agent_words(ctx, resource, (after, limit), reader).map(Reply::AgentWords)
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

/// The bytes that say `words` to that program as the agent's answer.
pub fn answering(at: Resource, message_id: String, words: String) -> Sealed {
    Sealed::of::<Op>(&Op::Post {
        at,
        message_id,
        words,
        files: Vec::new(),
    })
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
