//! A person's encrypted message to an agent at a resource. Address it to whoever keeps the
//! conversation (`messaging`). Its two peers and the key belong to that conversation: the caller
//! chooses neither an author nor a list of readers.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use conversation::PostedFile;
use program::within::Nothing;
use program::{Error, ExecCtx, QueryCtx};
use resource_trait::Resource;

program::within!("sealed-posts", of_an_address);

pub type Asked = program::within::ByTrait<Op>;
pub type Query = Nothing;
pub type Reply = Nothing;

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Act,
)]
#[act(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// Post at the root. The text and file descriptions in `words` are sealed under the current
    /// key as `<sender>/<message_id>` and `<sender>/<message_id>/files`. Only the encrypted chunks
    /// and the ids under which they were kept are named outside the seal.
    Post {
        at: Resource,
        message_id: String,
        words: String,
        files: Vec<PostedFile>,
    } = 0,
}

pub trait SealedPosts {
    fn post(
        ctx: &ExecCtx,
        at: Resource,
        message_id: String,
        words: String,
        files: Vec<PostedFile>,
    ) -> Result<(), Error>;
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

pub fn answer<P: SealedPosts>(_: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {}
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
