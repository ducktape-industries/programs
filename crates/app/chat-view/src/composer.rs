//! The rich composer: what a draft is for (a [`Target`]), the key it is
//! kept and focused under, and the chat op a committed draft becomes. The
//! draft over the host's text field is `draft`; the tree that draws it,
//! `binding`.
pub(crate) mod attachments;
mod binding;
mod draft;
mod preview;

pub use attachments::{Attaching, Upload, Waiting};
pub use binding::{Click, Event, Outcome, view};
pub(crate) use binding::{
    Handle, Presses, chips, dropped, editor, mention_popup, opening, picks, press, presses,
    quote_preview, to_channel,
};
pub use draft::{Draft, HeldSend, MentionChoice, Place, Send, focus};
pub(crate) use draft::{editor_id, matching_choices};

use chat::Principal;
use conversations::Op;
use conversations::message::{Attachment, Mark, Span};
use conversations::{Block, MsgRow, parse_message};
use serde::{Deserialize, Serialize};
use view::host::Error;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Target {
    Post {
        channel: String,
        thread: Option<u64>,
    },
    Edit {
        channel: String,
        seq: u64,
        base_rev: u32,
    },
}

impl Target {
    pub fn channel(&self) -> &str {
        match self {
            Target::Post { channel, .. } | Target::Edit { channel, .. } => channel,
        }
    }

    /// The key the draft is kept under; its editor is `<key>/editor`.
    pub fn key(&self) -> String {
        match self {
            Target::Post {
                channel,
                thread: None,
            } => format!("draft-{channel}"),
            Target::Post {
                channel,
                thread: Some(root),
            } => format!("draft-{channel}/{root}"),
            Target::Edit { channel, seq, .. } => format!("edit-{channel}-{seq}"),
        }
    }

    /// Whether `key` is an edit's.
    pub fn edits(key: &str) -> bool {
        key.starts_with("edit-")
    }
}

/// The op a committed draft becomes, `id` naming a new message.
pub fn op(id: String, send: &Send, files: &[Attachment], target: &Target) -> Result<Op, Error> {
    let body = &send.body;
    let empty = body.is_empty() && files.is_empty() && send.quote.is_none();
    if empty {
        return Err(Error::new("invalid_body", "Message must not be empty"));
    }
    let mut blocks = match body.is_empty() {
        true => Vec::new(),
        false => parse_message(body),
    };
    if let Some(link) = &send.quote {
        blocks.insert(0, crate::quoting::block(link));
    }
    blocks.extend(files.iter().cloned().map(Block::Attachment));
    Ok(match target.clone() {
        Target::Post { channel, thread } => Op::Post {
            at: conversations::Address::in_thread(chat::room(&channel), thread),
            message_id: id,
            blocks,
            in_timeline: thread.is_some() && send.to_channel,
        },
        Target::Edit {
            channel,
            seq,
            base_rev,
        } => conversations::Op::Edit {
            resource: chat::room(&channel),
            seq,
            blocks,
            base_rev: Some(base_rev),
        },
    })
}

pub fn waiting_row(waiting: &Waiting, author: Principal) -> Option<MsgRow> {
    let Target::Post { thread, .. } = &waiting.target else {
        return None;
    };
    let names: Vec<&str> = waiting
        .files
        .iter()
        .map(|file| file.name.as_str())
        .collect();
    let mut blocks = match waiting.send.body.is_empty() {
        true => Vec::new(),
        false => parse_message(&waiting.send.body),
    };
    if let Some(link) = &waiting.send.quote {
        blocks.insert(0, crate::quoting::block(link));
    }
    blocks.push(Block::Paragraph(vec![Span {
        text: crate::words::waiting_for(&names),
        marks: vec![Mark::Italic],
    }]));
    Some(MsgRow {
        message_id: waiting.row.clone(),
        blocks,
        thread: *thread,
        ..MsgRow::by(author)
    })
}

pub fn pending_row(op: &Op, author: Principal) -> Option<MsgRow> {
    let Op::Post {
        at,
        message_id,
        blocks,
        ..
    } = op
    else {
        return None;
    };
    Some(MsgRow {
        message_id: message_id.clone(),
        blocks: blocks.clone(),
        thread: at.thread(),
        ..MsgRow::by(author)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn send(to_channel: bool) -> Send {
        Send {
            body: "look".into(),
            quote: None,
            to_channel,
        }
    }

    fn reply() -> Target {
        Target::Post {
            channel: "general".into(),
            thread: Some(4),
        }
    }

    fn at(thread: Option<u64>) -> conversations::Address {
        conversations::Address::in_thread(chat::room("general"), thread)
    }

    #[test]
    fn a_ticked_reply_is_one_post_also_in_the_timeline() {
        let posted = op("m".into(), &send(true), &[], &reply()).unwrap();
        let Op::Post {
            at: to,
            in_timeline,
            ..
        } = &posted
        else {
            panic!("a post: {posted:?}")
        };
        assert_eq!((to, *in_timeline), (&at(Some(4)), true));
        let held = pending_row(&posted, Principal::Account(7)).unwrap();
        assert_eq!(held.thread, Some(4));
    }

    #[test]
    fn an_unticked_reply_and_a_room_post_stay_out_of_the_timeline() {
        let posted = op("m".into(), &send(false), &[], &reply()).unwrap();
        let Op::Post {
            at: to,
            in_timeline,
            ..
        } = &posted
        else {
            panic!("a post: {posted:?}")
        };
        assert_eq!((to, *in_timeline), (&at(Some(4)), false));
        let room = Target::Post {
            channel: "general".into(),
            thread: None,
        };
        let posted = op("m".into(), &send(true), &[], &room).unwrap();
        let Op::Post {
            at: to,
            in_timeline,
            ..
        } = &posted
        else {
            panic!("a post: {posted:?}")
        };
        assert_eq!((to, *in_timeline), (&at(None), false));
    }
}
