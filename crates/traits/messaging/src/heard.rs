//! What whoever keeps the conversations announces at a place's own path as something happens there,
//! and what an account hears of it.
use abi::AccountNumber;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::Principal;
use resource_trait::Resource;
use serde::{Deserialize, Serialize};

/// The kind of the activity announced at a post's address, whose event is [`Posted`].
pub const POSTED_KIND: &str = "posted";

/// The kind of the activity announced at a place once its last hold and draft ended.
pub const CLEARED_KIND: &str = "cleared";

/// The kind of the activity announced at a resource, whose event is [`AccessChanged`].
pub const ACCESS_KIND: &str = "access";

/// The kind of object a message is reported to the notifications role as; its id is the message's.
pub const MESSAGE: &str = "message";

/// A post at any resource as a program watching every post is told it: where, which message, who
/// wrote it, the seq of its thread's first message, whom it mentions, and whether it is a notice.
/// Its blocks stay with whoever keeps the conversations.
#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    PartialEq,
    Eq,
)]
pub struct Posted {
    pub resource: Resource,
    pub seq: u64,
    pub message_id: String,
    pub author: Principal,
    pub thread: Option<u64>,
    pub mentions: Vec<AccountNumber>,
    pub notice: bool,
}

/// Who may post at `resource` may have changed: whether `account` still may, or, with none,
/// whether anyone there still may.
#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    PartialEq,
    Eq,
)]
pub struct AccessChanged {
    pub resource: Resource,
    pub account: Option<AccountNumber>,
}

/// What an account hears in a place, by its own choice there or by the place's default.
#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
)]
pub enum Hears {
    /// It chose Listen: every top-level post.
    Listens,
    /// It owns the place and hears it whole by the place's default.
    Whole,
    /// It chose nothing there and hears what is meant for it, as by `Mentions`.
    Unchosen,
    /// It chose to hear only what is meant for it: what tags it, calls it or answers it.
    Mentions,
    /// It turned the place off.
    Off,
}

/// Which accounts are asked about.
#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Which {
    /// These, each answered for.
    These(Vec<AccountNumber>) = 0,
    /// Those that hear every post at its top level, the first to choose so first.
    Listening = 1,
    /// Those this message reaches: whom it mentions, or calls with everyone there.
    Reached { message_id: String } = 2,
}
