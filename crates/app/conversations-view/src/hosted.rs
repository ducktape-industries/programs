//! Rows the embedder supplies (`conversations_contract::frame::ROWS`), one list by key, newest first:
//! read a page at a time as far down as the screen shows, and on a new revision read again from the
//! top until a page reaches the newest place read, each row replaced in place.
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use conversations_contract::frame::{Piece, ROWS, Row, Rows, RowsAsk};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use view::methods::{FrameAsk, FrameAsking};
use view::prelude::*;

use crate::listing::Listing;
use crate::threads_open::ListFit;
use crate::{Conversation, Pane};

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wants {
    Nothing,
    APage,
    DownTo(u64),
}

#[derive(Default)]
pub(crate) struct Hosted {
    rev: Option<u64>,
    room: Option<String>,
    list: u64,
    pub(crate) rows: Vec<Rc<Row>>,
    read: Read,
    whole_down_to: Option<u64>,
    mark: Option<u64>,
    rising: Option<u64>,
    top: Option<Option<Vec<u8>>>,
    asking: bool,
    refused: bool,
    /// Its embedder said that each row stands before the first message (`Given::rows_come_first`).
    pub(crate) come_first: bool,
    /// The room is known not to be sealed, so its rows may lie in the view's snapshot.
    is_open: bool,
}

/// What new code goes on from: the rows read so far, as one page their embedder might have answered.
#[derive(Serialize, Deserialize)]
struct ReadSoFar {
    room: String,
    #[serde(with = "view::borsh_bytes")]
    rows: Rows,
}

impl Serialize for Hosted {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let next = match &self.read {
            Read::Unread => None,
            Read::To(after) => Some(Some(after.clone())),
            Read::Ended => Some(None),
        };
        let next = next.filter(|_| self.is_open);
        let read_so_far = self.room.clone().zip(next).map(|(room, next)| ReadSoFar {
            room,
            rows: Rows {
                items: self.rows.iter().map(|row| Row::clone(row)).collect(),
                next,
                reached: self.mark,
                time: self.whole_down_to,
                ..Rows::default()
            },
        });
        read_so_far.serialize(s)
    }
}

impl<'de> Deserialize<'de> for Hosted {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let mut hosted = Hosted::default();
        if let Some(ReadSoFar { room, rows }) = Option::deserialize(d)? {
            hosted.enter(&room, true);
            hosted.landed(Asked::Down, true, Some(rows));
        }
        Ok(hosted)
    }
}

pub(crate) fn key(row: &Row) -> String {
    format!("hosted-{}", row.key)
}

pub(crate) fn said(row: &Row) -> Option<&str> {
    row.pieces.iter().find_map(|piece| match piece {
        Piece::Said(words) => Some(words.as_str()),
        _ => None,
    })
}

pub(crate) fn stands_between(
    rows_newest_first: &[Rc<Row>],
    above: Option<u64>,
    below: Option<u64>,
) -> bool {
    let newer_than = |time: Option<u64>| {
        time.map_or(0, |time| {
            rows_newest_first.partition_point(|row| row.time > time)
        })
    };
    newer_than(above) > newer_than(below)
}

impl Hosted {
    pub(crate) fn given(&mut self, rev: Option<u64>) {
        let holds_none = self.read == Read::Unread;
        if self.rev == rev && (rev.is_some() || holds_none) {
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

    /// Whether that moved the rows read or whether they may be handed on.
    fn enter(&mut self, room: &str, is_open: bool) -> bool {
        let holds_some = self.read != Read::Unread;
        let is_another = self.room.as_deref() != Some(room);
        let opens = std::mem::replace(&mut self.is_open, is_open) != is_open;
        if is_another {
            self.room = Some(room.to_owned());
            self.clear();
        }
        holds_some && (is_another || opens)
    }

    fn clear(&mut self) {
        self.list += 1;
        self.rows.clear();
        self.read = Read::Unread;
        self.whole_down_to = None;
        self.mark = None;
        self.rising = None;
        self.top = None;
        self.asking = false;
        self.refused = false;
    }

    pub(crate) fn holds(&self, room: &str, list_key: &str) -> bool {
        self.room.as_deref() == Some(room) && self.rows.iter().any(|row| key(row) == list_key)
    }

    pub(crate) fn is_newest_said(&self, row: &Row) -> bool {
        let newest = self.rows.iter().find(|row| said(row).is_some());
        newest.is_some_and(|newest| newest.key == row.key)
    }

    fn reads_on(&self) -> bool {
        self.rev.is_some() && !self.refused && self.read != Read::Ended
    }

    fn has_every_row_under_a_place_of(&self, time: Option<u64>) -> bool {
        time.is_none_or(|time| self.whole_down_to.is_some_and(|whole| whole <= time))
    }

    /// Whether a row that stands below a place of `time` may be on its way.
    pub(crate) fn may_bring_a_row_below(&self, time: Option<u64>) -> bool {
        self.reads_on() && !self.come_first && !self.has_every_row_under_a_place_of(time)
    }

    fn wants(
        &self,
        times_oldest_first: &[Option<u64>],
        first_shown_unless_at_foot: Option<usize>,
        has_older: bool,
        screenful: usize,
    ) -> Wants {
        let times = times_oldest_first;
        let read = (times.iter().rev())
            .take_while(|time| self.has_every_row_under_a_place_of(**time))
            .count();
        let unread = times.len() - read;
        let waits_for_older_messages =
            has_older && unread == 0 && !times.is_empty() && self.whole_down_to.is_some();
        let one_shown_and_one_above = 2 * screenful;
        let (held, kept) = match first_shown_unless_at_foot {
            Some(at) if at < unread => return times[at].map_or(Wants::APage, Wants::DownTo),
            Some(at) => (at - unread, screenful),
            None => (read, one_shown_and_one_above),
        };
        match waits_for_older_messages || held >= kept {
            true => Wants::Nothing,
            false => Wants::APage,
        }
    }

    fn ask(&self, limit: usize, wants: impl FnOnce() -> Wants) -> Option<(Asked, RowsAsk)> {
        if self.asking || self.refused {
            return None;
        }
        let ask = |since, after: Option<Vec<u8>>| RowsAsk {
            since,
            after,
            limit: limit as u64,
        };
        if let Some(after) = &self.top {
            return Some((Asked::Top, ask(None, after.clone())));
        }
        let after = match &self.read {
            Read::Ended => return None,
            Read::Unread => None,
            Read::To(after) => Some(after.clone()),
        };
        match wants() {
            Wants::Nothing => None,
            Wants::APage => Some((Asked::Down, ask(None, after))),
            Wants::DownTo(time) => Some((Asked::Down, ask(Some(time), after))),
        }
    }

    fn landed(&mut self, asked: Asked, current: bool, answer: Option<Rows>) {
        self.asking = false;
        let Some(answer) = answer else {
            self.refused = current;
            return;
        };
        let Rows {
            items,
            next,
            reached,
            time,
            ..
        } = answer;
        let met = reached.zip(self.mark).is_some_and(|(at, mark)| at <= mark);
        let whole_down_to = time.or(items.last().map(|row| row.time));
        self.take(asked, items);
        let read = Read::of(next);
        match (asked, read) {
            (Asked::Down, read) => {
                self.reads_down(read, whole_down_to);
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
                    self.reads_down(read, whole_down_to);
                }
            }
        }
    }

    fn reads_down(&mut self, read: Read, whole_down_to: Option<u64>) {
        self.read = read;
        self.whole_down_to = whole_down_to.or(self.whole_down_to);
    }

    fn take(&mut self, asked: Asked, items: Vec<Row>) {
        let told: Vec<Rc<Row>> = items.into_iter().map(Rc::new).collect();
        let by_key: BTreeMap<&str, &Rc<Row>> =
            told.iter().map(|row| (row.key.as_str(), row)).collect();
        let held = std::mem::take(&mut self.rows);
        let (newer, older) = match asked {
            Asked::Down => (&held, &told),
            Asked::Top => (&told, &held),
        };
        let mut placed = BTreeSet::new();
        let mut rows: Vec<Rc<Row>> = (newer.iter().chain(older))
            .filter(|row| placed.insert(row.key.as_str()))
            .map(|row| Rc::clone(by_key.get(row.key.as_str()).copied().unwrap_or(row)))
            .collect();
        rows.sort_by_key(|row| Reverse(row.time));
        self.rows = rows;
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
    pub(crate) fn enter_rows(&mut self, cx: &mut Context<Self>) {
        let is_open = self.room_unsealed();
        let Some(room) = &self.room else { return };
        if self.hosted.enter(&room.id, is_open) {
            cx.notify();
        }
    }

    /// The embedder's rows stand between the messages, so a timeline shows none of either before the
    /// first of both are read, nor before the thread it opens with. One that shows messages already
    /// goes on showing them, and one whose rows all come first is laid meanwhile (`is_laid_unseen`).
    pub(crate) fn has_yet_to_show_a_row(&self, pane: Pane) -> bool {
        if pane == Pane::Timeline && self.waits_for_its_thread() {
            return true;
        }
        let holds_no_row = pane == Pane::Timeline && self.hosted.rows.is_empty();
        if !holds_no_row {
            return false;
        }
        if self.looks_for_words() {
            return true;
        }
        if !self.hosted.reads_on() {
            return false;
        }
        let messages = self.messages(pane);
        if self.hosted.read == Read::Unread {
            let goes_on = self.timeline_drawn.borrow().listing.is_some();
            return messages.is_empty() || !(goes_on || self.lays_before_its_first_rows());
        }
        messages.is_empty() && self.has_places_for_rows(&messages) && self.nothing_beside_rows(pane)
    }

    /// Whether the timeline is laid before its embedder's rows are read, since all of them come first. Only
    /// a list that scrolls in its pane can keep a row out of sight above its others.
    pub(crate) fn lays_before_its_first_rows(&self) -> bool {
        let scrolls = self.list_fit(Pane::Timeline) == ListFit::Fill;
        self.hosted.come_first && scrolls && !self.floats
    }

    /// The timeline is laid and lies behind its placeholders still: a row over the first message would push
    /// down the words a reader began on. It moves nothing in sight, and they wait no longer for it, once the
    /// list was heard to rest past its top or older messages are known to come between.
    pub(crate) fn is_laid_unseen(&self, pane: Pane) -> bool {
        let waits = pane == Pane::Timeline
            && self.hosted.reads_on()
            && self.hosted.read == Read::Unread
            && self.lays_before_its_first_rows();
        let has_older = self.room.as_ref().is_some_and(|room| room.has_older);
        let drawn = self.timeline_drawn.borrow();
        waits && !has_older && drawn.listing.is_some() && !drawn.rested_past_its_top
    }

    pub(crate) fn nothing_beside_rows(&self, pane: Pane) -> bool {
        self.intro.is_none() && self.answering(pane).is_empty() && !crate::working::ends(self, pane)
    }

    /// Over a screen that is not its own it draws nothing before its first messages, so its embedder
    /// knows that they are there once the frame is as tall as the field.
    pub(crate) fn is_yet_to_float(&self) -> bool {
        let messages = self.room.as_ref().map(|room| &room.messages);
        let reads = matches!(messages, None | Some(Loadable::Idle | Loadable::Loading(_)));
        let shows_none =
            reads || self.has_yet_to_show_a_row(Pane::Timeline) || self.opens_first(Pane::Timeline);
        self.floats && shows_none
    }

    fn rows_wanted(&self, screenful: usize) -> Wants {
        let Some(room) = self.room.as_ref().filter(|_| self.thread_alone().is_none()) else {
            return Wants::Nothing;
        };
        let is_opening = room.messages.ready().is_none() || self.opens_first(Pane::Timeline);
        if is_opening {
            return match self.hosted.read {
                Read::Unread => Wants::APage,
                Read::To(_) | Read::Ended => Wants::Nothing,
            };
        }
        if !self.has_places_for_rows(&self.messages(Pane::Timeline)) {
            return Wants::Nothing;
        }
        let drawn = self.timeline_drawn.borrow();
        let times = (drawn.listing.as_ref()).map_or(Vec::new(), Listing::times);
        let first_shown = drawn.first_place_shown();
        (self.hosted).wants(&times, first_shown, room.has_older, screenful)
    }

    pub(crate) fn settle_rows(&mut self, cx: &mut Context<Self>) {
        let Some(rev) = self.hosted.rev else {
            return;
        };
        if self.keeps_the_rows_it_laid(Pane::Timeline, cx.touch()) {
            return;
        }
        let screenful = crate::room::screenful(cx);
        let wants = || self.rows_wanted(screenful);
        let Some((asked, ask)) = self.hosted.ask(screenful, wants) else {
            return;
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

    fn row_fold(&self, row: &str) -> String {
        format!("{}/hosted-{row}", self.room_id())
    }

    pub(crate) fn toggle_row(&mut self, row: &str, cx: &mut Context<Self>) -> bool {
        self.toggle_opened(&self.row_fold(row), cx)
    }

    pub(crate) fn is_row_open(&self, row: &str) -> bool {
        self.opened(&self.row_fold(row))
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
            ..Rows::default()
        })
    }

    fn keys(hosted: &Hosted) -> Vec<&str> {
        hosted.rows.iter().map(|row| row.key.as_str()).collect()
    }

    fn asks(hosted: &Hosted, wants: Wants) -> Option<(Asked, Option<u64>, Option<Vec<u8>>)> {
        let asked = hosted.ask(20, || wants);
        asked.map(|(asked, ask)| (asked, ask.since, ask.after))
    }

    #[test]
    fn rows_are_read_as_far_down_as_is_wanted_newest_first_by_key_and_end_with_the_pages() {
        let mut hosted = Hosted::default();
        hosted.given(Some(1));
        hosted.enter("room", true);
        assert_eq!(asks(&hosted, Wants::Nothing), None);
        assert_eq!(asks(&hosted, Wants::APage), Some((Asked::Down, None, None)));
        hosted.landed(
            Asked::Down,
            true,
            page(vec![row("b", 5), row("a", 3)], Some(1)),
        );
        assert_eq!(asks(&hosted, Wants::Nothing), None);
        assert_eq!(
            asks(&hosted, Wants::DownTo(2)),
            Some((Asked::Down, Some(2), Some(vec![1])))
        );
        hosted.landed(
            Asked::Down,
            true,
            page(vec![row("b", 6), row("c", 1)], None),
        );
        assert_eq!(keys(&hosted), ["b", "a", "c"]);
        assert_eq!(
            asks(&hosted, Wants::APage),
            None,
            "the last page read, nothing more is asked"
        );
    }

    #[test]
    fn rows_are_wanted_a_screenful_above_the_first_place_shown_and_no_further() {
        let mut hosted = Hosted::default();
        hosted.given(Some(1));
        let whole_down_to = |time| {
            Some(Rows {
                next: Some(vec![1]),
                time: Some(time),
                ..Rows::default()
            })
        };
        let times: Vec<Option<u64>> = (0..100u64).map(Some).collect();
        let wants = |hosted: &Hosted, first_shown, has_older| {
            hosted.wants(&times, first_shown, has_older, 10)
        };
        assert_eq!(wants(&hosted, None, true), Wants::APage, "nothing is read");
        hosted.landed(Asked::Down, true, whole_down_to(85));
        assert_eq!(
            wants(&hosted, None, false),
            Wants::APage,
            "a page of no rows still says how far it read"
        );
        hosted.landed(Asked::Down, true, whole_down_to(80));
        assert_eq!(wants(&hosted, None, false), Wants::Nothing);
        assert_eq!(wants(&hosted, Some(90), false), Wants::Nothing);
        assert_eq!(wants(&hosted, Some(89), false), Wants::APage);
        assert_eq!(
            wants(&hosted, Some(30), false),
            Wants::DownTo(30),
            "a place far down is reached in one ask"
        );
        hosted.landed(Asked::Down, true, whole_down_to(0));
        assert_eq!(wants(&hosted, Some(0), false), Wants::APage);
        assert_eq!(
            wants(&hosted, Some(0), true),
            Wants::Nothing,
            "older messages are read before older rows"
        );
    }

    #[test]
    fn a_new_revision_reads_from_the_top_until_a_page_reaches_the_newest_place_read() {
        let mut hosted = Hosted::default();
        hosted.given(Some(1));
        hosted.enter("room", true);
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
        let top = |after| Some((Asked::Top, None, after));
        assert_eq!(asks(&hosted, Wants::APage), top(None));
        hosted.landed(Asked::Top, true, page(vec![row("c", 9)], Some(12)));
        assert_eq!(
            asks(&hosted, Wants::Nothing),
            top(Some(vec![12])),
            "rows held as they are say nothing of where the page stands"
        );
        hosted.landed(Asked::Top, true, page(Vec::new(), Some(9)));
        assert_eq!(asks(&hosted, Wants::Nothing), top(Some(vec![9])));
        let grown = Row {
            pieces: vec![Piece::Text("2 posts".into())],
            ..row("c", 9)
        };
        let met = page(vec![row("d", 9), grown.clone()], Some(7));
        hosted.landed(Asked::Top, true, met);
        assert_eq!(
            asks(&hosted, Wants::APage),
            Some((Asked::Down, None, Some(vec![7]))),
            "the top reached the newest place read, and the read below goes on where it was"
        );
        assert_eq!(
            keys(&hosted),
            ["d", "c", "b"],
            "a row of the top stands before one of its time"
        );
        assert_eq!(*hosted.rows[1], grown, "each row replaced in place");
        hosted.given(Some(3));
        hosted.landed(Asked::Top, true, page(vec![row("e", 11)], Some(13)));
        assert_eq!(
            asks(&hosted, Wants::Nothing),
            top(Some(vec![13])),
            "the last top read moved the newest place read up to its first page"
        );
        hosted.landed(Asked::Top, true, page(Vec::new(), Some(12)));
        assert_eq!(asks(&hosted, Wants::Nothing), None);
    }

    #[test]
    fn a_top_read_for_an_older_revision_lands_its_rows_and_the_newer_one_reads_again() {
        let mut hosted = Hosted::default();
        hosted.given(Some(1));
        hosted.enter("room", true);
        hosted.landed(Asked::Down, true, page(vec![row("a", 1)], None));
        hosted.given(Some(2));
        hosted.given(Some(3));
        hosted.landed(Asked::Top, false, page(vec![row("b", 2)], None));
        assert_eq!(keys(&hosted), ["b", "a"]);
        assert_eq!(
            asks(&hosted, Wants::Nothing),
            Some((Asked::Top, None, None))
        );
    }

    #[test]
    fn a_refusal_stops_the_asking_until_the_next_revision() {
        let mut hosted = Hosted::default();
        hosted.given(Some(1));
        hosted.enter("room", true);
        hosted.landed(Asked::Down, true, page(vec![row("a", 4)], Some(1)));
        hosted.landed(Asked::Down, true, None);
        assert_eq!(asks(&hosted, Wants::APage), None);
        assert_eq!(keys(&hosted), ["a"], "the rows read stay");
        hosted.given(Some(2));
        assert_eq!(asks(&hosted, Wants::APage), Some((Asked::Top, None, None)));
    }

    #[test]
    fn another_room_or_no_rows_given_reads_from_nothing() {
        let mut hosted = Hosted::default();
        hosted.given(Some(1));
        hosted.enter("room", true);
        hosted.landed(Asked::Down, true, page(vec![row("a", 4)], Some(1)));
        assert!(hosted.holds("room", "hosted-a"));
        assert!(!hosted.holds("other", "hosted-a"));
        hosted.enter("other", true);
        assert!(
            hosted.rows.is_empty(),
            "rows are the room's they were read for"
        );
        assert_eq!(asks(&hosted, Wants::APage), Some((Asked::Down, None, None)));
        hosted.landed(Asked::Down, true, page(vec![row("b", 4)], None));
        hosted.given(None);
        assert!(hosted.rows.is_empty(), "no rows, none drawn");
    }

    #[test]
    fn new_code_goes_on_from_the_rows_read_unless_their_room_may_be_sealed() {
        let mut hosted = Hosted::default();
        hosted.given(Some(1));
        hosted.enter("room", true);
        let read = Rows {
            time: Some(3),
            said_to: vec![(4, 7)],
            told_by: Some(21),
            ..page(vec![row("b", 5), row("a", 4)], Some(1)).expect("a page")
        };
        hosted.landed(Asked::Down, true, Some(read));
        let taken_over = |hosted: &Hosted| -> Hosted {
            view::wire::decode(&view::wire::encode(hosted)).expect("new code reads it")
        };
        let mut new = taken_over(&hosted);
        assert_eq!(keys(&new), ["b", "a"]);
        assert!(
            !new.enter("room", true),
            "it is the room they were read for"
        );
        new.given(Some(1));
        assert_eq!(
            asks(&new, Wants::Nothing),
            Some((Asked::Top, None, None)),
            "what moved meanwhile is read over them"
        );
        new.landed(Asked::Top, true, page(vec![row("b", 5)], Some(1)));
        assert_eq!(
            asks(&new, Wants::APage),
            Some((Asked::Down, None, Some(vec![1]))),
            "and the read below goes on where it was"
        );
        let mut without = taken_over(&hosted);
        without.given(None);
        assert!(without.rows.is_empty(), "an embedder that gives none now");
        hosted.enter("room", false);
        assert!(taken_over(&hosted).rows.is_empty());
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
}
