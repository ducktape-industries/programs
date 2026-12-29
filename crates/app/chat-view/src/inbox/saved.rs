//! Inbox's saved list: the messages the reader saved, newest saved first, each opening in its room,
//! and one taken back out shows Undo in its place while the tab stays open.
use conversations_contract::SavedMessage;
use view::prelude::*;

use crate::inbox::Inbox;
use crate::inbox::words::{LINK_COPIED, not_saved};

pub(crate) const SAVED_MENU: &str = "desk-saved-menu";
pub(crate) const SAVED_LIST: &str = "desk-saved-list";

/// A saved row's menu, open where the pointer pressed or, asked for by a key, under its row once
/// the row says where it stands.
#[derive(Clone, Debug)]
pub(crate) struct RowMenu {
    pub(crate) room: String,
    pub(crate) seq: u64,
    pub(crate) at: Option<view::Point<Pixels>>,
    pub(crate) active: usize,
}

/// A row of the Saved tab: a message still saved, or one just taken out that Undo saves again.
pub(crate) enum Shown<'a> {
    /// A saved message.
    Kept(&'a SavedMessage),
    /// A message just taken out of Saved.
    Removed(&'a SavedMessage),
}

impl Shown<'_> {
    pub(crate) fn saved_at(&self) -> u64 {
        match self {
            Shown::Kept(saved) | Shown::Removed(saved) => saved.saved_at,
        }
    }
}

fn is(saved: &SavedMessage, room: &str, seq: u64) -> bool {
    let message = &saved.message;
    message.seq == seq && crate::place::of(message) == room
}

fn in_a_room(saved: &SavedMessage) -> bool {
    chat_contract::room_of(&saved.message.root_key).is_some()
}

pub(crate) fn without_files(
    blocks: &[conversations_contract::Block],
) -> Vec<conversations_contract::Block> {
    (blocks.iter())
        .filter(|block| !matches!(block, conversations_contract::Block::Attachment(_)))
        .map(|block| match block {
            conversations_contract::Block::Details { summary, blocks } => {
                conversations_contract::Block::Details {
                    summary: summary.clone(),
                    blocks: without_files(blocks),
                }
            }
            other => other.clone(),
        })
        .collect()
}

pub(crate) fn attached(blocks: &[conversations_contract::Block]) -> Option<String> {
    conversations_contract::every_block(blocks).find_map(|block| match block {
        conversations_contract::Block::Attachment(file) => Some(file.name.clone()),
        _ => None,
    })
}

impl Inbox {
    pub(crate) fn read_saved(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.me else {
            return;
        };
        cx.reread_then(
            self,
            |inbox| &mut inbox.saved,
            move |_, reading| {
                let host = reading.host();
                async move {
                    let saved = host
                        .query_all(|page| conversations_contract::ask::Saved { account, page })
                        .await?;
                    Ok(saved.into_iter().filter(in_a_room).collect())
                }
            },
            Self::read_saved,
            Self::saved_landed,
        );
    }

    fn saved_landed(&mut self, cx: &mut Context<Self>) {
        if let Some(refusal) = self.saved.failed().or(self.saved.refused()) {
            cx.host().log(format!(
                "Chat: the messages the reader saved refused: {refusal}"
            ));
        }
        let last = self.saved_shown().len().saturating_sub(1);
        self.saved_cursor = self.saved_cursor.min(last);
    }

    pub(crate) fn saved_rooms(&self) -> Vec<String> {
        (self.saved_shown().iter())
            .map(|(Shown::Kept(saved) | Shown::Removed(saved))| crate::place::of(&saved.message))
            .collect()
    }

    pub(crate) fn saved_shown(&self) -> Vec<Shown<'_>> {
        let removed = |saved: &SavedMessage| {
            let message = &saved.message;
            (self.removed.iter()).any(|gone| is(gone, &crate::place::of(message), message.seq))
        };
        let kept = (self.saved.ready().into_iter().flatten())
            .filter(|saved| !removed(saved))
            .map(Shown::Kept);
        let mut shown: Vec<Shown> = kept
            .chain(self.removed.iter().map(Shown::Removed))
            .collect();
        shown.sort_by_key(|shown| std::cmp::Reverse(shown.saved_at()));
        shown
    }

    pub(crate) fn open_saved_at(&mut self, at: usize, cx: &mut Context<Self>) {
        self.saved_cursor = at;
        let opened = match self.saved_shown().get(at) {
            Some(Shown::Kept(saved)) => Some((crate::place::of(&saved.message), saved.message.seq)),
            _ => None,
        };
        if let Some((room, seq)) = opened {
            self.open_in_chat(&room, seq, cx);
        }
    }

    pub(crate) fn thread_of(&self, room: &str, seq: u64) -> Option<u64> {
        let mut kept = self.saved.ready().into_iter().flatten();
        let saved = kept.find(|saved| is(saved, room, seq))?;
        saved.message.thread
    }

    pub(crate) fn unsave(&mut self, room: &str, seq: u64, cx: &mut Context<Self>) {
        self.saved_menu = None;
        let mut kept = self.saved.ready().into_iter().flatten();
        let Some(saved) = kept.find(|saved| is(saved, room, seq)).cloned() else {
            return;
        };
        self.removed.retain(|gone| !is(gone, room, seq));
        self.removed.push(saved);
        self.save(room, seq, false, cx);
    }

    pub(crate) fn undo_unsave(&mut self, room: &str, seq: u64, cx: &mut Context<Self>) {
        self.removed.retain(|gone| !is(gone, room, seq));
        self.save(room, seq, true, cx);
    }

    pub(crate) fn dismiss_refused(&mut self, cx: &mut Context<Self>) {
        self.saved_refused = None;
        cx.notify();
    }

    fn save(&mut self, room: &str, seq: u64, saved: bool, cx: &mut Context<Self>) {
        self.saved_refused = None;
        let op = conversations_contract::Op::Save {
            resource: crate::place::resource(room),
            seq,
            saved,
        };
        let (room, submit) = (
            room.to_owned(),
            cx.host()
                .ask::<Submit<::conversations_contract::Contract>>(op),
        );
        cx.land(submit, move |desk, result, cx| {
            if let Some(said) = design::failure_as(&result, not_saved) {
                desk.removed.retain(|gone| !is(gone, &room, seq));
                desk.saved_refused = Some(said);
            }
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn open_saved_menu(
        &mut self,
        room: String,
        seq: u64,
        at: Option<view::Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if at.is_some() {
            window.focus(SAVED_MENU);
        }
        self.saved_menu = Some(RowMenu {
            room,
            seq,
            at,
            active: 0,
        });
        cx.notify();
    }

    pub(crate) fn asks_for_saved_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let asked = match self.saved_shown().get(self.saved_cursor) {
            Some(Shown::Kept(saved)) => Some((crate::place::of(&saved.message), saved.message.seq)),
            _ => None,
        };
        if let Some((room, seq)) = asked {
            self.open_saved_menu(room, seq, None, window, cx);
        }
    }

    pub(crate) fn place_saved_menu(
        &mut self,
        row: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let waiting = self.saved_menu.as_mut().filter(|menu| menu.at.is_none());
        if let Some(menu) = waiting {
            menu.at = Some(row.bottom_left());
            window.focus(SAVED_MENU);
            cx.notify();
        }
    }

    pub(crate) fn move_in_saved_menu(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(menu) = &mut self.saved_menu {
            menu.active = index;
            cx.notify();
        }
    }

    pub(crate) fn close_saved_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.saved_menu.take().is_some() {
            window.focus(SAVED_LIST);
            cx.notify();
        }
    }

    pub(crate) fn saved_link(&self, room: &str, seq: u64) -> Option<String> {
        crate::links::channel_link(&self.chain, room, Some(seq))
    }

    pub(crate) fn copy_saved_link(&mut self, room: &str, seq: u64, cx: &mut Context<Self>) {
        let Some(link) = self.saved_link(room, seq) else {
            return;
        };
        let copy = cx.host().ask::<ClipboardWrite>(link);
        cx.land(copy, |desk, copied, cx| {
            desk.saved_refused = match copied {
                Ok(()) => {
                    desk.answers.give(LINK_COPIED, cx);
                    None
                }
                Err(refusal) => Some(design::sentence(&refusal)),
            };
            cx.notify();
        })
        .detach();
    }
}
