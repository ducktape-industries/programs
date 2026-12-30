//! A conversation's reply as whoever hears it holds it: where it is heard, what was said of it so far
//! and each post being written in it. What is heard is only seen: what became of the reply is the
//! chain's to tell.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use model_wire::forming::Lines;
use model_wire::{Block, Event};
use resource_trait::Address;

use crate::post_input::{PostInput, posts};

/// Where the reply a conversation is writing is heard: a lane, a node and what to ask it there, as a
/// view's `lane.follow` takes them, and the reply's number, which `Query::Forming` answers too. A post
/// in it becomes the message whose id is `posts_as` and then the id of the call that writes it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct LiveFeed {
    pub conversation: u64,
    pub reply: u64,
    pub lane: String,
    pub node: Vec<u8>,
    pub ask: Vec<u8>,
    pub posts_as: String,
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
    pub at: Address,
    pub text: &'a str,
    pub is_over: bool,
}

/// One reply, `number` the one `Query::Forming` answers. A feed says it in the lines of
/// `model_wire::forming`, whichever model writes it, and a post in it is a call of the tool
/// `post_input` reads.
#[derive(Clone, Debug)]
pub struct LiveReply {
    pub conversation: u64,
    pub number: u64,
    posts_as: String,
    said: Vec<Block>,
    forming: Option<u64>,
    lines: Lines,
    posts: Vec<Written>,
}

impl LiveReply {
    pub fn of(feed: &LiveFeed) -> LiveReply {
        LiveReply {
            conversation: feed.conversation,
            number: feed.reply,
            posts_as: feed.posts_as.clone(),
            said: Vec::new(),
            forming: None,
            lines: Lines::default(),
            posts: Vec::new(),
        }
    }

    /// Reads on in what its feed says, from the first byte and cut anywhere.
    pub fn hear(&mut self, bytes: &[u8]) {
        for event in self.lines.read(bytes) {
            self.take(event);
            self.read_post();
        }
    }

    /// Its blocks so far.
    pub fn said(&self) -> &[Block] {
        &self.said
    }

    /// The number of the block being written, the last of `said`.
    pub fn forming(&self) -> Option<u64> {
        self.forming
    }

    /// Each post written in it so far that says where it goes, in order.
    pub fn posts(&self) -> impl Iterator<Item = LivePost<'_>> {
        let forming = self.forming.and_then(|_| self.said.len().checked_sub(1));
        self.posts.iter().filter_map(move |written| {
            Some(LivePost {
                message: format!("{}{}", self.posts_as, written.call),
                at: written.input.at()?,
                text: written.input.text(),
                is_over: forming != Some(written.block),
            })
        })
    }

    fn take(&mut self, event: Event) {
        match event {
            Event::Block { index, block } => {
                self.said.push(block);
                self.forming = Some(index);
            }
            Event::Delta { index, text } if self.forming == Some(index) => {
                if let Some(grown) = self.said.last_mut().and_then(text_of) {
                    grown.push_str(&text);
                }
            }
            Event::End { index } if self.forming == Some(index) => self.forming = None,
            Event::Delta { .. }
            | Event::End { .. }
            | Event::Reply(_)
            | Event::Failed(_)
            | Event::Over(_)
            | Event::Had { .. }
            | Event::UnderWay { .. }
            | Event::Unknown => {}
        }
    }

    fn read_post(&mut self) {
        let block = self.said.len().wrapping_sub(1);
        let Some(Block::ToolUse { id, name, input }) = self.said.last() else {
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

fn text_of(block: &mut Block) -> Option<&mut String> {
    match block {
        Block::Text { text, .. }
        | Block::Reasoning { text, .. }
        | Block::Summary { text, .. }
        | Block::ToolUse { input: text, .. }
        | Block::ServerToolUse { input: text, .. } => Some(text),
        Block::Redacted { .. }
        | Block::ServerToolResult { .. }
        | Block::Image { .. }
        | Block::Kept { .. }
        | Block::Undrawn { .. }
        | Block::Unknown => None,
    }
}

#[cfg(test)]
mod tests;
