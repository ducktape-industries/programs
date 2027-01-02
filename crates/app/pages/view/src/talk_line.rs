//! What people say of the page as a whole, in short, and the line under its title that shows it
//! (`crate::ui::talk_line`): who wrote, how many messages and the newest, or that nobody has yet.
use messaging_trait::{Address, Gist};
use view::prelude::*;

use crate::offer::is_blank;
use crate::{Pages, Side};

pub(crate) const COUNTED: u64 = 100;

const FACES: u64 = 3;

/// What stands in the room kept under the title.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum TalkLine {
    Empty,
    Asks,
    Said(Gist),
}

impl Pages {
    pub(crate) fn settle_gist(&mut self, cx: &mut Context<Self>) {
        let shown = self.shown_page().filter(|_| !self.in_a_card);
        let Some((page, _)) = shown.zip(self.me) else {
            return;
        };
        cx.stand(
            self,
            |view| &mut view.open_page.talk.gist,
            messaging_trait::ask::Gist {
                at: Address::of(pages_contract::discussed::resource(page)),
                count: COUNTED,
                writers: FACES,
            },
            |gist| gist.read(),
            |_, _| {},
        );
    }

    pub(crate) fn messages(&self) -> Option<u64> {
        let gist = self.open_page.talk.gist.ready()?.as_ref()?;
        Some(gist.count)
    }

    pub(crate) fn talk_line(&self) -> Option<TalkLine> {
        let doc = self.doc.as_ref().filter(|_| !self.only_reads())?;
        let gist = self.open_page.talk.gist.ready().and_then(Option::as_ref);
        let asks = self.lets_anyone_in() & !is_blank(doc);
        Some(match gist {
            Some(gist) if gist.count > 0 => TalkLine::Said(gist.clone()),
            Some(_) if asks => TalkLine::Asks,
            _ => TalkLine::Empty,
        })
    }

    pub(crate) fn open_talk(&mut self, cx: &mut Context<Self>) {
        self.open_page.talk.cancel_jump();
        self.open_page.talk.asks_for_words = false;
        if self.messages() == Some(0) {
            self.pressed_to_write();
        }
        self.side = Side::Discussion;
        cx.notify();
    }
}
