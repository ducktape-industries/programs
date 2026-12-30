//! Where the reply a conversation is writing is heard, and the reply as harness's own screen draws it
//! from what was heard.
use agents_trait::LiveReply;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::wire::fold::said;
use crate::{Forming, Partial, Wire};

/// Where the reply a conversation is writing is heard: a lane, a node and what to ask it there, as a
/// view's `lane.follow` takes them, and the reply's number, which `PartialSince` answers too.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct LiveFeed {
    pub conversation: u64,
    pub reply: u64,
    pub lane: String,
    pub node: Vec<u8>,
    pub ask: Vec<u8>,
}

impl From<agents_trait::LiveFeed> for LiveFeed {
    fn from(feed: agents_trait::LiveFeed) -> Self {
        LiveFeed {
            conversation: feed.conversation,
            reply: feed.reply,
            lane: feed.lane,
            node: feed.node,
            ask: feed.ask,
        }
    }
}

impl From<LiveFeed> for agents_trait::LiveFeed {
    fn from(feed: LiveFeed) -> Self {
        agents_trait::LiveFeed {
            posts_as: crate::post_input::posts_as(feed.conversation),
            conversation: feed.conversation,
            reply: feed.reply,
            lane: feed.lane,
            node: feed.node,
            ask: feed.ask,
        }
    }
}

impl From<&LiveReply> for Partial {
    fn from(reply: &LiveReply) -> Self {
        let blocks = reply.said().iter();
        let blocks: Vec<_> = blocks
            .map(|block| said(block.clone(), |_, input| input))
            .collect();
        let is_last_kept = matches!(blocks.last(), Some(Some(_)));
        let forming = match reply.forming() {
            Some(index) if is_last_kept => Forming::Kept { index },
            Some(index) => Forming::Skipped { index },
            None => Forming::Nothing,
        };
        Partial {
            said: blocks.into_iter().flatten().collect(),
            forming,
            ..Partial::new(Wire::Harness)
        }
    }
}
