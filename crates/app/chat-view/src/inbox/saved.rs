//! Inbox's saved list: the messages the reader saved, newest saved first, each opening in its room,
//! and one taken back out shows Undo in its place while the tab stays open.
use std::collections::BTreeSet;

use conversations_contract::{MsgRow, Resource, SavedMessage};
use view::methods::Change;
use view::prelude::*;

use crate::inbox::Inbox;

pub(crate) const SAVED_MENU: &str = "desk-saved-menu";
pub(crate) const SAVED_LIST: &str = "desk-saved-list";

/// A saved row's menu, open where the pointer pressed.
#[derive(Clone, Debug)]
pub(crate) struct RowMenu {
    pub(crate) room: String,
    pub(crate) seq: u64,
    pub(crate) at: view::Point<Pixels>,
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

fn saved_page(account: u64, after: Option<Vec<u8>>) -> conversations_contract::ask::Saved {
    conversations_contract::ask::Saved {
        account,
        page: chat_contract::PageRequest {
            after,
            limit: Some(crate::inbox::PAGE),
        },
    }
}

pub(crate) fn attached(blocks: &[conversations_contract::Block]) -> Option<String> {
    conversations_contract::every_block(blocks).find_map(|block| match block {
        conversations_contract::Block::Attachment(file) => Some(file.name.clone()),
        _ => None,
    })
}

type Quoted = chat_contract::PageResponse<((Resource, u64), Option<MsgRow>)>;

impl Inbox {
    pub(crate) fn read_saved(&mut self, cx: &mut Context<Self>) {
        if self.me.is_none() {
            return;
        }
        self.read_saved_once(cx);
    }

    pub(crate) fn saved_heard(&mut self, change: Option<&Change>, cx: &mut Context<Self>) {
        let Some(me) = self.me else { return };
        let Some(change) = change else {
            return self.read_saved_once(cx);
        };
        let saves = conversations_contract::view::saves_written(&change.keys, me, &self.stored);
        let held: BTreeSet<(String, u64)> = (self.saved.ready().into_iter().flatten())
            .map(|saved| (saved.message.root_key.clone(), saved.message.seq))
            .collect();
        let rows: Vec<(String, u64)> =
            conversations_contract::view::rows_written(&change.keys, &self.stored)
                .intersection(&held)
                .cloned()
                .collect();
        let unheld = self.saved.ready().is_none();
        let block_wrote_saves = !saves.is_empty() || !rows.is_empty();
        let wrote_before_the_list_landed = unheld && block_wrote_saves;
        if wrote_before_the_list_landed {
            return self.read_saved_once(cx);
        }
        if !saves.is_empty() {
            let page = chat_contract::PageRequest::first(saves.len() as u64);
            let read = cx
                .host()
                .query(conversations_contract::ask::Saved { account: me, page });
            cx.land(read, move |desk, read, cx| {
                desk.saves_landed(saves, read, cx)
            })
            .detach();
        }
        let sources: Vec<(Resource, u64)> = (rows.iter())
            .filter_map(|(root_key, seq)| Some((Resource::of_key(root_key)?, *seq)))
            .collect();
        if !sources.is_empty() {
            let page = chat_contract::PageRequest::first(sources.len() as u64);
            let read = cx
                .host()
                .query(conversations_contract::ask::Quotes { sources, page });
            cx.land(read, |desk, read, cx| desk.rows_landed(read, cx))
                .detach();
        }
    }

    fn saves_landed(
        &mut self,
        saves: Vec<(u64, Resource, u64)>,
        read: Result<chat_contract::PageResponse<SavedMessage>, Error>,
        cx: &mut Context<Self>,
    ) {
        let newest = match read {
            Ok(page) => page.items,
            Err(refusal) => return cx.log_refused("the messages the reader saved", &refusal),
        };
        let Some(held) = self.saved.ready_mut() else {
            return;
        };
        let mut moved = false;
        for (at, resource, seq) in saves {
            let root_key = resource.key();
            let same = |saved: &SavedMessage| {
                saved.saved_at == at
                    && saved.message.root_key == root_key
                    && saved.message.seq == seq
            };
            let fresh = newest.iter().find(|saved| same(saved) && in_a_room(saved));
            match (held.iter().position(same), fresh) {
                (Some(at), Some(fresh)) if held[at] == *fresh => {}
                (Some(at), Some(fresh)) => {
                    held[at] = fresh.clone();
                    moved = true;
                }
                (Some(at), None) => {
                    held.remove(at);
                    moved = true;
                }
                (None, Some(fresh)) => {
                    held.push(fresh.clone());
                    held.sort_by_key(|saved| std::cmp::Reverse(saved.saved_at));
                    moved = true;
                }
                (None, None) => {}
            }
        }
        self.saved_moved(moved, cx);
    }

    fn rows_landed(&mut self, read: Result<Quoted, Error>, cx: &mut Context<Self>) {
        let rows = match read {
            Ok(page) => page.items,
            Err(refusal) => return cx.log_refused("the messages the reader saved", &refusal),
        };
        let Some(held) = self.saved.ready_mut() else {
            return;
        };
        let mut moved = false;
        for ((resource, seq), row) in rows {
            let root_key = resource.key();
            let at = (held.iter())
                .position(|saved| saved.message.root_key == root_key && saved.message.seq == seq);
            match (at, row) {
                (Some(at), Some(row)) if held[at].message != row => {
                    held[at].message = row;
                    moved = true;
                }
                (Some(at), None) => {
                    held.remove(at);
                    moved = true;
                }
                _ => {}
            }
        }
        self.saved_moved(moved, cx);
    }

    fn saved_moved(&mut self, moved: bool, cx: &mut Context<Self>) {
        if !moved {
            return;
        }
        let last = self.saved_shown().len().saturating_sub(1);
        self.saved_cursor = self.saved_cursor.min(last);
        cx.notify();
    }

    pub(crate) fn read_saved_once(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.me else {
            return;
        };
        let host = cx.host();
        let read = async move { host.query_all(|after| saved_page(account, after)).await };
        cx.land(read, Self::saved_landed).detach();
    }

    fn saved_landed(&mut self, saved: Result<Vec<SavedMessage>, Error>, cx: &mut Context<Self>) {
        let landed = match saved {
            Ok(saved) => Loadable::Ready(saved.into_iter().filter(in_a_room).collect()),
            Err(refusal) => {
                cx.log_refused("the messages the reader saved", &refusal);
                if self.saved.ready().is_some() {
                    return;
                }
                Loadable::Failed(refusal)
            }
        };
        let same = landed.ready().is_some() && self.saved.ready() == landed.ready();
        self.saved = landed;
        if same {
            return;
        }
        let last = self.saved_shown().len().saturating_sub(1);
        self.saved_cursor = self.saved_cursor.min(last);
        cx.notify();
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
            if let Some(said) = design::failure(&result) {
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
        at: view::Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.saved_copied = false;
        self.saved_menu = Some(RowMenu {
            room,
            seq,
            at,
            active: 0,
        });
        window.focus(SAVED_MENU);
        cx.notify();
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

    pub(crate) fn copy_saved_link(&mut self, room: &str, seq: u64, cx: &mut Context<Self>) {
        let seq = seq.to_string();
        let Some(link) = ducklink::mint(&self.chain, chat_contract::PROGRAM, &[room, &seq]) else {
            return;
        };
        let copy = cx.host().ask::<ClipboardWrite>(link);
        cx.land(copy, |desk, copied, cx| {
            match copied {
                Ok(()) => desk.saved_copied = true,
                Err(refusal) => desk.saved_refused = Some(design::sentence(&refusal)),
            }
            cx.notify();
        })
        .detach();
    }
}
