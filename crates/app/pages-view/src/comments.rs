//! A page's comments: one chat room per page, `pages/<page id>`, each comment a thread whose root
//! quotes the words it is about. Resolving reacts ✅ on the root; reopening takes it back. The
//! quote is found again in the page's blocks each time it is drawn, or the note says it changed.
use chat::{Block, MsgRow, Op, PageRequest, PostPolicy, Principal, Span, ask};
use view::prelude::*;

use crate::inline::Names;

pub(crate) const RESOLVED: &str = "✅";

/// One comment: its thread's root, what it quotes and says, and how it stands.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Note {
    pub(crate) seq: u64,
    pub(crate) author: Option<u64>,
    pub(crate) time: u64,
    pub(crate) quote: String,
    pub(crate) text: String,
    pub(crate) replies: u64,
    pub(crate) resolved: bool,
}

/// One reply in a comment's thread.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Said {
    pub(crate) author: Option<u64>,
    pub(crate) time: u64,
    pub(crate) text: String,
}

pub(crate) fn room_id(path: &str) -> String {
    let mut id = String::from("pages");
    for character in path.chars() {
        match character {
            '~' => id.push_str("~t"),
            '/' => id.push_str("~s"),
            ':' => id.push_str("~c"),
            other => id.push(other),
        }
    }
    id
}

pub(crate) fn room_name(path: &str) -> String {
    format!("pages{path}")
}

fn account(principal: &Principal) -> Option<u64> {
    match principal {
        Principal::Account(number) => Some(*number),
        _ => None,
    }
}

fn spans_text(spans: &[Span]) -> String {
    spans.iter().map(|span| span.text.as_str()).collect()
}

fn words(blocks: &[Block]) -> String {
    let lines: Vec<String> = blocks
        .iter()
        .filter_map(|block| match block {
            Block::Paragraph(spans) => Some(spans_text(spans)),
            Block::Code { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect();
    lines.join("\n")
}

pub(crate) fn named(text: &str, names: &Names) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find("<@") {
        out.push_str(&rest[..at]);
        let after = &rest[at + 2..];
        let number = after
            .find('>')
            .and_then(|end| after[..end].parse::<u64>().ok().map(|number| (number, end)));
        match number {
            Some((number, end)) => {
                out.push('@');
                out.push_str(
                    names
                        .get(&number)
                        .map(String::as_str)
                        .unwrap_or(&after[..end]),
                );
                rest = &after[end + 1..];
            }
            None => {
                out.push_str("<@");
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

pub(crate) fn note_of(row: &MsgRow) -> Option<Note> {
    if row.deleted | row.thread.is_some() {
        return None;
    }
    let mut quote = None;
    let mut words = Vec::new();
    for block in &row.blocks {
        match block {
            Block::Quote(spans) if quote.is_none() => quote = Some(spans_text(spans)),
            Block::Paragraph(spans) => words.push(spans_text(spans)),
            _ => {}
        }
    }
    let resolved = row
        .reactions
        .iter()
        .any(|reaction| (reaction.emoji == RESOLVED) & (reaction.count > 0));
    Some(Note {
        seq: row.seq,
        author: account(&row.author),
        time: row.time,
        quote: quote?,
        text: words.join("\n"),
        replies: row.reply_count,
        resolved,
    })
}

pub(crate) fn said_of(row: &MsgRow) -> Option<Said> {
    (!row.deleted).then(|| Said {
        author: account(&row.author),
        time: row.time,
        text: words(&row.blocks),
    })
}

fn missing(refusal: &Error) -> bool {
    refusal.code == files::code::NOT_FOUND
}

pub(crate) fn roots(path: &str, me: Option<u64>, after: Option<Vec<u8>>) -> ask::Roots {
    ask::Roots {
        channel_id: room_id(path),
        viewer: me.map(Principal::Account).into_iter().collect(),
        page: PageRequest {
            after,
            ..PageRequest::every()
        },
    }
}

pub(crate) fn notes_of(rows: &[MsgRow]) -> Vec<Note> {
    let mut notes: Vec<Note> = rows.iter().filter_map(note_of).collect();
    notes.sort_by_key(|note| note.seq);
    notes
}

pub(crate) async fn notes(host: Host, path: String, me: Option<u64>) -> Result<Vec<Note>, Error> {
    let read = host.query_all(|after| roots(&path, me, after)).await;
    match read {
        Ok(rows) => Ok(notes_of(&rows)),
        Err(refusal) if missing(&refusal) => Ok(Vec::new()),
        Err(refusal) => Err(refusal),
    }
}

pub(crate) async fn thread(host: Host, path: String, root: u64) -> Result<Vec<Said>, Error> {
    let channel_id = room_id(&path);
    let mut said = Vec::new();
    let mut after = None;
    loop {
        let (_, replies) = host
            .query(ask::Thread {
                channel_id: channel_id.clone(),
                root_seq: root,
                viewer: Vec::new(),
                page: PageRequest {
                    after,
                    ..PageRequest::every()
                },
            })
            .await?;
        said.extend(replies.items.iter().filter_map(said_of));
        match replies.next {
            Some(next) => after = Some(next),
            None => return Ok(said),
        }
    }
}

fn paragraph(text: &str) -> Block {
    Block::Paragraph(vec![Span {
        text: text.to_owned(),
        marks: Vec::new(),
    }])
}

pub(crate) fn opening(path: &str) -> Op {
    Op::CreateChannel {
        channel_id: room_id(path),
        name: room_name(path),
        post_policy: PostPolicy::Open,
    }
}

pub(crate) fn comment(path: &str, message_id: String, quote: &str, text: &str) -> Op {
    Op::PostMessage {
        channel_id: room_id(path),
        message_id,
        blocks: vec![
            Block::Quote(vec![Span {
                text: quote.to_owned(),
                marks: Vec::new(),
            }]),
            paragraph(text),
        ],
        thread: None,
    }
}

pub(crate) fn reply(path: &str, message_id: String, root: u64, text: &str) -> Op {
    Op::PostMessage {
        channel_id: room_id(path),
        message_id,
        blocks: vec![paragraph(text)],
        thread: Some(root),
    }
}

pub(crate) fn resolve(path: &str, root: u64, resolved: bool) -> Op {
    let (channel_id, seq, emoji) = (room_id(path), root, RESOLVED.to_owned());
    match resolved {
        true => Op::AddReaction {
            channel_id,
            seq,
            emoji,
        },
        false => Op::RemoveReaction {
            channel_id,
            seq,
            emoji,
        },
    }
}

pub(crate) fn is_missing_room(refusal: &Error) -> bool {
    missing(refusal)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_has_a_room_of_its_own() {
        assert_eq!(room_id("/shared/pages/a.md"), "pages~sshared~spages~sa.md");
        assert_ne!(room_id("/a~sb"), room_id("/a/b"));
        assert_eq!(room_name("/shared/pages/a.md"), "pages/shared/pages/a.md");
    }

    #[test]
    fn a_root_that_quotes_is_a_comment_and_a_tick_resolves_it() {
        let mut row = MsgRow::by(Principal::Account(18));
        row.seq = 4;
        row.blocks = vec![
            Block::Quote(vec![Span {
                text: "the words".into(),
                marks: Vec::new(),
            }]),
            paragraph("Is this right?"),
        ];
        let note = note_of(&row).expect("a comment");
        assert_eq!(
            (note.quote.as_str(), note.text.as_str(), note.resolved),
            ("the words", "Is this right?", false)
        );
        row.reactions.push(chat::Reaction {
            emoji: RESOLVED.into(),
            count: 1,
            reacted_by_me: false,
        });
        assert!(note_of(&row).unwrap().resolved);
        row.blocks = vec![paragraph("no quote")];
        assert!(note_of(&row).is_none());
    }

    #[test]
    fn a_reply_reads_from_its_blocks_and_names_who_it_mentions() {
        let mut row = MsgRow::by(Principal::Account(18));
        row.text = "flattened".into();
        row.blocks = vec![Block::Paragraph(vec![
            Span {
                text: "ask ".into(),
                marks: Vec::new(),
            },
            Span {
                text: "<@7>".into(),
                marks: vec![chat::Mark::Mention(Principal::Account(7))],
            },
        ])];
        let said = said_of(&row).expect("a reply");
        assert_eq!(said.text, "ask <@7>");
        let names = Names::from([(7, "tech".to_owned())]);
        assert_eq!(named(&said.text, &names), "ask @tech");
        assert_eq!(named("<@9> <@x", &names), "@9 <@x");
    }
}
