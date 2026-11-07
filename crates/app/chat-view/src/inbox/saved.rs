//! Inbox's Saved tab: the messages the reader saved, newest saved first, each opening in its room,
//! and one taken back out shows Undo in its place while the tab stays open.
use chat::SavedMessage;
use view::prelude::*;

use crate::inbox::Inbox;

pub(crate) const SAVED_MENU: &str = "desk-saved-menu";
pub(crate) const SAVED_LIST: &str = "desk-saved-list";

/// The desk's three tabs.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(crate) enum Tab {
    /// The asks waiting on the reader.
    #[default]
    Waiting,
    /// The asks the reader answered.
    Answered,
    /// The messages the reader saved.
    Saved,
}

impl Tab {
    pub(crate) fn at(index: usize) -> Tab {
        match index {
            0 => Tab::Waiting,
            1 => Tab::Answered,
            _ => Tab::Saved,
        }
    }

    pub(crate) fn index(self) -> usize {
        match self {
            Tab::Waiting => 0,
            Tab::Answered => 1,
            Tab::Saved => 2,
        }
    }
}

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
    fn saved_at(&self) -> u64 {
        match self {
            Shown::Kept(saved) | Shown::Removed(saved) => saved.saved_at,
        }
    }
}

fn is(saved: &SavedMessage, room: &str, seq: u64) -> bool {
    let message = &saved.message;
    message.seq == seq && message.channel_id == room
}

pub(crate) fn without_files(blocks: &[chat::Block]) -> Vec<chat::Block> {
    (blocks.iter())
        .filter(|block| !matches!(block, chat::Block::Attachment(_)))
        .map(|block| match block {
            chat::Block::Details { summary, blocks } => chat::Block::Details {
                summary: summary.clone(),
                blocks: without_files(blocks),
            },
            other => other.clone(),
        })
        .collect()
}

pub(crate) fn attached(blocks: &[chat::Block]) -> Option<String> {
    chat::every_block(blocks).find_map(|block| match block {
        chat::Block::Attachment(file) => Some(file.name.clone()),
        _ => None,
    })
}

impl Inbox {
    pub(crate) fn pick_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if self.tab == tab {
            return;
        }
        self.tab = tab;
        self.removed.clear();
        self.saved_menu = None;
        self.saved_refused = None;
        if tab == Tab::Saved {
            self.read_saved(cx);
        }
        if tab == Tab::Answered {
            self.reread_answered(cx);
        }
    }

    pub(crate) fn read_saved(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.me else {
            return;
        };
        let host = cx.host();
        let read = async move {
            let page = |after| chat::ask::Saved {
                account,
                page: chat::PageRequest {
                    after,
                    limit: Some(crate::inbox::PAGE),
                },
            };
            host.query_all(page).await
        };
        let task = cx.land(read, |desk, saved, cx| {
            desk.saved = match saved {
                Ok(saved) => Loadable::Ready(saved),
                Err(refusal) => {
                    cx.log_refused("the messages the reader saved", &refusal);
                    Loadable::Failed(refusal)
                }
            };
            let last = desk.saved_shown().len().saturating_sub(1);
            desk.saved_cursor = desk.saved_cursor.min(last);
            cx.notify();
        });
        self.saved = match self.saved.take() {
            Loadable::Ready(saved) | Loadable::Reloading(saved, _) => {
                Loadable::Reloading(saved, task)
            }
            _ => Loadable::Loading(task),
        };
    }

    pub(crate) fn saved_shown(&self) -> Vec<Shown<'_>> {
        let removed = |saved: &SavedMessage| {
            let message = &saved.message;
            (self.removed.iter()).any(|gone| is(gone, &message.channel_id, message.seq))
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
            Some(Shown::Kept(saved)) => Some((saved.message.channel_id.clone(), saved.message.seq)),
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
        let op = chat::Op::SaveMessage {
            channel_id: room.to_owned(),
            seq,
            saved,
        };
        let (room, submit) = (room.to_owned(), cx.host().ask::<Submit<chat::Chat>>(op));
        cx.land(submit, move |desk, result, cx| {
            if let Some(said) = design::failure(&result) {
                desk.removed.retain(|gone| !is(gone, &room, seq));
                desk.saved_refused = Some(said);
            }
            desk.read_saved(cx);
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
        let Some(link) = ducklink::mint(&self.chain, chat::PROGRAM, &[room, &seq]) else {
            return;
        };
        let copy = cx.host().ask::<ClipboardWrite>(link);
        cx.land(copy, |desk, copied, cx| {
            if let Err(refusal) = copied {
                desk.saved_refused = Some(design::sentence(&refusal));
                cx.notify();
            }
        })
        .detach();
    }
}
