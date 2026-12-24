//! What a sealed post's MLS message holds once it is opened: the blocks its author wrote, and the
//! post's own id, so what one message holds is never read as another's.
use borsh::{BorshDeserialize, BorshSerialize};

use crate::{AccountNumber, Block, credential};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct SealedPost {
    pub message_id: String,
    pub blocks: Vec<Block>,
}

impl SealedPost {
    /// The name its form goes by where a notice carries the message that holds it.
    pub const FORM: &str = "conversations/sealed-post/1";

    pub fn opened(
        plain: &[u8],
        sender: &[u8],
        chain: &[u8],
        author: AccountNumber,
        message_id: &str,
    ) -> Option<Vec<Block>> {
        let said: SealedPost = borsh::from_slice(plain).ok()?;
        let theirs = said.message_id == message_id && sender == credential(chain, author);
        theirs.then_some(said.blocks)
    }
}
