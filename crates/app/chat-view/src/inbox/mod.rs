//! Inbox: the messages one reader saved, newest saved first, each opening in its room; one taken
//! back out shows Undo in its place while the list stays open. Names, faces, rooms and the chain's
//! time are chat's, read from it as the list is drawn.
mod saved;
mod ui;
mod words;

use conversations_contract::SavedMessage;
use view::WeakEntity;
use view::prelude::*;

use crate::Chat;

pub(crate) struct Inbox {
    chat: WeakEntity<Chat>,
    me: Option<u64>,
    chain: String,
    saved: Reread<Vec<SavedMessage>>,
    removed: Vec<SavedMessage>,
    saved_cursor: usize,
    saved_menu: Option<saved::RowMenu>,
    saved_refused: Option<String>,
    answers: design::Answers,
    refusals: design::Told,
}

impl Render for Inbox {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        match window.touch() {
            true => ui::phone::render(self, &window.ladder(), cx).into_any_element(),
            false => ui::render(self, &window.ladder(), cx).into_any_element(),
        }
    }
}

pub(crate) enum Moved {
    Opened { room: String, seq: u64 },
    Closed,
}

impl EventEmitter<Moved> for Inbox {}

impl Inbox {
    fn of(chat: &Chat, cx: &Context<Chat>) -> Self {
        Inbox {
            chat: cx.weak_entity(),
            me: chat.my_account(),
            chain: chat.session.chain_id.clone(),
            saved: Reread::default(),
            removed: Vec::new(),
            saved_cursor: 0,
            saved_menu: None,
            saved_refused: None,
            answers: design::Answers::default(),
            refusals: design::Told::default(),
        }
    }

    fn is_of(&self, chat: &Chat) -> bool {
        self.me == chat.my_account() && self.chain == chat.session.chain_id
    }

    fn chat(&self) -> Entity<Chat> {
        self.chat.upgrade().expect("chat holds its Inbox")
    }

    pub(crate) fn open_in_chat(&mut self, room: &str, seq: u64, cx: &mut Context<Self>) {
        cx.emit(Moved::Opened {
            room: room.to_owned(),
            seq,
        });
    }
}

impl Chat {
    // One Inbox a reader: the next reader's is another, so no answer to what the last one's read or
    // saved lands in it.
    pub(crate) fn settle_inbox(&mut self, cx: &mut Context<Chat>) {
        let stands = (self.inbox.as_ref()).is_some_and(|inbox| inbox.read(|it| it.is_of(self)));
        if !stands {
            self.make_inbox(cx);
        }
        let shown = self.inbox.clone().filter(|_| self.inbox_open);
        if let Some(inbox) = shown.filter(|inbox| inbox.read(|it| it.saved.rests())) {
            inbox.update(cx, Inbox::read_saved);
        }
    }

    fn make_inbox(&mut self, cx: &mut Context<Chat>) {
        let inbox = Inbox::of(self, cx);
        let inbox = cx.new(|_| inbox);
        cx.observe(&inbox, |chat, _, cx| chat.settle_named(cx))
            .detach();
        cx.subscribe(&inbox, |chat, _, moved, cx| {
            match moved {
                Moved::Opened { room, seq } => chat.follow_route(room.clone(), *seq, cx),
                Moved::Closed => chat.close_inbox(),
            }
            cx.notify();
        })
        .detach();
        self.inbox = Some(inbox);
    }

    pub(crate) fn open_inbox(&mut self, cx: &mut Context<Chat>) {
        if self.room.is_some() {
            self.leave_room();
        }
        self.inbox_open = true;
        cx.notify();
    }

    pub(crate) fn close_inbox(&mut self) {
        self.inbox_open = false;
        self.visits.replaces();
    }

    // The open Inbox is drawn again by a block's time only as a row's age reads otherwise.
    pub(crate) fn inbox_ticked(&mut self, then: Option<u64>, now: u64, cx: &mut Context<Chat>) {
        let Some(inbox) = self.inbox.as_ref().filter(|_| self.inbox_open) else {
            return;
        };
        let age = |at: u64, shown: &saved::Shown<'_>| design::ago(at, shown.saved_at());
        let then = then.unwrap_or_default();
        let moved = |shown: &saved::Shown<'_>| age(then, shown) != age(now, shown);
        if inbox.read(|inbox| inbox.saved_shown().iter().any(moved)) {
            inbox.update(cx, |_, cx| cx.notify());
        }
    }
}

#[cfg(test)]
mod tests;
