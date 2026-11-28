//! Pages' notifier: it posts no notices, and answers `notify.lists` and `notify.titles` with the
//! pages the view's trees hold, everyone's then the reader's own, in reading order (`store::tree`),
//! read again as pages moves while an ask is open.
use std::collections::BTreeMap;

use view::Notifier;
use view::methods::{
    AnswerList, AnswerTitles, HostSession, ListAsks, ListRow, TitleAsks, WatchListAsks,
    WatchTitleAsks, refusal,
};
use view::prelude::*;

use pages::Place;

use crate::{store, words};

/// Pages' notifier: the session's account, the open list and title asks, and the list as last read.
#[derive(Default)]
pub struct PagesLists {
    account: Option<Option<u64>>,
    asks: ListAsks,
    title_asks: TitleAsks,
    rows: Option<Result<Vec<ListRow>, String>>,
    reading: bool,
    again: bool,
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
        cx.follow::<Changes<pages::Pages>>((), |lists, change, cx| match change {
            Ok(_) => lists.moved(cx),
            Err(refusal) => cx
                .host()
                .log(format!("Pages: pages' live heads refused: {refusal}")),
        })
        .detach();
        Self::default()
    }
}

impl PagesLists {
    fn asked(&mut self, cx: &mut Context<Self>) {
        match self.rows {
            Some(_) => self.answer(cx),
            None => self.read(cx),
        }
    }

    fn moved(&mut self, cx: &mut Context<Self>) {
        self.rows = None;
        self.read(cx);
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.account else {
            return;
        };
        let nothing_asked = self.asks.is_empty() & self.title_asks.is_empty();
        if nothing_asked {
            return;
        }
        if self.reading {
            self.again = true;
            return;
        }
        self.reading = true;
        let host = cx.host();
        let read = async move { rows(&host, account).await };
        cx.land(read, move |lists, read, cx| {
            lists.reading = false;
            let current = lists.account == Some(account);
            if current {
                lists.rows = Some(read.map_err(|refusal| refusal.to_string()));
                lists.answer(cx);
            }
            if std::mem::take(&mut lists.again) || !current {
                lists.read(cx);
            }
        })
        .detach();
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

async fn rows(host: &Host, account: Option<u64>) -> Result<Vec<ListRow>, Error> {
    let mut found = store::tree(host.clone(), Place::Shared).await?;
    if let Some(account) = account {
        found.extend(store::tree(host.clone(), Place::Home(account)).await?);
    }
    Ok(found
        .into_iter()
        .map(|found| ListRow {
            item: found.page.to_string(),
            title: words::shown_title(&found.title),
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use pages::{Listed, PageResponse, Place, Query, Reply};
    use view::methods::{
        AnswerList, AnswerTitles, Change, Changes, HostSession, ListAsked, ListRow, Listing,
        Session, TitleAnswer, TitleAsked, WatchListAsks, WatchTitleAsks,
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
        let changes = host.stream::<Changes<pages::Pages>>();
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
        changes.send(Some(Change {
            height: 4,
            keys: Vec::new(),
        }));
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
