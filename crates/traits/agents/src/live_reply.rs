//! A conversation's reply as whoever hears it holds it: where it is heard, what was said of it so far
//! and each post being written in it. What is heard is only seen: what became of the reply is the
//! chain's to tell.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use model_wire::forming::Lines;
use model_wire::{Block, Event};
use resource_trait::Address;

use crate::post_input::{PostInput, posts};

/// Where the reply a conversation is writing is heard: a lane, a node and what to ask it there, as a
/// view's `lane.follow` takes them, and the reply's number, which grows with each. A post in it becomes
/// the message whose id is `posts_as` and then the id of the call that writes it. The feed of an encrypted
/// conversation is encrypted too (`sealed_words::feed`), under a key that goes by the agent, the
/// conversation and the call that posts the text the reply ends on: `21/41/answer-12/heard`.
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
    /// Whether its agent may yet say something else in its place.
    pub may_give_way: bool,
}

/// The text of a reply whose text is posted by itself: what it wrote last, whichever tool its provider ran
/// before that.
#[derive(Clone, Debug)]
struct Answer {
    call: String,
    at: Address,
    text: String,
    is_parted: bool,
}

impl Answer {
    fn grows(&mut self, text: &str) {
        let is_next = self.is_parted && !text.trim().is_empty();
        if is_next {
            self.text.clear();
            self.is_parted = false;
        }
        if !self.is_parted {
            self.text.push_str(text);
        }
    }
}

/// One reply, `number` the one its feed names. A feed says it in the lines of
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
    answer: Option<Answer>,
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
            answer: None,
        }
    }

    /// One whose text is its answer, which `call` posts `at` the place its conversation is held in.
    pub fn answering(feed: &LiveFeed, call: String, at: Address) -> LiveReply {
        let answer = Answer {
            call,
            at,
            text: String::new(),
            is_parted: false,
        };
        LiveReply {
            answer: Some(answer),
            ..LiveReply::of(feed)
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
        let posts = self.posts.iter().filter_map(move |written| {
            Some(LivePost {
                message: format!("{}{}", self.posts_as, written.call),
                at: written.input.at()?,
                text: written.input.text(),
                is_over: forming != Some(written.block),
                may_give_way: false,
            })
        });
        let is_written = forming.is_some() && matches!(self.said.last(), Some(Block::Text { .. }));
        let answer = self.answer.iter().filter(|answer| !answer.text.is_empty());
        posts.chain(answer.map(move |answer| LivePost {
            message: format!("{}{}", self.posts_as, answer.call),
            at: answer.at.clone(),
            text: &answer.text,
            is_over: !is_written,
            may_give_way: true,
        }))
    }

    fn take(&mut self, event: Event) {
        match event {
            Event::Block { index, block } => {
                if let Some(answer) = &mut self.answer {
                    match &block {
                        Block::Text { text, .. } => answer.grows(text),
                        Block::ServerToolUse { .. } | Block::ServerToolResult { .. } => {
                            answer.is_parted = true;
                        }
                        _ => {}
                    }
                }
                self.said.push(block);
                self.forming = Some(index);
            }
            Event::Delta { index, text } if self.forming == Some(index) => {
                let last = self.said.last_mut();
                if let (Some(Block::Text { .. }), Some(answer)) = (&last, &mut self.answer) {
                    answer.grows(&text);
                }
                if let Some(grown) = last.and_then(text_of) {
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
