//! A room laid out as the list of its topics (`Given::topics`): which one stands beside the list, the one
//! the room asks for of its own accord, and what a row says of each: the words it began with, its newest
//! answer, and how what links it stands. What was said is read in the thread beside, never here.
use std::collections::BTreeSet;

use conversations_contract::frame::Topics;
use conversations_contract::{Block, Mark, MsgRow, Span};
use serde::{Deserialize, Serialize};
use view::faces::Wearer;
use view::prelude::*;

use crate::linked::Together;
use crate::message::ChatMessage;
use crate::{Conversation, InThread, Pane};

/// More than two lines of a row hold at its widest, in bytes.
const SAID_AT_MOST: usize = 600;
const AFTER_A_NAME: [char; 4] = [' ', ',', ':', '\n'];

/// The list as its embedder last asked for it, and what it asked back since the reader came to the room.
#[derive(Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Listed {
    given: Option<Topics>,
    room: String,
    /// The topic asked for, until one stands beside the list.
    asked: Option<u64>,
    /// The topics that stood beside it: what the reader opened is new to them no longer.
    stood: BTreeSet<u64>,
    /// The reader's own post that begins one, until the network lists it or they go to another topic.
    began: Option<String>,
}

impl Listed {
    /// Whether anything of it moved as it stands in `room`.
    fn stands_in(&mut self, room: String) -> bool {
        let mut moved = false;
        if self.given.is_none() || self.room != room {
            let anew = Listed {
                given: self.given,
                room: self.given.map(|_| room).unwrap_or_default(),
                ..Listed::default()
            };
            moved = *self != anew;
            *self = anew;
        }
        if let Some(open) = self.given.and_then(|topics| topics.open) {
            moved |= self.asked.take().is_some();
            moved |= self.stood.insert(open);
        }
        moved
    }
}

/// A topic as its row says it.
#[derive(Clone, PartialEq)]
pub(crate) struct Topic {
    pub(crate) face: Wearer,
    pub(crate) words: String,
    pub(crate) is_open: bool,
    pub(crate) is_new: bool,
    pub(crate) stands: Option<Together>,
    pub(crate) newest: Option<Newest>,
}

/// The newest answer of a topic, of how many.
#[derive(Clone, PartialEq)]
pub(crate) struct Newest {
    pub(crate) says: Says,
    pub(crate) replies: u64,
}

/// `Nothing` where it is not to be read here: in a sealed room, or once it is deleted.
#[derive(Clone, PartialEq)]
pub(crate) enum Says {
    Awaited,
    This { by: String, words: String },
    Nothing,
}

impl Conversation {
    pub(crate) fn draws_topics(&self, pane: Pane) -> bool {
        pane == Pane::Timeline && self.topics.given.is_some()
    }

    /// The topic that stands beside the list, in a pane its embedder keeps.
    pub(crate) fn topic_beside(&self) -> Option<u64> {
        self.topics.given.and_then(|topics| topics.open)
    }

    /// What a pane's rows rest on, and what the one under the pointer lights up in.
    pub(crate) fn grounds(&self, pane: Pane, theme: &Theme) -> (Hsla, Hsla) {
        match self.draws_topics(pane) {
            true => (theme.sidebar, theme.sidebar_raised),
            false => (theme.background, theme.surface_raised),
        }
    }

    pub(crate) fn lists_topics(&mut self, given: Option<Topics>, cx: &mut Context<Self>) {
        let beside = |topics: Option<Topics>| topics.and_then(|topics| topics.open);
        let left = beside(self.topics.given).filter(|left| beside(given) != Some(*left));
        if left.is_some() {
            self.goes_to_a_topic(cx);
        }
        self.topics.given = given;
    }

    /// Where the reader went last is where they read: what they began before comes no more beside the list.
    pub(crate) fn goes_to_a_topic(&mut self, cx: &mut Context<Self>) {
        if self.topics.began.take().is_some() {
            cx.notify();
        }
    }

    /// The reader's own post begins a topic, which comes to stand beside the list as the network lists it:
    /// what answers it comes where they read.
    pub(crate) fn begins_a_topic(&mut self, message_id: &str) {
        if self.draws_topics(Pane::Timeline) {
            self.topics.began = Some(message_id.to_owned());
        }
    }

    pub(crate) fn settle_topics(&mut self, cx: &mut Context<Self>) {
        if self.topics.stands_in(self.room_id()) {
            cx.notify();
        }
        let may_ask = self.reads.hears;
        let Some(topics) = self.topics.given.filter(|_| may_ask) else {
            return;
        };
        let begun = self.topic_begun();
        if begun.is_some() {
            self.topics.began = None;
        }
        let wants_one = topics.open.is_none() && self.topics.asked.is_none();
        let first = || wants_one.then(|| self.topic_to_read()).flatten();
        let Some(at) = begun.or_else(first) else {
            return;
        };
        self.topics.asked = Some(at.root);
        cx.notify();
        self.open_unasked(at, cx);
    }

    fn topic_begun(&self) -> Option<InThread> {
        let began = self.topics.began.as_ref()?;
        let shown = self.shown(Pane::Timeline);
        let mut listed = shown.rows().filter(|row| row.seq != 0);
        let row = listed.find(|row| row.message_id == *began)?;
        Some(InThread::under(row.seq))
    }

    /// The message the room was opened on, or its older rows were read around, else the newest said in it.
    fn topic_to_read(&self) -> Option<InThread> {
        let room = self.room.as_ref().filter(|_| !self.is_landing())?;
        let shown = self.shown(Pane::Timeline);
        let opened_on = self.timeline_drawn.borrow().opened_on;
        let landed = opened_on.or_else(|| room.landing());
        if let Some(landed) = landed.filter(|seq| shown.row(*seq).is_some()) {
            return Some(InThread::under(landed));
        }
        let chat = self.stored.program(chat_contract::PROGRAM);
        let is_said = |row: &&MsgRow| {
            let joined = chat_contract::joined_by(chat, &row.message_id, &row.blocks);
            row.seq != 0 && !row.deleted && joined.is_none()
        };
        let newest = shown.rows().filter(is_said).last()?;
        Some(InThread::of(newest.seq, newest.thread))
    }

    /// What a press on a row of the list opens beside it.
    pub(crate) fn topic_pressed(&self, pane: Pane, seq: u64) -> Option<InThread> {
        let is_one = self.draws_topics(pane) && seq != 0;
        let shown = self.shown(pane);
        let row = shown.row(seq).filter(|_| is_one)?;
        Some(InThread::of(row.seq, row.thread))
    }

    /// Where the newest answer to a message stands.
    pub(crate) fn newest_answer_at(
        &self,
        reply: Option<u64>,
        replies: u64,
    ) -> Option<(String, u64)> {
        let reply = reply.filter(|_| replies != 0)?;
        Some((self.room_id(), reply))
    }

    /// What the row of `message` says where `pane` lists topics. A reply said in the room too stands for the
    /// thread it is in, which a press on it opens.
    pub(crate) fn topic(&self, pane: Pane, message: &ChatMessage) -> Option<Topic> {
        if !self.draws_topics(pane) {
            return None;
        }
        let root = message.in_thread().root;
        let newest = self.newest_answer(message);
        let mut listed = Topic {
            face: self.faces().by(&message.from),
            words: self.words_in_a_row(message),
            is_open: self.topic_beside() == Some(root),
            is_new: false,
            stands: None,
            newest,
        };
        if message.pending || message.seq == 0 {
            return Some(listed);
        }
        listed.is_new = !listed.is_open && self.is_new_to_the_reader(message);
        let asked = crate::working::stands_under(self, message);
        listed.stands = asked.or_else(|| self.stands_together(message));
        Some(listed)
    }

    fn is_new_to_the_reader(&self, message: &ChatMessage) -> bool {
        let root = message.in_thread().root;
        let me = self.me();
        let newest = self.newest_answer_at(message.newest_reply, message.reply_count);
        let newest = newest.and_then(|at| self.quotes.row(&at).flatten());
        let answered_last = newest.is_some_and(|row| Some(&row.author) == me.as_ref());
        let was_read_to = self.read_to(Pane::Timeline).map(|read| read.seq);
        let came_since = was_read_to.is_some_and(|read| message.seq > read);
        let is_the_readers = Some(&message.from) == me.as_ref();
        let is_said = !message.joined && !is_the_readers;
        let begins_new = came_since && is_said && !self.topics.stood.contains(&root);
        begins_new || (!answered_last && self.has_unread_replies(root))
    }

    fn stands_together(&self, message: &ChatMessage) -> Option<Together> {
        let written = crate::markup::embedded_in(self, &message.blocks, Some(&message.from));
        let linking = self.linking_under(message.seq).iter().cloned();
        let links: Vec<String> = written.into_iter().chain(linking).collect();
        self.linked().tells(move |linked| linked.together(&links))
    }

    fn newest_answer(&self, message: &ChatMessage) -> Option<Newest> {
        let at = self.newest_answer_at(message.newest_reply, message.reply_count)?;
        let says = match self.quotes.row(&at) {
            None if self.room_unsealed() => Says::Awaited,
            Some(Some(row)) if !row.deleted => self.answer_says(row),
            _ => Says::Nothing,
        };
        Some(Newest {
            says,
            replies: message.reply_count,
        })
    }

    fn answer_says(&self, row: &MsgRow) -> Says {
        let mut answer = row.clone();
        answer.blocks = unaddressed(&row.blocks);
        let rooms = &self.rooms_shown;
        let answer = crate::message::chat_message(answer, self.names(), rooms, &self.stored);
        Says::This {
            by: answer.author.clone(),
            words: self.words_in_a_row(&answer),
        }
    }

    /// The first words of a message, one after another, each address as the name of what it leads to.
    fn words_in_a_row(&self, message: &ChatMessage) -> String {
        let mut named = message.clone();
        for block in &mut named.blocks {
            let (Block::Paragraph(spans) | Block::Quote(spans)) = block else {
                continue;
            };
            for span in spans {
                let address = span.marks.iter().find_map(|mark| match mark {
                    Mark::Link(link) if *link == span.text => Some(link),
                    _ => None,
                });
                if let Some(link) = address {
                    span.text = self.link_reads(link);
                }
            }
        }
        let said = crate::message::quoted(&named, self.names());
        let mut words = String::new();
        for word in said.split_whitespace() {
            if words.len() > SAID_AT_MOST {
                break;
            }
            if !words.is_empty() {
                words.push(' ');
            }
            words.push_str(word);
        }
        words
    }
}

/// What an answer says after whom it is addressed to: the topic it stands under says that already.
fn unaddressed(blocks: &[Block]) -> Vec<Block> {
    let mut blocks = blocks.to_vec();
    let Some(Block::Paragraph(spans)) = blocks.first_mut() else {
        return blocks;
    };
    let names_somebody = |span: &Span| {
        let mut marks = span.marks.iter();
        marks.any(|mark| matches!(mark, Mark::Mention(_) | Mark::RoomMention(_)))
    };
    let is_the_address =
        |span: &Span| names_somebody(span) || span.text.trim_matches(AFTER_A_NAME).is_empty();
    if !spans.first().is_some_and(names_somebody) {
        return blocks;
    }
    let says = spans.iter().position(|span| !is_the_address(span));
    match says {
        Some(at) => {
            spans.drain(..at);
            spans[0].text = spans[0].text.trim_start_matches(AFTER_A_NAME).to_owned();
        }
        None if blocks.len() > 1 => {
            blocks.remove(0);
        }
        None => {}
    }
    blocks
}

#[cfg(test)]
mod tests {
    use super::*;
    use chat_contract::Principal;

    fn mention(account: u64) -> Span {
        Span {
            text: format!("<@{account}>"),
            marks: vec![Mark::Mention(Principal::Account(account))],
        }
    }

    #[test]
    fn an_answer_says_what_stands_after_whom_it_is_addressed_to() {
        let said = |spans: Vec<Span>| unaddressed(&[Block::Paragraph(spans)]);
        let plain = |text: &str| vec![Block::Paragraph(vec![Span::plain(text)])];
        assert_eq!(said(vec![mention(18), Span::plain(" done")]), plain("done"));
        let two = vec![
            mention(18),
            Span::plain(", "),
            mention(15),
            Span::plain(": live"),
        ];
        assert_eq!(said(two), plain("live"));
        assert_eq!(said(vec![Span::plain("as before")]), plain("as before"));
        let named_later = vec![Span::plain("ask "), mention(15)];
        let kept = vec![Block::Paragraph(named_later.clone())];
        assert_eq!(said(named_later), kept);
        let alone = vec![Block::Paragraph(vec![mention(18)])];
        assert_eq!(unaddressed(&alone), alone);
        let on_a_line = [alone, plain("the second line")].concat();
        assert_eq!(unaddressed(&on_a_line), plain("the second line"));
    }
}
