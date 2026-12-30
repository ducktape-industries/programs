//! The Inbox: what its reader kept to come back to, on the page of whoever keeps the network's
//! conversations (`messaging`) that the link `SAVED` opens. Chat draws the head over it.
use messaging_trait::link::SAVED;
use view::design::{Ladder, Nav};
use view::prelude::*;

use crate::{Chat, words};

pub(crate) fn screen(chat: &Chat, nav: Nav, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let given = view::Given {
        titled: true,
        ..view::Given::default()
    };
    let link = |program: &str| ducklink::mint(&chat.session.chain_id, program, &[SAVED]);
    let saved = chat.talks.program().and_then(link).map(|link| {
        view::embed("chat-inbox-saved", link)
            .body()
            .given(given.to_bytes())
            .shares_layer()
            .flex_1()
            .min_h(px(0.))
            .w_full()
    });
    design::page("chat-inbox-page", words::INBOX, nav, ladder, theme)
        .children(saved)
        .into_any_element()
}

impl Chat {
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
}
