//! A notice of a text whose words are encrypted beside it, as every program says one that a phone reads
//! while its app is closed.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::{ProgramId, Sealed};

/// The message of a notice said sealed (`notifier_trait::Sealed`). `sealed` holds the notice's words
/// (`thing_keys::Words`), encrypted by the name `thing_keys::notice_of` makes of the item's.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Noted {
    pub by: ProgramId,
    pub kind: String,
    pub id: String,
    pub item: String,
    pub sealed: Sealed,
}

impl Noted {
    pub const FORM: &str = "ducktape-encryption/1/noted";
}
