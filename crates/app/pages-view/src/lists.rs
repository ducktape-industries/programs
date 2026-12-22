//! Pages' notifier: it posts no notices, answers `notify.lists` and `notify.titles` with the pages
//! each place holds, kept while an ask is open, and `notify.items_of` with the page each asked
//! address belongs to. Where a page sits is the workspace's.
use std::collections::BTreeMap;

use pages_contract::Place;
use view::Notifier;
use view::methods::{
    AnswerItemsOf, AnswerList, AnswerTitles, HostSession, ItemsOfAnswer, ListAsks, ListRow,
    TitleAsks, WatchItemsOfAsks, WatchListAsks, WatchTitleAsks, refusal,
};
use view::prelude::*;

use crate::{places, words};

/// Pages' notifier: the session's account, the open list and title asks, and the pages they are
/// answered from.
#[derive(Default)]
pub struct PagesLists {
    account: Option<Option<u64>>,
    asks: ListAsks,
    title_asks: TitleAsks,
    rows: Reread<Vec<ListRow>>,
}

impl Notifier for PagesLists {
    const NAME: &'static str = "Pages";
    const CAPABILITIES: &'static [Capability] =
        &[Capability::Program, Capability::Host, Capability::Notify];

    fn new(cx: &mut Context<Self>) -> Self {
        cx.follow::<HostSession>((), |lists, session, cx| match session {
            Ok(session) if lists.account != Some(session.account) => {
                lists.account = Some(session.account);
                lists.rows = Reread::default();
                lists.asked(cx);
            }
            Ok(_) => {}
            Err(refusal) => cx
                .host()
                .log(format!("Pages: the session refused: {refusal}")),
        })
        .detach();
        cx.follow::<WatchListAsks>((), |lists, asked, cx| match asked {
            Ok(asked) => {
                lists.asks.heard(asked);
                lists.asked(cx);
            }
            Err(refusal) => cx
                .host()
                .log(format!("Pages: the list asks refused: {refusal}")),
        })
        .detach();
        cx.follow::<WatchTitleAsks>((), |lists, asked, cx| match asked {
            Ok(asked) => {
                lists.title_asks.heard(asked);
                lists.asked(cx);
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => cx
                .host()
                .log(format!("Pages: the title asks refused: {refused}")),
        })
        .detach();
        cx.follow::<WatchItemsOfAsks>((), |_, asked, cx| match asked {
            Ok(asked) => {
                if let Some(answer) = ItemsOfAnswer::to(&asked, &crate::page::item_of) {
                    cx.host().notify::<AnswerItemsOf>(answer);
                }
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => cx
                .host()
                .log(format!("Pages: the item asks refused: {refused}")),
        })
        .detach();
        Self::default()
    }
}

impl PagesLists {
    fn asked(&mut self, cx: &mut Context<Self>) {
        let nothing_asked = self.asks.is_empty() & self.title_asks.is_empty();
        if nothing_asked {
            self.rows = Reread::default();
            return;
        }
        match self.rows.is_idle() {
            true => self.read(cx),
            false => self.answer(cx),
        }
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.account else {
            return;
        };
        cx.reread_then(
            self,
            |lists| &mut lists.rows,
            |_, reading| rows(reading.host(), account),
            Self::read,
            Self::answer,
        );
    }

    fn answer(&mut self, cx: &mut Context<Self>) {
        let (lists, titles) = match (self.rows.ready(), self.rows.failed()) {
            (Some(rows), _) => {
                let titled: BTreeMap<&str, &str> = (rows.iter())
                    .map(|row| (row.item.as_str(), row.title.as_str()))
                    .collect();
                let title = |item: &str| titled.get(item).map(|title| (*title).to_owned());
                let lists = self.asks.answers(Ok(rows.as_slice()));
                (lists, self.title_asks.answers(&title))
            }
            (None, Some(refusal)) => {
                let why = refusal.to_string();
                (self.asks.answers(Err(why.as_str())), Vec::new())
            }
            (None, None) => return,
        };
        let host = cx.host();
        for answer in lists {
            host.notify::<AnswerList>(answer);
        }
        for answer in titles {
            host.notify::<AnswerTitles>(answer);
        }
    }
}

async fn rows(host: Host, account: Option<u64>) -> Result<Vec<ListRow>, Error> {
    let mut pages = places::titled(host.clone(), Place::Shared).await?;
    if let Some(me) = account {
        pages.extend(places::titled(host, Place::Home(me)).await?);
    }
    let rows = pages.into_iter().map(|titled| ListRow {
        item: titled.page.to_string(),
        title: words::shown_title(&titled.title),
    });
    Ok(rows.collect())
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use pages::{PageRows, Place, Query, Reply, Titled};
    use view::methods::{
        AnswerList, AnswerTitles, HostSession, ListAsked, ListRow, Listing, Session, TitleAnswer,
        TitleAsked, WatchListAsks, WatchTitleAsks,
    };
    use view::testing::TestNotifier;

    use super::PagesLists;
    use crate::words;

    fn titled(page: u64, title: &str) -> Titled {
        Titled {
            page,
            title: title.to_owned(),
        }
    }

    fn row(item: &str, title: &str) -> ListRow {
        ListRow {
            item: item.to_owned(),
            title: title.to_owned(),
        }
    }

    #[test]
    fn an_items_of_ask_is_told_the_page_each_address_belongs_to() {
        let mut notifier = TestNotifier::<PagesLists>::new();
        let host = notifier.host();
        let asks = host.stream::<view::methods::WatchItemsOfAsks>();
        notifier.start();
        asks.send(TitleAsked::Open {
            ask: 6,
            items: vec!["7/2".into(), "7".into(), "room".into()],
        });
        notifier.run_until_parked();
        let belongs = |address: &str, item: &str| view::methods::ItemOf {
            address: address.into(),
            item: item.into(),
        };
        assert_eq!(
            host.requests::<view::methods::AnswerItemsOf>(),
            [view::methods::ItemsOfAnswer {
                ask: 6,
                rows: vec![belongs("7/2", "7"), belongs("7", "7"), belongs("room", "")],
            }]
        );
    }

    #[test]
    fn a_title_ask_is_told_each_page_as_its_window_titles_it_then_only_the_titles_that_moved() {
        let shared = Rc::new(RefCell::new(vec![titled(7, "Spec"), titled(8, "")]));
        let mut notifier = TestNotifier::<PagesLists>::new();
        let host = notifier.host();
        let read = shared.clone();
        host.handle::<view::methods::Query<pages::Pages>>(move |query| {
            let items = match query {
                Query::Titles {
                    place: Place::Shared,
                    ..
                } => read.borrow().clone(),
                Query::Titles { .. } => Vec::new(),
                _ => return Err(view::host::malformed("not asked in this test".to_owned())),
            };
            Ok(Reply::Titles(PageRows { items, next: None }))
        });
        let node = host.stand::<pages::Pages>();
        let list_asks = host.stream::<WatchListAsks>();
        let title_asks = host.stream::<WatchTitleAsks>();
        notifier.start();
        host.stream::<HostSession>().send(Session {
            account: Some(15),
            ..Session::default()
        });
        notifier.run_until_parked();
        title_asks.send(TitleAsked::Open {
            ask: 1,
            items: vec!["7".into(), "8".into(), "9".into()],
        });
        list_asks.send(ListAsked::Open { ask: 2, limit: 10 });
        notifier.run_until_parked();
        let both = vec![row("7", "Spec"), row("8", words::UNTITLED)];
        assert_eq!(
            host.requests::<AnswerTitles>(),
            [TitleAnswer {
                ask: 1,
                rows: both.clone(),
            }],
            "an untitled page is told as its window titles it, and a page pages does not hold is not told"
        );
        let listing = host
            .requests::<AnswerList>()
            .pop()
            .map(|answer| answer.listing);
        let Some(Listing::Page(page)) = listing else {
            panic!("no page listed: {listing:?}");
        };
        assert_eq!(page.rows, both, "the list rows carry the same titles");

        shared.borrow_mut()[0] = titled(7, "Spec, shipped");
        node.moved();
        notifier.run_until_parked();
        assert_eq!(
            host.requests::<AnswerTitles>().last(),
            Some(&TitleAnswer {
                ask: 1,
                rows: vec![row("7", "Spec, shipped")],
            })
        );
    }
}
