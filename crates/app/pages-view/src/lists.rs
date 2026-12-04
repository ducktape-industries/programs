//! Pages' notifier: it posts no notices, and answers `notify.lists` and `notify.titles` with the
//! pages the trees hold, everyone's then the reader's own, in reading order, each tree a standing
//! question while an ask is open.
use std::collections::BTreeMap;

use pages::Listed;
use view::methods::{
    AnswerList, AnswerTitles, HostSession, ListAsks, ListRow, TitleAsks, WatchListAsks,
    WatchTitleAsks, refusal,
};
use view::prelude::*;
use view::{LiveAll, Notifier};

use pages::Place;

use crate::{store, words};

/// Pages' notifier: the session's account, the open list and title asks, and the list as last read.
#[derive(Default)]
pub struct PagesLists {
    account: Option<Option<u64>>,
    asks: ListAsks,
    title_asks: TitleAsks,
    shared: LiveAll<Listed>,
    home: LiveAll<Listed>,
    trees: Trees,
    rows: Option<Result<Vec<ListRow>, String>>,
}

#[derive(Default)]
struct Trees {
    shared: Option<Result<Vec<Listed>, String>>,
    home: Option<Result<Vec<Listed>, String>>,
}

impl Notifier for PagesLists {
    const NAME: &'static str = "Pages";
    const CAPABILITIES: &'static [Capability] =
        &[Capability::Program, Capability::Host, Capability::Notify];

    fn new(cx: &mut Context<Self>) -> Self {
        cx.follow::<HostSession>((), |lists, session, cx| match session {
            Ok(session) if lists.account != Some(session.account) => {
                lists.account = Some(session.account);
                lists.moved(cx);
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
        Self::default()
    }
}

impl PagesLists {
    fn asked(&mut self, cx: &mut Context<Self>) {
        let nothing_asked = self.asks.is_empty() & self.title_asks.is_empty();
        if nothing_asked {
            return self.let_go();
        }
        self.stand(cx);
        self.answer(cx);
    }

    fn moved(&mut self, cx: &mut Context<Self>) {
        self.let_go();
        self.asked(cx);
    }

    fn let_go(&mut self) {
        self.shared = LiveAll::default();
        self.home = LiveAll::default();
        self.trees = Trees::default();
        self.rows = None;
    }

    fn stand(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.account else {
            return;
        };
        cx.live_all(
            self,
            |lists| &mut lists.shared,
            |after| tree(Place::Shared, after),
            |lists, listed, cx| lists.tree_landed(false, listed, cx),
            |lists, cx| lists.read_tree(Place::Shared, false, cx),
        );
        if let Some(me) = account {
            cx.live_all(
                self,
                |lists| &mut lists.home,
                move |after| tree(Place::Home(me), after),
                |lists, listed, cx| lists.tree_landed(true, listed, cx),
                move |lists, cx| lists.read_tree(Place::Home(me), true, cx),
            );
        }
    }

    fn read_tree(&mut self, place: Place, home: bool, cx: &mut Context<Self>) {
        let host = cx.host();
        let read = async move { host.query_all(|after| tree(place.clone(), after)).await };
        cx.land(read, move |lists, listed, cx| {
            lists.tree_landed(home, listed, cx)
        })
        .detach();
    }

    fn tree_landed(
        &mut self,
        home: bool,
        listed: Result<Vec<Listed>, Error>,
        cx: &mut Context<Self>,
    ) {
        let listed = Some(listed.map_err(|refusal| refusal.to_string()));
        match home {
            true => self.trees.home = listed,
            false => self.trees.shared = listed,
        }
        self.rows = self.rows_of();
        self.answer(cx);
    }

    fn rows_of(&self) -> Option<Result<Vec<ListRow>, String>> {
        let shared = self.trees.shared.clone()?;
        let home = match self.account {
            Some(Some(_)) => self.trees.home.clone()?,
            _ => Ok(Vec::new()),
        };
        let (shared, home) = match (shared, home) {
            (Ok(shared), Ok(home)) => (shared, home),
            (Err(why), _) | (_, Err(why)) => return Some(Err(why)),
        };
        let mut found = store::in_reading_order(shared);
        found.extend(store::in_reading_order(home));
        let rows = found.into_iter().map(|found| ListRow {
            item: found.page.to_string(),
            title: words::shown_title(&found.title),
        });
        Some(Ok(rows.collect()))
    }

    fn answer(&mut self, cx: &mut Context<Self>) {
        let (lists, titles) = match &self.rows {
            Some(Ok(rows)) => {
                let titled: BTreeMap<&str, &str> = (rows.iter())
                    .map(|row| (row.item.as_str(), row.title.as_str()))
                    .collect();
                let title = |item: &str| titled.get(item).map(|title| (*title).to_owned());
                let lists = self.asks.answers(Ok(rows.as_slice()));
                (lists, self.title_asks.answers(&title))
            }
            Some(Err(why)) => (self.asks.answers(Err(why.as_str())), Vec::new()),
            None => return,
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

fn tree(place: Place, after: Option<Vec<u8>>) -> pages::ask::Tree {
    pages::ask::Tree {
        place,
        list: pages::PageRequest {
            after,
            ..pages::PageRequest::every()
        },
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use pages::{Listed, PageResponse, Place, Query, Reply};
    use view::methods::{
        AnswerList, AnswerTitles, HostSession, ListAsked, ListRow, Listing, Session, TitleAnswer,
        TitleAsked, WatchListAsks, WatchTitleAsks,
    };
    use view::testing::TestNotifier;

    use super::PagesLists;
    use crate::words;

    fn listed(page: u64, title: &str) -> Listed {
        Listed {
            page: pages::Page {
                id: page,
                place: Place::Shared,
                parent: None,
                by: 15,
                made: 3,
                seq: 0,
            },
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
    fn a_title_ask_is_told_each_page_as_its_window_titles_it_then_only_the_titles_a_change_moved() {
        let shared = Rc::new(RefCell::new(vec![listed(7, "Spec"), listed(8, "")]));
        let mut notifier = TestNotifier::<PagesLists>::new();
        let host = notifier.host();
        let read = shared.clone();
        host.handle::<view::methods::Query<pages::Pages>>(move |query| {
            let items = match query {
                Query::Tree {
                    place: Place::Shared,
                    ..
                } => read.borrow().clone(),
                Query::Tree { .. } => Vec::new(),
                _ => return Err(view::host::malformed("not asked in this test".to_owned())),
            };
            Ok(Reply::Pages(PageResponse {
                height: 3,
                items,
                next: None,
            }))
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

        shared.borrow_mut()[0] = listed(7, "Spec, shipped");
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
