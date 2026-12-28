//! A conversation's reply as whoever hears it holds it: where it is heard, the words said so far and
//! each post being written among them. What is heard is only seen: harness reads the finished reply
//! on chain.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use model_wire::forming::Lines;

use crate::post_input::{PostInput, message_id, posts};
use crate::{Forming, Partial, Place, Said, Wire, fold};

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

#[derive(Clone, Debug, PartialEq, Eq)]
struct Written {
    call: String,
    block: usize,
    input: PostInput,
}

/// A post being written, under the id of the message it becomes once its writing is over and its
/// call has run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LivePost<'a> {
    pub message: String,
    pub call: &'a str,
    pub place: Place,
    pub text: &'a str,
    pub is_over: bool,
}

/// One reply, `number` the one its conversation's `PartialSince` answers on chain.
#[derive(Clone, Debug)]
pub struct LiveReply {
    pub conversation: u64,
    pub number: u64,
    pub partial: Partial,
    lines: Lines,
    posts: Vec<Written>,
}

impl LiveReply {
    pub fn new(conversation: u64, number: u64) -> LiveReply {
        LiveReply {
            conversation,
            number,
            partial: Partial::new(Wire::Harness),
            lines: Lines::default(),
            posts: Vec::new(),
        }
    }

    /// Reads on in what its feed says, from the first byte and cut anywhere.
    pub fn hear(&mut self, bytes: &[u8]) {
        for event in self.lines.read(bytes) {
            fold(&mut self.partial, event, |_, input| input);
            self.partial.next_seq += 1;
            self.read_post();
        }
    }

    /// Each post written in it so far that says where it goes, in order.
    pub fn posts(&self) -> impl Iterator<Item = LivePost<'_>> {
        let forming = self.forming();
        self.posts.iter().filter_map(move |written| {
            Some(LivePost {
                message: message_id(self.conversation, &written.call),
                call: &written.call,
                place: written.input.place()?,
                text: written.input.text(),
                is_over: forming != Some(written.block),
            })
        })
    }

    fn forming(&self) -> Option<usize> {
        let is_open = matches!(self.partial.forming, Forming::Kept { .. });
        is_open
            .then(|| self.partial.said.len().checked_sub(1))
            .flatten()
    }

    fn read_post(&mut self) {
        let block = self.partial.said.len().wrapping_sub(1);
        let Some(Said::ToolUse { id, name, input }) = self.partial.said.last() else {
            return;
        };
        if !posts(name) {
            return;
        }
        let is_known = self.posts.last().is_some_and(|post| post.block == block);
        if !is_known {
            self.posts.push(Written {
                call: id.clone(),
                block,
                input: PostInput::default(),
            });
        }
        if let Some(post) = self.posts.last_mut() {
            post.input.read(input);
        }
    }
}

#[cfg(test)]
mod tests;
