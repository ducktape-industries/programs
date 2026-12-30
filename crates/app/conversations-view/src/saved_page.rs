//! The messages the reader saved, wherever they were said, opened by a link of its own
//! (`link::SAVED`): newest saved first, each opening where it stands. One just taken out shows Undo in
//! its place for as long as the page stands open. It takes the room's place on the screen.
use std::collections::BTreeSet;

use conversations_contract::{Block, Op, SavedMessage, ask, every_block, link};
use serde::{Deserialize, Serialize};
use view::prelude::*;

use crate::{Conversation, words};

pub(crate) const LIST: &str = "saved-list";
pub(crate) const MENU: &str = "saved-menu";

#[derive(Serialize, Deserialize, Default)]
pub(crate) struct SavedPage {
    pub(crate) opened: bool,
    #[serde(skip)]
    rows: Reread<Vec<SavedMessage>>,
    #[serde(skip)]
    removed: Vec<SavedMessage>,
    #[serde(skip)]
    pub(crate) cursor: usize,
    #[serde(skip)]
    pub(crate) menu: Option<RowMenu>,
    #[serde(skip)]
    pub(crate) refused: Option<String>,
    #[serde(skip)]
    pub(crate) answers: design::Answers,
    #[serde(skip)]
    pub(crate) refusals: design::Told,
}

/// A row's menu, open where the pointer pressed or, asked for by a key, under its row once the row
/// says where it stands.
#[derive(Clone, Debug)]
pub(crate) struct RowMenu {
    pub(crate) message_id: String,
    pub(crate) at: Option<view::Point<Pixels>>,
    pub(crate) active: usize,
}

/// A message still saved, or one just taken out, which Undo saves again.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Shown<'a> {
    Kept(&'a SavedMessage),
    Removed(&'a SavedMessage),
}

impl<'a> Shown<'a> {
    pub(crate) fn saved(self) -> &'a SavedMessage {
        match self {
            Shown::Kept(saved) | Shown::Removed(saved) => saved,
        }
    }
}

impl SavedPage {
    fn kept(&self, message_id: &str) -> Option<&SavedMessage> {
        let mut rows = self.rows.ready().into_iter().flatten();
        rows.find(|saved| saved.message.message_id == message_id)
    }

    pub(crate) fn failed(&self) -> Option<&Error> {
        self.rows.failed()
    }

    pub(crate) fn is_read(&self) -> bool {
        self.rows.ready().is_some()
    }

    pub(crate) fn shown(&self) -> Vec<Shown<'_>> {
        let removed: BTreeSet<&str> = (self.removed.iter())
            .map(|gone| gone.message.message_id.as_str())
            .collect();
        let rows = self.rows.ready().into_iter().flatten();
        let kept = rows
            .filter(|saved| !removed.contains(saved.message.message_id.as_str()))
            .map(Shown::Kept);
        let mut shown: Vec<Shown> = kept
            .chain(self.removed.iter().map(Shown::Removed))
            .collect();
        shown.sort_by_key(|row| std::cmp::Reverse(row.saved().saved_at));
        shown
    }

    fn undoes(&mut self, message_id: &str) {
        self.removed
            .retain(|gone| gone.message.message_id != message_id);
    }
}

pub(crate) fn routed(route: &str) -> bool {
    route == link::SAVED
}

pub(crate) fn place(saved: &SavedMessage) -> String {
    crate::place::of_root_key(&saved.message.root_key)
}

/// What a message says beside the files it attaches, which its row names apart.
pub(crate) fn without_files(blocks: &[Block]) -> Vec<Block> {
    (blocks.iter())
        .filter(|block| !matches!(block, Block::Attachment(_)))
        .map(|block| match block {
            Block::Details { summary, blocks } => Block::Details {
                summary: summary.clone(),
                blocks: without_files(blocks),
            },
            other => other.clone(),
        })
        .collect()
}

pub(crate) fn attached(blocks: &[Block]) -> Option<String> {
    every_block(blocks).find_map(|block| match block {
        Block::Attachment(file) => Some(file.name.clone()),
        _ => None,
    })
}

impl Conversation {
    pub(crate) fn open_saved_page(&mut self, cx: &mut Context<Self>) {
        self.unfollow_room();
        self.room = None;
        self.reports = Default::default();
        self.saved_page.opened = true;
        cx.notify();
    }

    /// Another reader has it: what the last one saved goes, and the page is read for this one.
    pub(crate) fn forget_saved_page(&mut self) {
        self.saved_page = SavedPage {
            opened: self.saved_page.opened,
            ..SavedPage::default()
        };
    }

    pub(crate) fn settle_saved_page(&mut self, cx: &mut Context<Self>) {
        if !self.saved_page.opened {
            return;
        }
        if self.saved_page.rows.rests() {
            self.read_saved_page(cx);
        }
        let shown = self.saved_page.shown();
        let places: BTreeSet<String> = shown.iter().map(|row| place(row.saved())).collect();
        for place in places {
            self.follow_place_title(&place, cx);
        }
    }

    pub(crate) fn read_saved_page(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.my_account() else {
            return;
        };
        cx.reread_then(
            self,
            |chat| &mut chat.saved_page.rows,
            move |_, reading| {
                let host = reading.host();
                async move { host.query_all(|page| ask::Saved { account, page }).await }
            },
            Self::read_saved_page,
            Self::saved_page_landed,
        );
    }

    fn saved_page_landed(&mut self, cx: &mut Context<Self>) {
        let rows = &self.saved_page.rows;
        if let Some(refusal) = rows.failed().or(rows.refused()) {
            cx.log_refused("the messages the reader saved", refusal);
        }
        let last = self.saved_page.shown().len().saturating_sub(1);
        self.saved_page.cursor = self.saved_page.cursor.min(last);
    }

    pub(crate) fn walk_saved_to(&mut self, at: usize, cx: &mut Context<Self>) {
        self.saved_page.cursor = at;
        cx.notify();
    }

    fn saved_at_cursor(&self) -> Option<String> {
        match self.saved_page.shown().get(self.saved_page.cursor)? {
            Shown::Kept(saved) => Some(saved.message.message_id.clone()),
            Shown::Removed(_) => None,
        }
    }

    pub(crate) fn open_saved_at(&mut self, at: usize, cx: &mut Context<Self>) {
        self.walk_saved_to(at, cx);
        if let Some(message_id) = self.saved_at_cursor() {
            self.open_saved(&message_id, cx);
        }
    }

    pub(crate) fn open_saved(&mut self, message_id: &str, cx: &mut Context<Self>) {
        let saved = self.saved_page.kept(message_id);
        if let Some(link) = saved.and_then(|saved| self.saved_link(saved)) {
            self.open_link(link, cx);
        }
    }

    pub(crate) fn saved_link(&self, saved: &SavedMessage) -> Option<String> {
        crate::links::message_link(&self.session.chain_id, &place(saved), saved.message.seq)
    }

    pub(crate) fn copy_saved_link(&mut self, message_id: &str, cx: &mut Context<Self>) {
        let saved = self.saved_page.kept(message_id);
        let Some(link) = saved.and_then(|saved| self.saved_link(saved)) else {
            return;
        };
        let copy = cx.host().ask::<ClipboardWrite>(link);
        cx.land(copy, |chat, copied, cx| {
            chat.saved_page.refused = match copied {
                Ok(()) => {
                    chat.saved_page.answers.give(words::LINK_COPIED, cx);
                    None
                }
                Err(refusal) => Some(design::sentence(&refusal)),
            };
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn unsave(&mut self, message_id: &str, cx: &mut Context<Self>) {
        self.saved_page.menu = None;
        let Some(saved) = self.saved_page.kept(message_id).cloned() else {
            return;
        };
        self.saved_page.undoes(message_id);
        self.saved_page.removed.push(saved.clone());
        self.save(saved, false, cx);
    }

    pub(crate) fn undo_unsave(&mut self, message_id: &str, cx: &mut Context<Self>) {
        let mut removed = self.saved_page.removed.iter();
        let gone = removed.find(|gone| gone.message.message_id == message_id);
        let Some(saved) = gone.cloned() else {
            return;
        };
        self.saved_page.undoes(message_id);
        self.save(saved, true, cx);
    }

    pub(crate) fn dismiss_saved_refused(&mut self, cx: &mut Context<Self>) {
        self.saved_page.refused = None;
        cx.notify();
    }

    fn save(&mut self, message: SavedMessage, saved: bool, cx: &mut Context<Self>) {
        self.saved_page.refused = None;
        cx.notify();
        let op = Op::Save {
            resource: crate::place::resource(&place(&message)),
            seq: message.message.seq,
            saved,
        };
        let reader = self.me();
        let sent = cx
            .host()
            .ask::<Submit<::conversations_contract::Contract>>(op);
        cx.land(sent, move |chat, result, cx| {
            let refused = design::failure_as(&result, words::not_saved);
            if let Some(said) = refused.filter(|_| chat.me() == reader) {
                chat.saved_page.undoes(&message.message.message_id);
                chat.saved_page.refused = Some(said);
                cx.notify();
            }
        })
        .detach();
    }

    pub(crate) fn open_saved_menu(
        &mut self,
        message_id: String,
        at: Option<view::Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if at.is_some() {
            window.focus(MENU);
        }
        self.saved_page.menu = Some(RowMenu {
            message_id,
            at,
            active: 0,
        });
        cx.notify();
    }

    pub(crate) fn asks_for_saved_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(message_id) = self.saved_at_cursor() {
            self.open_saved_menu(message_id, None, window, cx);
        }
    }

    pub(crate) fn place_saved_menu(
        &mut self,
        row: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let menu = self.saved_page.menu.as_mut();
        if let Some(menu) = menu.filter(|menu| menu.at.is_none()) {
            menu.at = Some(row.bottom_left());
            window.focus(MENU);
            cx.notify();
        }
    }

    pub(crate) fn move_in_saved_menu(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(menu) = &mut self.saved_page.menu {
            menu.active = index;
            cx.notify();
        }
    }

    pub(crate) fn close_saved_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.saved_page.menu.take().is_some() {
            window.focus(LIST);
            cx.notify();
        }
    }
}
