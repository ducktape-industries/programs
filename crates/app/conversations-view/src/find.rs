//! Find in the open room on the view SDK's find (Cmd/Ctrl+F): each message a match is a place,
//! newest first, and past the oldest loaded one the room's older matches come a page at a time
//! from conversations' `text_search`, each landed on as a link lands.
use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::ops::Range;

use conversations_contract::{Block, MsgRow, every_block, plain_text};
use view::find::{Find, Step};
use view::prelude::*;
use view::{ElementId, HighlightStyle, UnderlineStyle, Window};

use crate::Conversation;
use crate::composer::Target;
use crate::message::ChatMessage;
use crate::queries::text_hits;
use crate::state::{Pane, RowStamps};

pub(crate) const FIELD: &str = "chat-find";

/// The find over the open room: the SDK's find over messages by seq, each message it has found in
/// this search with its text, the rows it was laid from, and the room's search past them.
#[derive(Default)]
pub(crate) struct RoomFind {
    pub(crate) find: Find<u64>,
    met: BTreeMap<u64, String>,
    laid: Vec<(Pane, RowStamps)>,
    next_page: Option<Vec<u8>>,
    no_older_page: bool,
    asking: Option<view::Task<()>>,
    refusal: Option<String>,
}

/// The words a message's lines mark, and how.
#[derive(Default)]
pub(crate) struct Found {
    terms: Vec<String>,
    mark: HighlightStyle,
}

impl Found {
    pub(crate) fn of(chat: &Conversation, message: &ChatMessage, theme: &Theme) -> Self {
        match message.deleted {
            true => Self::default(),
            false => Self::at(chat, message.seq, theme),
        }
    }

    pub(crate) fn at(chat: &Conversation, seq: u64, theme: &Theme) -> Self {
        let holds_every = chat.find_holds(seq);
        let current = seq > 0 && chat.find_current() == Some(seq);
        let underline = UnderlineStyle {
            thickness: px(1.),
            color: Some(theme.warning),
            wavy: false,
        };
        Self {
            terms: match holds_every {
                true => chat.find_terms().to_vec(),
                false => Vec::new(),
            },
            mark: HighlightStyle {
                background_color: Some(theme.warning_soft),
                underline: current.then_some(underline),
                ..HighlightStyle::default()
            },
        }
    }

    pub(crate) fn marks(
        &self,
        text: &str,
        runs: Vec<(Range<usize>, HighlightStyle)>,
    ) -> Vec<(Range<usize>, HighlightStyle)> {
        let found = ::words::found_ranges(text, &self.terms);
        if found.is_empty() {
            return runs;
        }
        if runs.is_empty() {
            return found.into_iter().map(|range| (range, self.mark)).collect();
        }
        let mut marked = Vec::new();
        for (range, style) in runs {
            let mut at = range.start;
            let inside = found
                .iter()
                .filter(|hit| hit.start < range.end && hit.end > range.start);
            for hit in inside {
                let (start, end) = (hit.start.max(at), hit.end.min(range.end));
                if at < start {
                    marked.push((at..start, style));
                }
                let mark = HighlightStyle {
                    background_color: self.mark.background_color,
                    underline: self.mark.underline.or(style.underline),
                    ..style
                };
                marked.push((start..end, mark));
                at = end;
            }
            if at < range.end {
                marked.push((at..range.end, style));
            }
        }
        marked
    }

    pub(crate) fn mark_over(&self, text: &str, range: &Range<usize>) -> Option<HighlightStyle> {
        let found = ::words::found_ranges(text, &self.terms);
        let is_hit = (found.iter()).any(|hit| hit.start < range.end && hit.end > range.start);
        is_hit.then_some(self.mark)
    }
}

/// A voice reads as its words in the text conversations answers a message with.
fn text_of(row: &MsgRow) -> String {
    let attaches = every_block(&row.blocks).any(|block| matches!(block, Block::Attachment(_)));
    match attaches {
        true => row.text.clone(),
        false => plain_text(&row.blocks),
    }
}

impl Conversation {
    pub(crate) fn find_terms(&self) -> &[String] {
        self.find.as_ref().map_or(&[], |room| room.find.terms())
    }

    pub(crate) fn find_current(&self) -> Option<u64> {
        let (seq, _) = self.find.as_ref()?.find.landed()?;
        Some(*seq)
    }

    pub(crate) fn find_holds(&self, seq: u64) -> bool {
        (self.find.as_ref()).is_some_and(|room| room.find.holds(&seq))
    }

    pub(crate) fn find_open(&mut self, window: &mut Window) {
        self.find.get_or_insert_with(RoomFind::default);
        window.focus(ElementId::Name(FIELD.into()));
    }

    pub(crate) fn find_close(&mut self, window: &mut Window) {
        self.find = None;
        let Some(room) = &self.room else {
            return;
        };
        let target = Target::Post {
            channel: room.id.clone(),
            thread: None,
        };
        crate::composer::focus(window, &target.key());
    }

    pub(crate) fn find_changed(&mut self, cx: &mut Context<Self>) {
        let Some(room) = self.find.as_mut() else {
            return;
        };
        if !room.find.retyped() {
            return;
        }
        *room = RoomFind {
            find: std::mem::take(&mut room.find),
            ..RoomFind::default()
        };
        self.find_lay();
        let found = (self.find.as_ref()).is_some_and(|room| room.find.count() > 0);
        if found {
            self.find_step(true, cx);
        }
    }

    pub(crate) fn find_fresh(&mut self) {
        let Some(room) = &self.find else {
            return;
        };
        let stamps = self.find_stamps();
        if !room.find.terms().is_empty() && room.laid != stamps {
            self.find_lay();
        }
    }

    fn find_stamps(&self) -> Vec<(Pane, RowStamps)> {
        (self.panes().into_iter())
            .map(|pane| (pane, self.row_stamps(pane)))
            .collect()
    }

    fn find_lay(&mut self) {
        let stamps = self.find_stamps();
        let mut loaded = BTreeMap::new();
        for pane in self.panes() {
            for row in self.shown(pane).rows() {
                if (row.seq > 0) & !row.deleted {
                    loaded.entry(row.seq).or_insert_with(|| text_of(row));
                }
            }
        }
        let Some(room) = self.find.as_mut() else {
            return;
        };
        for (seq, text) in loaded {
            let holds = !room.find.spans(&text).is_empty();
            match holds {
                true => room.met.insert(seq, text),
                false => room.met.remove(&seq),
            };
        }
        let places: BTreeMap<Reverse<u64>, Vec<Range<usize>>> = (room.met.iter())
            .map(|(&seq, text)| (Reverse(seq), std::iter::once(0..text.len()).collect()))
            .collect();
        room.find
            .lay(places.into_iter().map(|(Reverse(seq), spans)| (seq, spans)));
        room.find.set_more(!room.no_older_page);
        room.laid = stamps;
    }

    pub(crate) fn find_step(&mut self, older: bool, cx: &mut Context<Self>) {
        self.find_fresh();
        let Some(room) = self.find.as_mut() else {
            return;
        };
        match room.find.step(older) {
            Step::Landed(seq) => self.find_land(seq, cx),
            Step::Further => self.find_further(cx),
            Step::Stayed => {}
        }
    }

    fn find_further(&mut self, cx: &mut Context<Self>) {
        let (viewer, screenful) = (self.viewer(), crate::room::screenful(cx));
        let Some(room) = self.room.as_ref().map(|room| room.id.clone()) else {
            return;
        };
        let Some(find) = self.find.as_mut() else {
            return;
        };
        if find.asking.is_some() {
            return;
        }
        let text = find.find.terms().join(" ");
        let asked = text_hits(
            cx.host(),
            text,
            room,
            viewer,
            find.next_page.clone(),
            screenful,
        );
        find.refusal = None;
        find.asking = Some(cx.land(asked, |chat, result, cx| {
            cx.notify();
            let Some(find) = chat.find.as_mut() else {
                return;
            };
            find.asking = None;
            match result {
                Ok((rows, next)) => {
                    find.no_older_page = next.is_none();
                    find.next_page = next;
                    let hits = rows.iter().filter(|row| !row.deleted);
                    find.met.extend(hits.map(|row| (row.seq, text_of(row))));
                    chat.find_lay();
                    chat.find_step(true, cx);
                }
                Err(refusal) => find.refusal = Some(design::sentence(&refusal)),
            }
        }));
    }

    fn find_land(&mut self, seq: u64, cx: &mut Context<Self>) {
        for pane in self.panes() {
            let id = (self.shown(pane).row(seq)).map(|row| row.message_id.clone());
            let Some(id) = id else {
                continue;
            };
            self.reveal(pane, seq);
            let key = id.clone();
            self.set_cursor(pane, crate::state::Cursor::on(id));
            self.drawn(pane).borrow_mut().aim = Some(crate::Aim::Row(key));
            return;
        }
        if let Some(room) = self.room.as_ref().map(|room| room.id.clone()) {
            self.open_at(room, seq, cx);
        }
    }

    pub(crate) fn find_said(&self) -> Option<(String, bool)> {
        let room = self.find.as_ref()?;
        if room.find.terms().is_empty() {
            return None;
        }
        if let Some(refusal) = &room.refusal {
            return Some((
                says!(
                    format!("Couldn’t search further: {refusal}"),
                    format!("검색을 계속할 수 없습니다: {refusal}")
                ),
                false,
            ));
        }
        if room.asking.is_some() {
            return Some((says!("Searching", "찾는 중").to_owned(), true));
        }
        room.find.said().map(|said| (said, false))
    }
}
