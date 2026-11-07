//! Inbox's Answered tab: the asks the reader answered, newest answer first, read from chat's
//! `Answered` a screenful a page as Show more asks, each answer opening in its thread.
use chat::{Answer, PageRequest};
use view::Paged;
use view::prelude::*;

use crate::inbox::Inbox;

pub(crate) const ANSWERED_LIST: &str = "desk-answered-list";

/// The Answered tab's listing, and what redraws the desk as its pages land.
pub(crate) struct Listing {
    pages: Entity<Paged<Answer>>,
    _landed: Subscription,
}

pub(crate) fn screenful(window: &Window) -> u64 {
    let rows = f32::from(window.viewport_size().height) / view::design::height::ROW as f32;
    rows.ceil() as u64 + 1
}

impl Inbox {
    pub(crate) fn answered_pages(&self) -> Option<Entity<Paged<Answer>>> {
        (self.answered.as_ref()).map(|listing| listing.pages.clone())
    }

    pub(crate) fn reread_answered(&mut self, cx: &mut Context<Self>) {
        if let Some(pages) = self.answered_pages() {
            pages.update(cx, |pages, cx| pages.reread(cx));
            return;
        }
        self.read_answered(cx);
    }

    pub(crate) fn read_answered(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.me else {
            return;
        };
        let host = cx.host();
        let limit = (self.screenful > 0).then_some(self.screenful);
        let page = move |after| {
            let read = host.query(chat::ask::Answered {
                account,
                page: PageRequest { after, limit },
            });
            async move { read.await.map(|page| (page.items, page.next)) }
        };
        let pages = cx.new(|cx| Paged::new(page, cx));
        let landed = cx.observe(&pages, |_, _, cx| cx.notify());
        self.answered = Some(Listing {
            pages,
            _landed: landed,
        });
    }

    pub(crate) fn more_answered(&mut self, cx: &mut Context<Self>) {
        if let Some(pages) = self.answered_pages() {
            pages.update(cx, |pages, cx| {
                let held = pages.rows().len();
                pages.show(held..held + 1, cx);
            });
        }
    }

    pub(crate) fn open_answered_at(&mut self, at: usize, cx: &mut Context<Self>) {
        self.answered_cursor = at;
        let opened = self.answered_pages().and_then(|pages| {
            pages.read(|pages| {
                (pages.rows().get(at)).map(|answer| (answer.channel_id.clone(), answer.answer.seq))
            })
        });
        if let Some((room, seq)) = opened {
            self.open_in_chat(&room, seq, cx);
        }
    }
}
