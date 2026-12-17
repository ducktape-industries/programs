//! What the sidebar asks of a page (`host.act_asks`): a rename puts the caret in the page's title, a
//! delete asks the page's own question first. Each is answered once on `host.acted`.
use pages::PageId;
use view::act::Acting;
use view::methods::ActAsk;
use view::prelude::*;

use crate::Pages;
use crate::words;

/// An act the sidebar asked of a page, held until it is answered.
pub(crate) enum Act {
    /// Asked of a page still being read: taken once, when that page shows.
    Loading(PageId, String, Acting),
    /// A delete the page's own question holds until it is confirmed or let go.
    Confirming(PageId, Acting),
}

impl Act {
    fn waits_for(&self, page: PageId) -> bool {
        matches!(self, Act::Loading(held, ..) if *held == page)
    }
}

impl Pages {
    pub(crate) fn act_asked(&mut self, ask: ActAsk, cx: &mut Context<Self>) {
        let acting = Acting::new(cx.host().clone(), ask.ask);
        let Ok(page) = ask.item.parse::<PageId>() else {
            return acting.refused(words::NOT_A_PAGE.into());
        };
        if let Some(Act::Confirming(..)) = self.acting.take() {
            self.removing = false;
        }
        match (self.doc.as_ref()).is_some_and(|doc| doc.page.id == page) {
            true => self.act_on(page, ask.action, acting, cx),
            false => {
                self.open(page, cx);
                self.acting = Some(Act::Loading(page, ask.action, acting));
            }
        }
    }

    pub(crate) fn take_act(&mut self, cx: &mut Context<Self>) {
        let Some(shown) = self.doc.as_ref().map(|doc| doc.page.id) else {
            return;
        };
        let held = self.acting.take_if(|act| act.waits_for(shown));
        if let Some(Act::Loading(page, action, acting)) = held {
            self.act_on(page, action, acting, cx);
        }
    }

    pub(crate) fn act_unread(&mut self, page: PageId, said: String) {
        if let Some(Act::Loading(.., acting)) = self.acting.take_if(|act| act.waits_for(page)) {
            acting.refused(said.clone());
        }
        self.note = Some(said);
    }

    pub(crate) fn leave_acts(&mut self, page: PageId) {
        if (self.acting.as_ref()).is_some_and(|act| !act.waits_for(page)) {
            self.acting = None;
        }
    }

    pub(crate) fn let_delete_go(&mut self) {
        self.removing = false;
        if let Some(Act::Confirming(..)) = self.acting {
            self.acting = None;
        }
    }

    pub(crate) fn confirmed_act(&mut self, page: PageId) -> Option<Acting> {
        let held =
            (self.acting).take_if(|act| matches!(act, Act::Confirming(held, _) if *held == page));
        match held {
            Some(Act::Confirming(_, acting)) => Some(acting),
            _ => None,
        }
    }

    fn act_on(&mut self, page: PageId, action: String, acting: Acting, cx: &mut Context<Self>) {
        match (action.as_str(), self.may_remove()) {
            ("rename", _) => {
                self.focus = Some(pages::TITLE);
                self.pending_focus = Some(pages::TITLE);
                acting.done();
            }
            ("delete", true) => {
                self.removing = true;
                self.acting = Some(Act::Confirming(page, acting));
            }
            ("delete", false) => acting.refused(words::ONLY_ITS_KEEPER_DELETES.into()),
            (other, _) => acting.refused(format!("Pages has no {other}.")),
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use view::methods::{ActAnswer, ActAsk, Acted, AnswerActed, Submit, WatchActAsks};
    use view::testing::{StreamSender, TestAppContext};

    use crate::Pages;
    use crate::doc::Doc;
    use crate::sync::{Sync, Tree};

    fn doc() -> Doc {
        let block = |id, kind, text: &str, pos| pages::PageBlock {
            id,
            parent: None,
            pos: vec![pos],
            kind,
            text: text.into(),
            marks: Vec::new(),
            checked: false,
            rev: 1,
            by: 15,
        };
        let page = pages::Page {
            id: 1,
            place: pages::Place::Shared,
            parent: None,
            by: 15,
            made: 0,
            seq: 0,
        };
        let tree = Tree::of(vec![
            block(pages::TITLE, pages::Kind::Title, "Plan", 1),
            block(2, pages::Kind::Paragraph, "words", 2),
        ]);
        Doc::of(page, Sync::of(1, 0, tree), 100)
    }

    fn opened(
        cx: &mut TestAppContext,
        me: u64,
    ) -> (view::Entity<Pages>, StreamSender<WatchActAsks>) {
        opened_reading(cx, me, true)
    }

    fn opened_reading(
        cx: &mut TestAppContext,
        me: u64,
        reads: bool,
    ) -> (view::Entity<Pages>, StreamSender<WatchActAsks>) {
        let host = cx.host();
        if reads {
            host.never::<view::methods::Query<pages::Pages>>();
        } else {
            host.handle::<view::methods::Query<pages::Pages>>(|_| {
                Err(view::host::malformed("unreadable".to_owned()))
            });
        }
        host.never::<view::methods::Query<identity::Identity>>();
        host.never::<view::methods::Query<chat::Chat>>();
        host.handle::<Submit<pages::Pages>>(|_| Ok(view::testing::applied(Vec::new())));
        let asks = host.stream::<WatchActAsks>();
        let pages = cx.open::<Pages>();
        cx.simulate_resize(1400., 1000.);
        cx.update(&pages, |view, _, cx| {
            view.me = Some(me);
            view.doc = Some(doc());
            cx.notify();
        });
        cx.run_until_parked();
        (pages, asks)
    }

    fn ask(ask: u64, action: &str) -> ActAsk {
        ask_of(ask, "1", action)
    }

    fn ask_of(ask: u64, item: &str, action: &str) -> ActAsk {
        ActAsk {
            ask,
            item: item.into(),
            action: action.into(),
        }
    }

    fn answers(cx: &TestAppContext) -> Vec<ActAnswer> {
        cx.host().requests::<AnswerActed>()
    }

    #[test]
    fn a_rename_puts_the_caret_in_the_pages_title() {
        let mut cx = TestAppContext::new();
        let (pages, asks) = opened(&mut cx, 15);
        asks.send(ask(1, "rename"));
        cx.run_until_parked();
        assert_eq!(pages.read(|view| view.focus), Some(pages::TITLE));
        assert_eq!(
            answers(&cx),
            [ActAnswer {
                ask: 1,
                outcome: Acted::Done
            }]
        );
    }

    #[test]
    fn a_delete_asks_the_pages_question_and_is_answered_by_the_removal() {
        let mut cx = TestAppContext::new();
        let (_pages, asks) = opened(&mut cx, 15);
        asks.send(ask(2, "delete"));
        cx.run_until_parked();
        assert!(cx.find("pages-remove-confirm").is_some());
        assert!(
            answers(&cx).is_empty(),
            "nothing is removed before the answer"
        );
        cx.simulate_click("pages-remove-confirm");
        cx.run_until_parked();
        assert!(matches!(
            cx.host().requests::<Submit<pages::Pages>>().as_slice(),
            [pages::Op::RemovePage { page: 1 }]
        ));
        assert_eq!(
            answers(&cx),
            [ActAnswer {
                ask: 2,
                outcome: Acted::Done
            }]
        );
    }

    #[test]
    fn a_delete_let_go_is_cancelled_and_one_asked_of_another_keepers_page_is_refused() {
        let mut cx = TestAppContext::new();
        let (_pages, asks) = opened(&mut cx, 15);
        asks.send(ask(3, "delete"));
        cx.run_until_parked();
        cx.simulate_click("pages-remove-cancel");
        cx.run_until_parked();
        assert_eq!(
            answers(&cx),
            [ActAnswer {
                ask: 3,
                outcome: Acted::Cancelled
            }]
        );

        let mut cx = TestAppContext::new();
        let (_pages, asks) = opened(&mut cx, 16);
        asks.send(ask(4, "delete"));
        cx.run_until_parked();
        let answered = answers(&cx);
        assert!(
            matches!(
                answered.as_slice(),
                [ActAnswer {
                    ask: 4,
                    outcome: Acted::Refused(_)
                }]
            ),
            "{answered:?}"
        );
        assert!(cx.host().requests::<Submit<pages::Pages>>().is_empty());
    }

    #[test]
    fn a_delete_left_for_another_page_is_cancelled_and_not_asked_again_on_return() {
        let mut cx = TestAppContext::new();
        let (pages, asks) = opened(&mut cx, 15);
        asks.send(ask(8, "delete"));
        cx.run_until_parked();
        assert!(cx.find("pages-remove-confirm").is_some());
        cx.update(&pages, |view, _, cx| view.visit(2, cx));
        cx.run_until_parked();
        cx.update(&pages, |view, _, cx| {
            view.doc = Some(doc());
            view.take_act(cx);
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.find("pages-remove-confirm").is_none());
        assert_eq!(
            answers(&cx),
            [ActAnswer {
                ask: 8,
                outcome: Acted::Cancelled
            }]
        );
    }

    #[test]
    fn an_act_on_a_page_that_cannot_be_read_is_refused() {
        let mut cx = TestAppContext::new();
        let (_pages, asks) = opened_reading(&mut cx, 15, false);
        asks.send(ask_of(9, "2", "delete"));
        cx.run_until_parked();
        let answered = answers(&cx);
        assert!(
            matches!(
                answered.as_slice(),
                [ActAnswer {
                    ask: 9,
                    outcome: Acted::Refused(_)
                }]
            ),
            "{answered:?}"
        );
    }
}
