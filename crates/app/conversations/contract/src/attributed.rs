//! The reasons conversations reports a message's relations under in the notifications record, as
//! every reader of that record names them.

use crate::{MsgRow, RoomMention};
use borsh::{BorshDeserialize, BorshSerialize};
pub use messaging_trait::{MESSAGE, mentioned, room_mentions};
use notifier_trait::Reason;

pub const DIRECT: &str = "direct";
pub const THREAD: &str = "thread";
pub const LISTEN: &str = "listen";
pub const WATCH: &str = "watch";
pub const AGENTS: &str = "agents";
pub const CHANNEL: &str = "channel";
pub const HERE: &str = "here";
pub const NOTICE: &str = "notice";
pub const REACTION: &str = "reaction";
pub const REPORT: &str = "report";

pub fn addressed(reason: &Reason) -> bool {
    match reason {
        Reason::Mention => true,
        Reason::Defined(reason) => [DIRECT, CHANNEL, HERE, NOTICE].contains(&reason.as_str()),
        _ => false,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Reacted {
    pub message_id: String,
    pub emoji: String,
}

pub fn calls_agents(row: &MsgRow) -> bool {
    room_mentions(&row.blocks).any(RoomMention::calls_agents)
}
