//! The rich composer: what a draft is for (a [`Target`]), the key it is
//! kept and focused under, and the chat op a committed draft becomes. The
//! draft over the host's text field is `draft`; the tree that draws it,
//! `binding`.
pub(crate) mod attachments;
mod binding;
mod cells;
mod code;
mod draft;
mod preview;

pub use attachments::{Attaching, Upload, Waiting};
pub(crate) use binding::{
    Around, Handle, Presses, attaches, chips, commits, dropped, editor, field_box, note_goes,
    picks_a_name, press, presses, quote_preview, text_and_files, to_channel, tool_control,
    under_what_was_refused, with_tokens,
};
pub use binding::{Click, Commit, Event, Outcome, Pieces, view};
pub use draft::{Draft, MentionChoice, Send, focus};
pub(crate) use draft::{editor_id, matching_choices};

use chat_contract::Principal;
use conversations_contract::Op;
use conversations_contract::message::Attachment;
use conversations_contract::{Block, MsgRow, parse_message};
use serde::{Deserialize, Serialize};
use view::host::Error;
use view::says;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Target {
    Post {
        channel: String,
        thread: Option<u64>,
    },
    Edit {
        channel: String,
        seq: u64,
    },
}

impl Target {
    /// A new message of `room`, or a reply under `thread`.
    pub(crate) fn to(room: &crate::Room, thread: Option<u64>) -> Self {
        Target::Post {
            channel: room.id.clone(),
            thread,
        }
    }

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

    /// The channel a key alone says it is for: its number is a thread's or a message's.
    pub fn channel_in(key: &str) -> &str {
        let (rest, mark) = match key.strip_prefix("edit-") {
            Some(rest) => (rest, '-'),
            None => (key.strip_prefix("draft-").unwrap_or(key), '/'),
        };
        match rest.rsplit_once(mark) {
            Some((channel, number)) if number.parse::<u64>().is_ok() => channel,
            _ => rest,
        }
    }

    pub fn is_under(key: &str, channel: &str) -> bool {
        let post = key.strip_prefix("draft-").map(|rest| (rest, '/'));
        let edit = key.strip_prefix("edit-").map(|rest| (rest, '-'));
        let Some((rest, mark)) = post.or(edit) else {
            return false;
        };
        let Some(under) = rest.strip_prefix(channel) else {
            return false;
        };
        let number = under.strip_prefix(mark).map(str::parse::<u64>);
        under.is_empty() || matches!(number, Some(Ok(_)))
    }
}

/// The op a committed draft becomes, `id` naming a new message.
pub fn op(id: String, send: &Send, files: &[Attachment], target: &Target) -> Result<Op, Error> {
    let body = &send.body;
    let empty = body.is_empty() && files.is_empty() && send.quote.is_none();
    if empty {
        return Err(Error::new(
            "invalid_body",
            says!("Message must not be empty", "메시지를 입력하세요"),
        ));
    }
    let mut blocks = blocks(body, files);
    if let Some(link) = &send.quote {
        blocks.insert(0, crate::quoting::block(link));
    }
    Ok(match target.clone() {
        Target::Post { channel, thread } => Op::Post {
            at: crate::place::in_thread(&channel, thread),
            message_id: id,
            blocks,
            in_timeline: thread.is_some() && send.to_channel,
        },
        Target::Edit { channel, seq } => conversations_contract::Op::EditOver {
            resource: crate::place::resource(&channel),
            seq,
            blocks,
            over: self::blocks(send.over.as_deref().unwrap_or_default(), files),
        },
    })
}

pub(crate) fn web_links(body: &str) -> Vec<String> {
    let blocks = blocks(body, &[]);
    let links = conversations_contract::web_links(&blocks);
    links.into_iter().map(str::to_owned).collect()
}

fn blocks(body: &str, files: &[Attachment]) -> Vec<Block> {
    let mut blocks = match body.is_empty() {
        true => Vec::new(),
        false => parse_message(body),
    };
    blocks.extend(files.iter().cloned().map(Block::Attachment));
    blocks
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
            over: None,
        }
    }

    fn reply() -> Target {
        Target::Post {
            channel: "general".into(),
            thread: Some(4),
        }
    }

    fn at(thread: Option<u64>) -> conversations::Address {
        crate::place::in_thread("general", thread)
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
