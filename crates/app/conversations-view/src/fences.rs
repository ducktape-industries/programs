//! Which block of which message a fenced block is, named alike wherever that message is drawn: its
//! room, its thread, a quote of it and its peek. A screen settled in one is settled in them all.
use conversations_contract::{Block, MsgRow};

use crate::Conversation;
use crate::markup::{block_key, folded_key, remarked};
use crate::message::ChatMessage;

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

impl Conversation {
    pub(crate) fn fences_seen(&self, message: &ChatMessage) -> u64 {
        let blocks = conversations_contract::every_block(&message.blocks);
        let within = blocks.filter_map(|block| self.message_within(block));
        let ids = within.map(|row| row.message_id.as_str());
        let revisions = ids.chain([message.id.as_str()]).map(|id| {
            let prefix = format!("{}-", message_key(id));
            self.fences.revision_under(&prefix)
        });
        revisions.sum()
    }

    fn message_within(&self, block: &Block) -> Option<&MsgRow> {
        if let Block::Quote(spans) = block {
            return self.quoted("", spans)?.1;
        }
        let link = remarked(block, &self.session.chain_id, &self.stored)?;
        self.remark(&link)?.said
    }
}
