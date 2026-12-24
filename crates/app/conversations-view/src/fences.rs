//! Which block of which message a fenced block is, named alike wherever that message is drawn: its
//! room, its thread, a quote of it and its peek. A screen settled in one is settled in them all.
use conversations_contract::Block;

use crate::markup::{block_key, folded_key};

pub(crate) fn message_key(message_id: &str) -> String {
    format!("chat-message-{message_id}")
}

pub(crate) fn code_keys(key: &str, blocks: &[Block]) -> Vec<String> {
    let keyed = blocks.iter().enumerate().flat_map(|(index, block)| {
        let at = block_key(key, index);
        match block {
            Block::Code { .. } => vec![at],
            Block::Details { blocks, .. } => code_keys(&folded_key(&at), blocks),
            _ => Vec::new(),
        }
    });
    keyed.collect()
}
