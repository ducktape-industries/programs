//! Rows the embedder supplies (`conversations::frame::ROWS`): asked a page at a time, newest first,
//! down to the time of the oldest root message held, kept by key newest first, and the ones a
//! message's place in the timeline takes.
use std::collections::BTreeSet;

use conversations::frame::{Piece, ROWS, Row, Rows, RowsAsk};
use view::methods::{FrameAsk, FrameAsking};
use view::prelude::*;

use crate::Conversation;

const PAGE: u64 = 20;

#[derive(Default)]
pub(crate) struct Hosted {
    rev: Option<u64>,
    pub(crate) rows: Vec<Row>,
    next: Option<Vec<u8>>,
    ended: bool,
    asking: bool,
    pub(crate) unfolded: BTreeSet<String>,
}

impl Hosted {
    pub(crate) fn given(&mut self, rev: Option<u64>) {
        if self.rev != rev {
            *self = Hosted {
                rev,
                unfolded: std::mem::take(&mut self.unfolded),
                ..Hosted::default()
            };
        }
    }

    fn covers(&self, since: Option<u64>) -> bool {
        let older = |since: u64| self.rows.last().is_some_and(|row| row.time < since);
        self.ended || since.is_some_and(older)
    }

    fn landed(&mut self, rows: Rows) {
        for row in rows.items {
            self.rows.retain(|held| held.key != row.key);
            self.rows.push(row);
        }
        self.rows.sort_by_key(|row| std::cmp::Reverse(row.time));
        self.ended = rows.next.is_none();
        self.next = rows.next;
    }

    pub(crate) fn between(&self, newer_than: Option<u64>, up_to: Option<u64>) -> Vec<&Row> {
        let after = |row: &&Row| newer_than.is_none_or(|time| row.time > time);
        let before = |row: &&Row| up_to.is_none_or(|time| row.time <= time);
        let mut rows: Vec<&Row> = self.rows.iter().filter(after).filter(before).collect();
        rows.reverse();
        rows
    }

    pub(crate) fn links(&self) -> impl Iterator<Item = &str> {
        let lines = self
            .rows
            .iter()
            .flat_map(|row| std::iter::once(&row.pieces).chain(&row.details));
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
        let waits = self.hosted.asking || self.hosted.covers(since);
        if waits {
            return;
        }
        let ask = RowsAsk {
            since,
            after: self.hosted.next.clone(),
            limit: PAGE,
        };
        let asking = FrameAsking {
            kind: ROWS.to_owned(),
            body: conversations::frame::encode(&ask),
        };
        self.hosted.asking = true;
        let asked = cx.host().ask::<FrameAsk>(asking);
        cx.land(asked, move |chat, answered, cx| {
            chat.rows_landed(rev, answered.ok(), cx)
        })
        .detach();
    }

    fn rows_landed(&mut self, rev: u64, answered: Option<Vec<u8>>, cx: &mut Context<Self>) {
        if self.hosted.rev != Some(rev) {
            return;
        }
        self.hosted.asking = false;
        let rows = answered.and_then(|body| conversations::frame::decode::<Rows>(&body));
        match rows {
            Some(rows) => self.hosted.landed(rows),
            None => self.hosted.ended = true,
        }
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

    #[test]
    fn rows_are_kept_newest_first_by_key_and_a_page_ending_ends_the_asking() {
        let mut hosted = Hosted::default();
        hosted.given(Some(1));
        hosted.landed(Rows {
            items: vec![row("b", 5), row("a", 3)],
            next: Some(vec![1]),
        });
        assert!(
            !hosted.covers(Some(3)),
            "a row at the oldest message's time may have older peers"
        );
        assert!(hosted.covers(Some(4)));
        hosted.landed(Rows {
            items: vec![row("b", 6), row("c", 1)],
            next: None,
        });
        let keys: Vec<&str> = hosted.rows.iter().map(|row| row.key.as_str()).collect();
        assert_eq!(keys, ["b", "a", "c"]);
        assert!(hosted.covers(None));
        hosted.given(Some(2));
        assert!(
            hosted.rows.is_empty(),
            "a new revision reads its rows again"
        );
    }

    #[test]
    fn the_links_its_rows_hold_are_the_ones_it_names_for_labels() {
        let link = |href: &str| Piece::Link {
            text: href.into(),
            href: href.into(),
        };
        let mut hosted = Hosted::default();
        hosted.landed(Rows {
            items: vec![Row {
                pieces: vec![Piece::Text("x".into()), link("duck://a")],
                details: vec![vec![link("duck://b")]],
                ..row("a", 1)
            }],
            next: None,
        });
        let links: Vec<&str> = hosted.links().collect();
        assert_eq!(links, ["duck://a", "duck://b"]);
    }

    #[test]
    fn a_place_takes_the_rows_after_the_message_before_it_oldest_first() {
        let mut hosted = Hosted::default();
        hosted.landed(Rows {
            items: vec![row("d", 9), row("c", 5), row("b", 4), row("a", 1)],
            next: None,
        });
        let keys = |rows: Vec<&Row>| rows.iter().map(|row| row.key.clone()).collect::<Vec<_>>();
        assert_eq!(keys(hosted.between(None, Some(4))), ["a", "b"]);
        assert_eq!(keys(hosted.between(Some(4), Some(8))), ["c"]);
        assert_eq!(keys(hosted.between(Some(8), None)), ["d"]);
    }
}
