//! The reasons conversations reports a message's relations under in the notifications record, as
//! every reader of that record names them.

use crate::{AccountNumber, Block, Mark, MsgRow, Principal, RoomMention};
use borsh::{BorshDeserialize, BorshSerialize};
use notifications_contract::Reason;

pub const MESSAGE: &str = "message";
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

pub fn mentioned(blocks: &[Block]) -> impl Iterator<Item = AccountNumber> + '_ {
    crate::every_block(blocks)
        .flat_map(Block::spans)
        .flat_map(|span| &span.marks)
        .filter_map(|mark| match mark {
            Mark::Mention(Principal::Account(number)) => Some(*number),
            _ => None,
        })
}

pub fn room_mentions(blocks: &[Block]) -> impl Iterator<Item = RoomMention> + '_ {
    crate::every_block(blocks)
        .flat_map(Block::spans)
        .flat_map(|span| &span.marks)
        .filter_map(|mark| match mark {
            Mark::RoomMention(mention) => Some(*mention),
            _ => None,
        })
}

pub fn calls_agents(row: &MsgRow) -> bool {
    let top_level = row.thread.is_none();
    let calls = room_mentions(&row.blocks).any(RoomMention::wakes_agents);
    top_level && calls
}
