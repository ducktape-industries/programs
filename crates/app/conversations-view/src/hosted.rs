//! Rows the embedder supplies (`conversations_contract::frame::ROWS`), one list by key, newest first: read
//! a page at a time down to the time of the oldest root message held, and on a new revision read
//! again from the top until a page reaches the newest place read, each row replaced in place.
use std::cmp::Reverse;
use std::collections::BTreeSet;

use conversations_contract::frame::{Piece, ROWS, Row, Rows, RowsAsk};
use view::methods::{FrameAsk, FrameAsking};
use view::prelude::*;

use crate::Conversation;

const PAGE: u64 = 20;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Read {
    #[default]
    Unread,
    To(Vec<u8>),
    Ended,
}

impl Read {
    fn of(next: Option<Vec<u8>>) -> Read {
        next.map_or(Read::Ended, Read::To)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asked {
    Down,
    Top,
}

#[derive(Default)]
pub(crate) struct Hosted {
    rev: Option<u64>,
    room: Option<String>,
    list: u64,
    pub(crate) rows: Vec<Row>,
    read: Read,
    mark: Option<u64>,
    rising: Option<u64>,
    top: Option<Option<Vec<u8>>>,
    asking: bool,
    refused: bool,
    pub(crate) unfolded: BTreeSet<String>,
}

impl Hosted {
    pub(crate) fn given(&mut self, rev: Option<u64>) {
        if self.rev == rev {
            return;
        }
        self.rev = rev;
        self.refused = false;
        match rev {
            None => self.clear(),
            Some(_) if self.asking || self.read != Read::Unread => self.top = Some(None),
            Some(_) => {}
        }
    }

    fn enter(&mut self, room: &str) {
        if self.room.as_deref() != Some(room) {
            self.room = Some(room.to_owned());
            self.clear();
        }
    }

    fn clear(&mut self) {
        self.list += 1;
        self.rows.clear();
        self.read = Read::Unread;
        self.mark = None;
        self.rising = None;
        self.top = None;
        self.asking = false;
    }

    fn ask(&self, since: Option<u64>) -> Option<(Asked, Option<Vec<u8>>)> {
        if self.asking || self.refused {
            return None;
        }
        if let Some(after) = &self.top {
            return Some((Asked::Top, after.clone()));
        }
        let older = |since: u64| self.rows.last().is_some_and(|row| row.time < since);
        match &self.read {
            Read::Ended => None,
            _ if since.is_some_and(older) => None,
            Read::Unread => Some((Asked::Down, None)),
            Read::To(after) => Some((Asked::Down, Some(after.clone()))),
        }
    }

    fn landed(&mut self, asked: Asked, current: bool, answer: Option<Rows>) {
        self.asking = false;
        let Some(answer) = answer else {
            self.refused = current;
            return;
        };
        let reached = answer.reached;
        let met = reached.zip(self.mark).is_some_and(|(at, mark)| at <= mark);
        for row in answer.items {
            match self.rows.iter_mut().find(|held| held.key == row.key) {
                Some(held) => *held = row,
                None => self.rows.push(row),
            }
        }
        self.rows.sort_by_key(|row| Reverse(row.time));
        let read = Read::of(answer.next);
        match (asked, read) {
            (Asked::Down, read) => {
                self.read = read;
                self.mark = self.mark.max(reached);
            }
            (Asked::Top, _) if !current => {}
            (Asked::Top, Read::To(after)) if !met && self.read != Read::Unread => {
                self.rising = self.rising.max(reached);
                self.top = Some(Some(after));
            }
            (Asked::Top, read) => {
                self.top = None;
                self.mark = self.mark.max(self.rising.take().max(reached));
                if read == Read::Ended || self.read == Read::Unread {
                    self.read = read;
                }
            }
        }
    }

    pub(crate) fn between(&self, newer_than: Option<u64>, up_to: Option<u64>) -> Vec<&Row> {
        let after = |row: &&Row| newer_than.is_none_or(|time| row.time > time);
        let before = |row: &&Row| up_to.is_none_or(|time| row.time <= time);
        let mut rows: Vec<&Row> = self.rows.iter().filter(after).filter(before).collect();
        rows.reverse();
        rows
    }

    pub(crate) fn links(&self) -> impl Iterator<Item = &str> {
        let lines =
            (self.rows.iter()).flat_map(|row| std::iter::once(&row.pieces).chain(&row.details));
        lines.flatten().filter_map(|piece| match piece {
            Piece::Link { href, .. } => Some(href.as_str()),
            _ => None,
        })
    }
}

impl Conversation {
    pub(crate) fn settle_rows(&mut self, cx: &mut Context<Self>) {
        let Some(rev) = self.hosted.rev else {
            return;
        };
        let Some(room) = self.room.as_ref() else {
            return;
        };
        let Some(held) = room.messages.ready() else {
            return;
        };
        let since = (held.iter())
            .filter(|row| row.thread.is_none())
            .map(|row| row.time)
            .min();
        let room = room.id.clone();
        self.hosted.enter(&room);
        let Some((asked, after)) = self.hosted.ask(since) else {
            return;
        };
        let ask = RowsAsk {
            since,
            after,
            limit: PAGE,
        };
        let asking = FrameAsking {
            kind: ROWS.to_owned(),
            body: conversations_contract::frame::encode(&ask),
        };
        self.hosted.asking = true;
        let list = self.hosted.list;
        let answer = cx.host().ask::<FrameAsk>(asking);
        cx.land(answer, move |chat, answered, cx| {
            chat.rows_landed(list, rev, asked, answered.ok(), cx)
        })
        .detach();
    }

    fn rows_landed(
        &mut self,
        list: u64,
        rev: u64,
        asked: Asked,
        answered: Option<Vec<u8>>,
        cx: &mut Context<Self>,
    ) {
        if self.hosted.list != list {
            return;
        }
        let rows = answered.and_then(|body| conversations_contract::frame::decode::<Rows>(&body));
        let current = self.hosted.rev == Some(rev);
        self.hosted.landed(asked, current, rows);
        cx.notify();
    }

    pub(crate) fn toggle_row(&mut self, key: &str, cx: &mut Context<Self>) {
        if !self.hosted.unfolded.remove(key) {
            self.hosted.unfolded.insert(key.to_owned());
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(key: &str, time: u64) -> Row {
        Row {
            key: key.into(),
            time,
            ..Row::default()
        }
    }

    fn page(rows: Vec<Row>, next: Option<u8>) -> Option<Rows> {
        Some(Rows {
            items: rows,
            next: next.map(|next| vec![next]),
            reached: next.map(u64::from),
        })
    }

    fn keys(hosted: &Hosted) -> Vec<&str> {
        hosted.rows.iter().map(|row| row.key.as_str()).collect()
    }

    #[test]
    fn rows_are_read_down_to_the_oldest_message_kept_newest_first_by_key_and_end_with_the_pages() {
        let mut hosted = Hosted::default();
        hosted.given(Some(1));
        hosted.enter("room");
        assert_eq!(hosted.ask(Some(3)), Some((Asked::Down, None)));
        hosted.landed(
            Asked::Down,
            true,
            page(vec![row("b", 5), row("a", 3)], Some(1)),
        );
        assert_eq!(
            hosted.ask(Some(3)),
            Some((Asked::Down, Some(vec![1]))),
            "a row at the oldest message's time may have older peers"
        );
        assert_eq!(hosted.ask(Some(4)), None);
        hosted.landed(
            Asked::Down,
            true,
            page(vec![row("b", 6), row("c", 1)], None),
        );
        assert_eq!(keys(&hosted), ["b", "a", "c"]);
        assert_eq!(
            hosted.ask(None),
            None,
            "the last page read, nothing more is asked"
        );
    }

    #[test]
    fn a_new_revision_reads_from_the_top_until_a_page_reaches_the_newest_place_read() {
        let mut hosted = Hosted::default();
        hosted.given(Some(1));
        hosted.enter("room");
        hosted.landed(
            Asked::Down,
            true,
            page(vec![row("c", 9), row("b", 5)], Some(7)),
        );
        hosted.given(Some(2));
        assert_eq!(
            keys(&hosted),
            ["c", "b"],
            "nothing goes while the top is read"
        );
        assert_eq!(hosted.ask(Some(2)), Some((Asked::Top, None)));
        hosted.landed(Asked::Top, true, page(vec![row("c", 9)], Some(12)));
        assert_eq!(
            hosted.ask(Some(2)),
            Some((Asked::Top, Some(vec![12]))),
            "rows held as they are say nothing of where the page stands"
        );
        hosted.landed(Asked::Top, true, page(Vec::new(), Some(9)));
        assert_eq!(hosted.ask(Some(2)), Some((Asked::Top, Some(vec![9]))));
        let grown = Row {
            pieces: vec![Piece::Text("2 posts".into())],
            ..row("c", 9)
        };
        let met = page(vec![row("d", 10), grown.clone()], Some(7));
        hosted.landed(Asked::Top, true, met);
        assert_eq!(
            hosted.ask(Some(2)),
            Some((Asked::Down, Some(vec![7]))),
            "the top reached the newest place read, and the read below goes on where it was"
        );
        assert_eq!(keys(&hosted), ["d", "c", "b"]);
        assert_eq!(hosted.rows[1], grown, "each row replaced in place");
        hosted.given(Some(3));
        hosted.landed(Asked::Top, true, page(vec![row("e", 11)], Some(13)));
        assert_eq!(
            hosted.ask(Some(2)),
            Some((Asked::Top, Some(vec![13]))),
            "the last top read moved the newest place read up to its first page"
        );
        hosted.landed(Asked::Top, true, page(Vec::new(), Some(12)));
        assert_eq!(hosted.ask(Some(2)), Some((Asked::Down, Some(vec![7]))));
    }

    #[test]
    fn a_top_read_for_an_older_revision_lands_its_rows_and_the_newer_one_reads_again() {
        let mut hosted = Hosted::default();
        hosted.given(Some(1));
        hosted.enter("room");
        hosted.landed(Asked::Down, true, page(vec![row("a", 1)], None));
        hosted.given(Some(2));
        hosted.given(Some(3));
        hosted.landed(Asked::Top, false, page(vec![row("b", 2)], None));
        assert_eq!(keys(&hosted), ["b", "a"]);
        assert_eq!(hosted.ask(None), Some((Asked::Top, None)));
    }

    #[test]
    fn a_refusal_stops_the_asking_until_the_next_revision() {
        let mut hosted = Hosted::default();
        hosted.given(Some(1));
        hosted.enter("room");
        hosted.landed(Asked::Down, true, page(vec![row("a", 4)], Some(1)));
        hosted.landed(Asked::Down, true, None);
        assert_eq!(hosted.ask(Some(9)), None);
        assert_eq!(keys(&hosted), ["a"], "the rows read stay");
        hosted.given(Some(2));
        assert_eq!(hosted.ask(Some(9)), Some((Asked::Top, None)));
    }

    #[test]
    fn another_room_or_no_rows_given_reads_from_nothing() {
        let mut hosted = Hosted::default();
        hosted.given(Some(1));
        hosted.enter("room");
        hosted.landed(Asked::Down, true, page(vec![row("a", 4)], Some(1)));
        hosted.enter("other");
        assert!(
            hosted.rows.is_empty(),
            "rows are the room's they were read for"
        );
        assert_eq!(hosted.ask(None), Some((Asked::Down, None)));
        hosted.landed(Asked::Down, true, page(vec![row("b", 4)], None));
        hosted.given(None);
        assert!(hosted.between(None, None).is_empty(), "no rows, none drawn");
    }

    #[test]
    fn the_links_its_rows_hold_are_the_ones_it_names_for_labels() {
        let link = |href: &str| Piece::Link {
            text: href.into(),
            href: href.into(),
        };
        let mut hosted = Hosted::default();
        let held = Row {
            pieces: vec![Piece::Text("x".into()), link("duck://a")],
            details: vec![vec![link("duck://b")]],
            ..row("a", 1)
        };
        hosted.landed(Asked::Down, true, page(vec![held], None));
        let links: Vec<&str> = hosted.links().collect();
        assert_eq!(links, ["duck://a", "duck://b"]);
    }

    #[test]
    fn a_place_takes_the_rows_after_the_message_before_it_oldest_first() {
        let mut hosted = Hosted::default();
        let rows = vec![row("d", 9), row("c", 5), row("b", 4), row("a", 1)];
        hosted.landed(Asked::Down, true, page(rows, None));
        let keys = |rows: Vec<&Row>| rows.iter().map(|row| row.key.clone()).collect::<Vec<_>>();
        assert_eq!(keys(hosted.between(None, Some(4))), ["a", "b"]);
        assert_eq!(keys(hosted.between(Some(4), Some(8))), ["c"]);
        assert_eq!(keys(hosted.between(Some(8), None)), ["d"]);
    }
}
