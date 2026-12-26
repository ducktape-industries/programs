//! The answers agents are writing in the open room, each drawn as the message it becomes: harness's
//! Drafts tells the text this pane lacks, and once a draft is gone its posted message stands in its
//! place until the room lists it. One that posted nothing leaves.
use std::collections::BTreeMap;

use abi::open::Open;
use conversations_contract::message::code_left_open;
use conversations_contract::{Block, MsgRow, Principal, Span, parse_message};
use harness_contract::{ActivityState, Draft, DraftHeld, Place};
use view::prelude::*;

use crate::message::Unlisted;
use crate::room::room_of;
use crate::{Conversation, Pane, Room};
use view::stamped::Stamped;

const MARKS: [(&str, &str); 3] = [("`", "`"), ("**", "**"), ("<@", ">")];

/// An answer under way, its row's seq 0 until it is posted.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Forming {
    conversation: u64,
    pub(crate) row: MsgRow,
    words_that_stood: usize,
}

impl Forming {
    fn written(draft: Draft, author: Principal, held: Option<&Forming>) -> Forming {
        let same = held.filter(|held| held.row.message_id == draft.message);
        let kept = usize::try_from(draft.from)
            .ok()
            .and_then(|bytes| same?.row.text.get(..bytes))
            .unwrap_or_default();
        let text = format!("{kept}{}", draft.text);
        let blocks = parse_message(settled(&text));
        let words_that_stood = same.map_or(0, |held| standing_words(&held.row.blocks, &blocks));
        Forming {
            conversation: draft.conversation,
            words_that_stood,
            row: MsgRow {
                message_id: draft.message,
                thread: draft.place.root(),
                blocks,
                text,
                ..MsgRow::by(author)
            },
        }
    }

    fn is_written(&self) -> bool {
        self.row.seq == 0
    }

    pub(crate) fn is_by(&self, conversation: u64) -> bool {
        self.conversation == conversation
    }

    fn holds(&self) -> DraftHeld {
        DraftHeld {
            conversation: self.conversation,
            message: Some(self.row.message_id.clone()),
            bytes: self.row.text.len() as u64,
        }
    }

    fn says_something(&self) -> bool {
        !self.is_written() || !settled(&self.row.text).trim().is_empty()
    }

    pub(crate) fn unlisted(&self) -> Unlisted {
        match self.is_written() {
            true => Unlisted::Written {
                words_that_stood: self.words_that_stood,
            },
            false => Unlisted::Posted,
        }
    }
}

impl Room {
    fn has_listed(&self, one: &Forming) -> bool {
        let thread = one.row.thread.map(|root| self.threads.get(root));
        let listed = match &thread {
            Some(thread) => thread.as_ref().map(|thread| &thread.replies),
            None => Some(&self.messages),
        };
        let rows = listed.and_then(|rows| rows.ready());
        let mut rows = rows.into_iter().flat_map(|rows| rows.iter());
        match one.is_written() {
            true => rows.any(|row| row.message_id == one.row.message_id),
            false => rows.next_back().is_some_and(|row| row.seq >= one.row.seq),
        }
    }

    fn unlisted(&self) -> impl Iterator<Item = &Forming> {
        let forming = self
            .forming
            .ready()
            .into_iter()
            .flat_map(|held| held.iter());
        forming.filter(|one| !self.has_listed(one))
    }

    /// Each conversation writing an answer to the timeline, and that message's id.
    pub(crate) fn writing(&self) -> impl Iterator<Item = (u64, &str)> {
        let here = self.unlisted().filter(|one| one.row.thread.is_none());
        here.filter(|one| one.says_something())
            .map(|one| (one.conversation, one.row.message_id.as_str()))
    }
}

impl Conversation {
    pub(crate) fn follow_forming(&mut self, cx: &mut Context<Self>) {
        let writers = writers(self);
        let Some(room) = &mut self.room else { return };
        if room.writers == writers {
            return;
        }
        room.writers = writers;
        self.read_forming(cx);
    }

    fn read_forming(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |chat| &mut room_of(chat).forming,
            |chat, reading| {
                let room = room_of(chat);
                let held = room.unlisted().cloned().collect();
                write_on(reading.host(), room.id.clone(), room.writers.clone(), held)
            },
            Self::read_forming,
            Self::open_forming,
        );
    }

    fn open_forming(&mut self, _: &mut Context<Self>) {
        let written: Vec<(Pane, String)> = (self.room.as_ref().into_iter())
            .flat_map(Room::unlisted)
            .filter(|one| one.is_written())
            .map(|one| {
                let pane = one.row.thread.map_or(Pane::Timeline, Pane::Thread);
                (pane, one.row.message_id.clone())
            })
            .collect();
        for (pane, id) in written {
            self.folds.stays_open(pane, &id);
        }
    }

    pub(crate) fn forming(&self, pane: Pane) -> Vec<&Forming> {
        let Some(room) = self.room.as_ref().filter(|room| self.at_newest(room, pane)) else {
            return Vec::new();
        };
        (room.unlisted())
            .filter(|one| one.row.thread == pane.root())
            .filter(|one| one.says_something())
            .collect()
    }

    fn at_newest(&self, room: &Room, pane: Pane) -> bool {
        match pane {
            Pane::Timeline => !room.landed && room.filter.is_none() && self.inline_post().is_none(),
            Pane::Thread(root) => (room.threads.get(root)).is_some_and(|thread| !thread.has_newer),
        }
    }
}

fn writers(chat: &Conversation) -> BTreeMap<u64, u64> {
    (chat.work().get().marks().iter())
        .filter(|work| work.state == ActivityState::Answering)
        .map(|work| (work.conversation, work.agent))
        .collect()
}

async fn write_on(
    host: Host,
    room: String,
    writers: BTreeMap<u64, u64>,
    held: Vec<Forming>,
) -> Result<Stamped<Vec<Forming>>, Error> {
    let (written, mut forming): (Vec<Forming>, Vec<Forming>) =
        held.into_iter().partition(Forming::is_written);
    let mut asked: BTreeMap<u64, DraftHeld> = (writers.keys())
        .map(|&conversation| {
            let nothing = DraftHeld {
                conversation,
                message: None,
                bytes: 0,
            };
            (conversation, nothing)
        })
        .collect();
    asked.extend(written.iter().map(|one| (one.conversation, one.holds())));
    if asked.is_empty() {
        return Ok(forming.into());
    }
    let drafts = harness_contract::ask::Drafts {
        held: asked.into_values().collect(),
    };
    let here = crate::place::address(&room);
    for draft in host.query(drafts).await?.iter().filter_map(Open::read) {
        let held = (written.iter()).find(|one| one.conversation == draft.conversation);
        let author = held.map(|one| one.row.author.clone()).or_else(|| {
            let agent = writers.get(&draft.conversation)?;
            Some(Principal::Account(*agent))
        });
        let stands_here = draft.place == Place::of(here.clone(), draft.place.root());
        if let Some(author) = author.filter(|_| stands_here) {
            forming.push(Forming::written(draft, author, held));
        }
    }
    let gone = (written.into_iter())
        .filter(|one| {
            !forming
                .iter()
                .any(|now| now.row.message_id == one.row.message_id)
        })
        .collect::<Vec<Forming>>();
    for one in gone {
        let posted = conversations_contract::ask::MessageById {
            message_id: one.row.message_id.clone(),
        };
        let posted = host.query(posted).await?;
        forming.extend(posted.map(|row| Forming { row, ..one }));
    }
    Ok(forming.into())
}

fn standing_words(held: &[Block], now: &[Block]) -> usize {
    let same_block = held.len() == now.len();
    match held.last().filter(|_| same_block) {
        Some(Block::Paragraph(spans)) => match conversations_contract::list_item(spans) {
            Some((_, item)) => words(&item),
            None => words(spans),
        },
        _ => 0,
    }
}

fn words(spans: &[Span]) -> usize {
    (spans.iter())
        .map(|span| span.text.split_inclusive(char::is_whitespace).count())
        .sum()
}

fn settled(text: &str) -> &str {
    if let Some(opens) = code_left_open(text) {
        let code = text[opens..].split_once('\n').map_or("", |(_, code)| code);
        return match code.trim().is_empty() {
            true => &text[..opens],
            false => text,
        };
    }
    let mut at = text.rfind('\n').map_or(0, |end| end + 1);
    while let Some((opens, closes)) = next_mark(&text[at..]) {
        match closes {
            Some(closes) => at += closes,
            None => return &text[..at + opens],
        }
    }
    text
}

fn next_mark(rest: &str) -> Option<(usize, Option<usize>)> {
    let marks = MARKS.iter().filter_map(|(opens, closes)| {
        let from = rest.find(opens)?;
        let inside = from + opens.len();
        let end = rest[inside..].find(closes);
        Some((from, end.map(|end| inside + end + closes.len())))
    });
    let link = rest.find('[').map(|from| (from, link_end(rest, from)));
    marks.chain(link).min_by_key(|(from, _)| *from)
}

fn link_end(rest: &str, from: usize) -> Option<usize> {
    let named = from + rest[from..].find(']')? + 1;
    let after = &rest[named..];
    match after.starts_with('(') {
        true => after.find(')').map(|end| named + end + 1),
        false => (!after.is_empty()).then_some(named),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mark_waits_until_it_closes_and_plain_text_never_does() {
        assert_eq!(settled("plain words so f"), "plain words so f");
        assert_eq!(settled("it is **very go"), "it is ");
        assert_eq!(
            settled("it is **very good** and"),
            "it is **very good** and"
        );
        assert_eq!(settled("run `cargo te"), "run ");
        assert_eq!(settled("ask <@2"), "ask ");
        assert_eq!(settled("see [the page](duck://duck"), "see ");
        assert_eq!(
            settled("see [the page](duck://duck/1) n"),
            "see [the page](duck://duck/1) n"
        );
        assert_eq!(settled("rows[0] is"), "rows[0] is");
        assert_eq!(settled("a **line\nand the next"), "a **line\nand the next");
        assert_eq!(settled("```\nlet a = `b"), "```\nlet a = `b");
        assert_eq!(settled("so:\n```rust"), "so:\n");
        assert_eq!(settled("so:\n```rust\n"), "so:\n");
        assert_eq!(settled("````\n```\n`b"), "````\n```\n`b");
        assert_eq!(settled("```ls```\nrun `it"), "```ls```\nrun ");
    }

    fn draft(from: u64, text: &str) -> Draft {
        Draft {
            conversation: 41,
            place: Place::of(crate::place::address("x"), None),
            message: "harness-41-toolu_p".into(),
            from,
            text: text.into(),
        }
    }

    #[test]
    fn a_draft_is_read_on_from_the_text_held_and_only_its_new_words_rise() {
        let first = Forming::written(draft(0, "Two words "), Principal::Account(8), None);
        let standing = |words_that_stood| Unlisted::Written { words_that_stood };
        assert_eq!(first.unlisted(), standing(0));
        let next = Forming::written(draft(10, "then more"), Principal::Account(8), Some(&first));
        assert_eq!(next.row.text, "Two words then more");
        assert_eq!(next.unlisted(), standing(2));
        let below = draft(19, "\n\nBelow");
        let below = Forming::written(below, Principal::Account(8), Some(&next));
        assert_eq!(below.row.blocks.len(), 2);
        assert_eq!(below.unlisted(), standing(0));
        let again = Forming::written(draft(0, "Anew"), Principal::Account(8), Some(&below));
        assert_eq!(again.row.text, "Anew");
    }
}
