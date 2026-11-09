//! Stickers: what a sticker message draws, and the picker's recent stickers and installed sets as
//! one list, a set read when its rows are drawn or its tab chosen; a sticker sends as its document.
use crate::{Telegram, auth::decode, rpc::Rpc};
use grammers_tl_types::{self as tl, Serializable};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use view::prelude::*;
use view::{ListOffset, ListScrollEvent};

#[derive(Clone)]
pub(crate) struct Sticker {
    pub(crate) id: i64,
    pub(crate) access_hash: i64,
    pub(crate) file_reference: Vec<u8>,
    pub(crate) webp: bool,
    pub(crate) thumb: Option<String>,
    pub(crate) alt: String,
}

impl Sticker {
    pub(crate) fn whole(&self) -> Option<&str> {
        match self.webp {
            true => Some(""),
            false => self.thumb.as_deref(),
        }
    }

    pub(crate) fn small(&self) -> Option<&str> {
        self.thumb.as_deref().or(self.webp.then_some(""))
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(crate) enum Tab {
    #[default]
    Recent,
    Set(i64),
}

#[derive(Clone)]
pub(crate) struct Set {
    pub(crate) id: i64,
    pub(crate) access_hash: i64,
    pub(crate) title: String,
}

/// One row of the picker's list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Row {
    /// A section's name.
    Heading(Tab),
    /// A section still being read.
    Reading(Tab),
    /// The section's stickers on its nth row.
    Stickers(Tab, usize),
}

impl Row {
    fn tab(self) -> Tab {
        match self {
            Row::Heading(tab) | Row::Reading(tab) | Row::Stickers(tab, _) => tab,
        }
    }
}

const OVERDRAW: f32 = 300.;

pub(crate) struct Picker {
    pub(crate) tab: Tab,
    pub(crate) recent: Option<Vec<Sticker>>,
    pub(crate) sets: Option<Vec<Set>>,
    pub(crate) shown: BTreeMap<i64, Vec<Sticker>>,
    pub(crate) width: Option<f32>,
    rows: ListState,
    drawn: RefCell<Vec<Row>>,
    reveal: Cell<Option<Tab>>,
}

impl Default for Picker {
    fn default() -> Self {
        Self {
            tab: Tab::Recent,
            recent: None,
            sets: None,
            shown: BTreeMap::new(),
            width: None,
            rows: ListState::new(0, ListAlignment::Top, px(OVERDRAW)),
            drawn: RefCell::default(),
            reveal: Cell::new(None),
        }
    }
}

impl Picker {
    fn section(&self, tab: Tab) -> Option<&[Sticker]> {
        match tab {
            Tab::Recent => self.recent.as_deref(),
            Tab::Set(id) => self.shown.get(&id).map(Vec::as_slice),
        }
    }

    pub(crate) fn rows(&self, columns: usize) -> Vec<Row> {
        let columns = columns.max(1);
        let recent_shown = self.recent.as_ref().is_none_or(|recent| !recent.is_empty());
        let sections = recent_shown
            .then_some(Tab::Recent)
            .into_iter()
            .chain(self.sets.iter().flatten().map(|set| Tab::Set(set.id)));
        sections
            .flat_map(|tab| {
                let body: Vec<Row> = match self.section(tab) {
                    None => vec![Row::Reading(tab)],
                    Some(stickers) => (0..stickers.len().div_ceil(columns))
                        .map(|at| Row::Stickers(tab, at))
                        .collect(),
                };
                std::iter::once(Row::Heading(tab)).chain(body)
            })
            .collect()
    }

    pub(crate) fn row_stickers(&self, row: Row, columns: usize) -> &[Sticker] {
        let Row::Stickers(tab, at) = row else {
            return &[];
        };
        let stickers = self.section(tab).unwrap_or_default();
        let start = (at * columns).min(stickers.len());
        let end = (start + columns).min(stickers.len());
        &stickers[start..end]
    }

    pub(crate) fn drawn(&self, keys: Vec<Row>) -> ListState {
        let mut drawn = self.drawn.borrow_mut();
        if *drawn != keys {
            let start = drawn
                .iter()
                .zip(&keys)
                .take_while(|(old, new)| old == new)
                .count();
            let end = drawn[start..]
                .iter()
                .rev()
                .zip(keys[start..].iter().rev())
                .take_while(|(old, new)| old == new)
                .count();
            self.rows
                .splice(start..drawn.len() - end, keys.len() - start - end);
            *drawn = keys;
        }
        let revealed = self
            .reveal
            .get()
            .and_then(|tab| drawn.iter().position(|row| *row == Row::Heading(tab)));
        if let Some(item_ix) = revealed {
            self.reveal.set(None);
            self.rows.scroll_to(ListOffset {
                item_ix,
                offset_in_item: px(0.),
            });
        }
        self.rows.clone()
    }

    fn tab_at(&self, index: usize) -> Option<Tab> {
        self.drawn.borrow().get(index).map(|row| row.tab())
    }
}

pub(crate) fn sticker(document: &tl::types::Document) -> Option<Sticker> {
    let alt = document
        .attributes
        .iter()
        .find_map(|attribute| match attribute {
            tl::enums::DocumentAttribute::Sticker(sticker) => Some(sticker.alt.clone()),
            _ => None,
        })?;
    let thumb = document
        .thumbs
        .iter()
        .flatten()
        .find_map(|size| match size {
            tl::enums::PhotoSize::Size(size) => Some(size.r#type.clone()),
            _ => None,
        });
    Some(Sticker {
        id: document.id,
        access_hash: document.access_hash,
        file_reference: document.file_reference.clone(),
        webp: document.mime_type == "image/webp",
        thumb,
        alt,
    })
}

fn stickers(documents: &[tl::enums::Document]) -> Vec<Sticker> {
    documents
        .iter()
        .filter_map(|document| match document {
            tl::enums::Document::Document(document) => sticker(document),
            _ => None,
        })
        .collect()
}

impl Telegram {
    pub(crate) fn open_stickers(&mut self, cx: &mut Context<Self>) {
        if let Some(history) = &mut self.history {
            history.picking = true;
        }
        let asking = |view: &Self, kind: fn(&Rpc) -> bool| {
            view.live.calls.values().any(|call| kind(&call.kind))
        };
        if !asking(self, |kind| matches!(kind, Rpc::RecentStickers)) {
            let body = tl::functions::messages::GetRecentStickers {
                attached: false,
                hash: 0,
            };
            self.call(Rpc::RecentStickers, body.to_bytes(), cx);
        }
        if !asking(self, |kind| matches!(kind, Rpc::StickerSets)) {
            let body = tl::functions::messages::GetAllStickers { hash: 0 };
            self.call(Rpc::StickerSets, body.to_bytes(), cx);
        }
        self.stickers.shown.clear();
        let tab = self.stickers.tab;
        self.pick_sticker_tab(tab, cx);
    }

    pub(crate) fn sticker_body_measured(&mut self, width: f32, cx: &mut Context<Self>) {
        if self.stickers.width != Some(width) {
            self.stickers.width = Some(width);
            cx.notify();
        }
    }

    pub(crate) fn sticker_rows_scrolled(
        &mut self,
        event: &ListScrollEvent,
        cx: &mut Context<Self>,
    ) {
        let on_top = self.stickers.tab_at(event.visible_range.start);
        if let Some(tab) = on_top.filter(|tab| *tab != self.stickers.tab) {
            self.stickers.tab = tab;
            cx.notify();
        }
    }

    pub(crate) fn sticker_row_drawn(&mut self, row: Row, columns: usize, cx: &mut Context<Self>) {
        match row {
            Row::Heading(_) => {}
            Row::Reading(tab) => self.read_sticker_set(tab, cx),
            Row::Stickers(..) => {
                let shown = self.stickers.row_stickers(row, columns).to_vec();
                for sticker in shown {
                    if let Some(size) = sticker.small() {
                        let size = size.to_owned();
                        self.want_sticker(&sticker, &size, cx);
                    }
                }
            }
        }
    }

    pub(crate) fn picking_stickers(&self) -> bool {
        self.history.as_ref().is_some_and(|history| history.picking)
    }

    pub(crate) fn close_stickers(&mut self, cx: &mut Context<Self>) {
        if let Some(history) = &mut self.history {
            history.picking = false;
        }
        cx.notify();
    }

    pub(crate) fn pick_sticker_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.stickers.tab = tab;
        self.stickers.reveal.set(Some(tab));
        self.read_sticker_set(tab, cx);
        cx.notify();
    }

    fn read_sticker_set(&mut self, tab: Tab, cx: &mut Context<Self>) {
        let unread_set = match tab {
            Tab::Set(id) if !self.stickers.shown.contains_key(&id) => self
                .stickers
                .sets
                .iter()
                .flatten()
                .find(|set| set.id == id)
                .cloned(),
            _ => None,
        };
        let asked = unread_set.as_ref().is_some_and(|set| {
            self.live
                .calls
                .values()
                .any(|call| matches!(call.kind, Rpc::StickerSet(id) if id == set.id))
        });
        match unread_set {
            Some(set) if !asked => {
                let body = tl::functions::messages::GetStickerSet {
                    stickerset: tl::enums::InputStickerSet::Id(tl::types::InputStickerSetId {
                        id: set.id,
                        access_hash: set.access_hash,
                    }),
                    hash: 0,
                };
                self.call(Rpc::StickerSet(set.id), body.to_bytes(), cx);
            }
            _ => {}
        }
    }

    pub(crate) fn send_sticker(&mut self, sticker: Sticker, cx: &mut Context<Self>) {
        let Some(history) = &self.history else {
            return;
        };
        let (peer, topic) = (history.peer, history.topic);
        let media = tl::enums::InputMedia::Document(tl::types::InputMediaDocument {
            spoiler: false,
            id: tl::enums::InputDocument::Document(tl::types::InputDocument {
                id: sticker.id,
                access_hash: sticker.access_hash,
                file_reference: sticker.file_reference,
            }),
            video_cover: None,
            video_timestamp: None,
            ttl_seconds: None,
            query: None,
        });
        if let Some(history) = &mut self.history {
            history.picking = false;
        }
        let reply = self.take_reply(peer, topic);
        if let Err(error) = self.send_media(peer, topic, reply, media, None, cx) {
            self.failed = Some(error);
        }
        cx.notify();
    }

    pub(crate) fn recent_stickers_reply(
        &mut self,
        body: &[u8],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let recent = match decode::<tl::enums::messages::RecentStickers>(body)? {
            tl::enums::messages::RecentStickers::Stickers(recent) => stickers(&recent.stickers),
            _ => Vec::new(),
        };
        self.stickers.recent = Some(recent);
        cx.notify();
        Ok(())
    }

    pub(crate) fn sticker_sets_reply(
        &mut self,
        body: &[u8],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let sets = match decode::<tl::enums::messages::AllStickers>(body)? {
            tl::enums::messages::AllStickers::Stickers(all) => all
                .sets
                .into_iter()
                .filter_map(|set| {
                    let tl::enums::StickerSet::Set(set) = set;
                    let shown = !set.archived && !set.masks && !set.emojis;
                    shown.then_some(Set {
                        id: set.id,
                        access_hash: set.access_hash,
                        title: set.title,
                    })
                })
                .collect(),
            _ => Vec::new(),
        };
        self.stickers.sets = Some(sets);
        cx.notify();
        Ok(())
    }

    pub(crate) fn sticker_set_reply(
        &mut self,
        id: i64,
        body: &[u8],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let shown = match decode::<tl::enums::messages::StickerSet>(body)? {
            tl::enums::messages::StickerSet::Set(set) => stickers(&set.documents),
            _ => Vec::new(),
        };
        self.stickers.shown.insert(id, shown);
        cx.notify();
        Ok(())
    }

    pub(crate) fn stickers_refused(&mut self, kind: &Rpc, cx: &mut Context<Self>) {
        match kind {
            Rpc::RecentStickers => {
                self.stickers.recent.get_or_insert_with(Vec::new);
            }
            Rpc::StickerSets => {
                self.stickers.sets.get_or_insert_with(Vec::new);
            }
            Rpc::StickerSet(id) => {
                self.stickers.shown.entry(*id).or_default();
            }
            _ => {}
        }
        cx.notify();
    }
}
