//! Pages' notifier: it posts no notices, answers `notify.lists` with the first pages of the places,
//! as many as the widest ask shows, `notify.titles` with the titles of the pages asked,
//! `notify.endings` with those of them the reader has no more, and `notify.items_of` with the page
//! each asked address belongs to.
use std::collections::{BTreeMap, BTreeSet};

use pages_contract::{PageId, PageRequest, Place};
use view::Notifier;
use view::methods::{
    AnswerEnded, AnswerItemsOf, AnswerList, AnswerTitles, EndingAsks, HostSession, ItemsOfAnswer,
    ListAsks, ListRow, TitleAsks, TitleRead, WatchEndingAsks, WatchItemsOfAsks, WatchListAsks,
    WatchTitleAsks, refusal,
};
use view::prelude::*;

use crate::{places, words};

/// Pages' notifier: the session's account, the open list, title and ending asks, the first pages the
/// lists show and the title of each page the others name, none where the reader has no such page.
#[derive(Default)]
pub struct PagesLists {
    account: Option<Option<u64>>,
    asks: ListAsks,
    title_asks: TitleAsks,
    ending_asks: EndingAsks,
    rows: Reread<Vec<ListRow>>,
    titles: Reread<BTreeMap<String, Option<String>>>,
}

impl Notifier for PagesLists {
    const NAME: &'static str = crate::sentences::pages.english();
    const CAPABILITIES: &'static [Capability] =
        &[Capability::Program, Capability::Host, Capability::Notify];

    fn new(cx: &mut Context<Self>) -> Self {
        cx.follow::<HostSession>((), |lists, session, cx| match session {
            Ok(session) if lists.account != Some(session.account) => {
                lists.account = Some(session.account);
                lists.rows = Reread::default();
                lists.titles = Reread::default();
                lists.read_rows(cx);
                lists.read_titles(cx);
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
                lists.answer_lists(cx);
                lists.read_rows(cx);
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refusal) => cx
                .host()
                .log(format!("Pages: the list asks refused: {refusal}")),
        })
        .detach();
        cx.follow::<WatchTitleAsks>((), |lists, asked, cx| match asked {
            Ok(asked) => {
                lists.title_asks.heard(asked);
                lists.answer_titles(cx);
                lists.read_titles(cx);
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => cx
                .host()
                .log(format!("Pages: the title asks refused: {refused}")),
        })
        .detach();
        cx.follow::<WatchEndingAsks>((), |lists, asked, cx| match asked {
            Ok(asked) => {
                lists.ending_asks.heard(asked);
                lists.answer_titles(cx);
                lists.read_titles(cx);
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => cx
                .host()
                .log(format!("Pages: the ending asks refused: {refused}")),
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
    fn read_rows(&mut self, cx: &mut Context<Self>) {
        let asked = self.account.filter(|_| !self.asks.is_empty());
        let Some(account) = asked else {
            self.rows = Reread::default();
            return;
        };
        cx.reread_then(
            self,
            |lists| &mut lists.rows,
            |lists, reading| {
                let one_past = lists.asks.widest() as usize + 1;
                rows(reading.host(), account, one_past)
            },
            Self::read_rows,
            Self::answer_lists,
        );
    }

    fn read_titles(&mut self, cx: &mut Context<Self>) {
        if self.account.is_none() {
            return;
        }
        let mut asked = self.title_asks.items();
        asked.extend(self.ending_asks.items());
        if asked.is_empty() {
            self.titles = Reread::default();
            return;
        }
        cx.reread_then(
            self,
            |lists| &mut lists.titles,
            |_, reading| titles_of(reading.host(), asked),
            Self::read_titles,
            Self::answer_titles,
        );
    }

    fn answer_lists(&mut self, cx: &mut Context<Self>) {
        let answers = match (self.rows.ready(), self.rows.failed()) {
            (Some(rows), _) => self.asks.answers(Ok(rows.as_slice())),
            (None, Some(refusal)) => self.asks.answers(Err(&view::design::sentence(refusal))),
            (None, None) => return,
        };
        let host = cx.host();
        for answer in answers {
            host.notify::<AnswerList>(answer);
        }
    }

    fn answer_titles(&mut self, cx: &mut Context<Self>) {
        let Self {
            title_asks,
            ending_asks,
            titles,
            ..
        } = self;
        let refused = titles.refused().or(titles.failed());
        if let Some(refusal) = refused {
            cx.host()
                .log(format!("Pages: the titles asked refused: {refusal}"));
        }
        let titles = titles.ready();
        let title = |item: &str| TitleRead::of(titles, item);
        let has_ended = |item: &str| {
            let names_a_page = item.parse::<PageId>().is_ok();
            let is_untitled = title(item).is_untitled()?;
            Some(names_a_page & is_untitled)
        };
        let host = cx.host();
        for answer in title_asks.answers(&title) {
            host.notify::<AnswerTitles>(answer);
        }
        for answer in ending_asks.answers(&has_ended) {
            host.notify::<AnswerEnded>(answer);
        }
    }
}

async fn rows(host: Host, account: Option<u64>, limit: usize) -> Result<Vec<ListRow>, Error> {
    let places = [Some(Place::Shared), account.map(Place::Home)];
    let mut rows = Vec::new();
    for place in places.into_iter().flatten() {
        let mut after = None;
        while rows.len() < limit {
            let titled = host
                .query(pages_contract::ask::Titles {
                    place: place.clone(),
                    list: PageRequest::resume(after, (limit - rows.len()) as u64),
                })
                .await?;
            rows.extend(titled.items.into_iter().map(|titled| ListRow {
                item: titled.page.to_string(),
                title: words::shown_title(&titled.title),
                ..ListRow::default()
            }));
            after = titled.next;
            if after.is_none() {
                break;
            }
        }
    }
    Ok(rows)
}

async fn titles_of(
    host: Host,
    items: BTreeSet<String>,
) -> Result<BTreeMap<String, Option<String>>, Error> {
    let asked: BTreeMap<PageId, String> = (items.iter())
        .filter_map(|item| Some((item.parse().ok()?, item.clone())))
        .collect();
    let pages: Vec<PageId> = asked.keys().copied().collect();
    let held = places::titles(&host, &pages).await?;
    let mut titles: BTreeMap<_, _> = items.into_iter().map(|item| (item, None)).collect();
    for (page, item) in asked {
        let title = match held.get(&page) {
            Some(title) => title.as_str(),
            None if is_the_readers(&host, page).await? => "",
            None => continue,
        };
        titles.insert(item, Some(words::shown_title(title)));
    }
    Ok(titles)
}

async fn is_the_readers(host: &Host, page: PageId) -> Result<bool, Error> {
    match host.query(pages_contract::ask::Page { page }).await {
        Ok(row) => Ok(row.is_some()),
        Err(unread) if unread.code != program::code::UNAUTHORIZED => Err(unread),
        Err(_) => Ok(false),
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use pages::{PageRows, Place, Query, Reply, Titled};
    use view::methods::{
        AnswerEnded, AnswerList, AnswerTitles, EndedAnswer, HostSession, ListAsked, ListRow,
        Listing, Session, TitleAnswer, TitleAsked, WatchEndingAsks, WatchListAsks, WatchTitleAsks,
        refusal,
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
            ..ListRow::default()
        }
    }

    fn made(id: u64) -> pages::Page {
        pages::Page {
            id,
            place: Place::Shared,
            parent: None,
            by: 15,
            made: 0,
            seq: 0,
        }
    }

    fn titles_of(titled: &[Titled], asked: store::labels::LinkPreviews) -> Reply {
        let title = |path: &[String]| {
            let page = titled.iter().find(|row| row.page.to_string() == path[0])?;
            Some(page.title.clone()).filter(|title| !title.is_empty())
        };
        let items = (asked.paths.into_iter()).map(|path| {
            let title = title(&path);
            (path, title)
        });
        Reply::LinkPreviews(pages::PageResponse {
            height: 1,
            items: items.collect(),
            next: None,
        })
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
    fn an_ending_ask_is_told_the_pages_the_reader_has_no_more_and_the_others_keep_their_titles() {
        let deleted = Rc::new(std::cell::Cell::new(false));
        let mut notifier = TestNotifier::<PagesLists>::new();
        let host = notifier.host();
        let gone = deleted.clone();
        host.handle::<view::methods::Query<pages::Pages>>(move |query| match query {
            Query::LinkPreviews(asked) => Ok(titles_of(&[titled(7, "Spec")], asked)),
            Query::Page { page: 8 } => Ok(Reply::Page((!gone.get()).then(|| made(8)))),
            Query::Page { page: 9 } => Err(view::host::Error::new(
                program::code::UNAUTHORIZED,
                "page 9 is kept by its owner",
            )),
            _ => Err(view::host::malformed("not asked in this test".to_owned())),
        });
        let node = host.stand::<pages::Pages>();
        let (title_asks, ending_asks) = (
            host.stream::<WatchTitleAsks>(),
            host.stream::<WatchEndingAsks>(),
        );
        notifier.start();
        let asked = |ask: u64| TitleAsked::Open {
            ask,
            items: ["7", "8", "9", "room"].map(str::to_owned).to_vec(),
        };
        title_asks.send(asked(1));
        ending_asks.send(asked(2));
        notifier.run_until_parked();
        let ended = || host.requests::<AnswerEnded>();
        assert!(ended().is_empty(), "nobody is seated yet");

        host.stream::<HostSession>().send(Session {
            account: Some(15),
            ..Session::default()
        });
        notifier.run_until_parked();
        let told = |items: &[&str]| EndedAnswer {
            ask: 2,
            items: items.iter().map(|item| (*item).to_owned()).collect(),
        };
        assert_eq!(ended(), [told(&["9"])]);
        assert_eq!(
            host.requests::<AnswerTitles>(),
            [TitleAnswer {
                ask: 1,
                rows: vec![row("7", "Spec"), row("8", words::UNTITLED.said())],
            }]
        );
        deleted.set(true);
        node.moved();
        notifier.run_until_parked();
        assert_eq!(ended(), [told(&["9"]), told(&["8", "9"])]);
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
                Query::LinkPreviews(asked) => return Ok(titles_of(&read.borrow(), asked)),
                Query::Page { page } => return Ok(Reply::Page((page == 8).then(|| made(page)))),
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
        let both = vec![row("7", "Spec"), row("8", words::UNTITLED.said())];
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

    #[test]
    fn an_app_that_asks_for_no_list_is_no_refusal_to_log() {
        let mut notifier = TestNotifier::<PagesLists>::new();
        let host = notifier.host();
        host.refuse::<WatchListAsks>(refusal::UNKNOWN_REQUEST, "unknown request `notify.lists`");
        notifier.start();
        notifier.run_until_parked();
        let logged = host.requests::<view::methods::HostLog>();
        assert!(logged.is_empty(), "{logged:?}");
    }

    #[test]
    fn a_list_that_does_not_read_says_why_in_the_words_of_the_refusal_alone() {
        let mut notifier = TestNotifier::<PagesLists>::new();
        let host = notifier.host();
        host.refuse::<view::methods::Query<pages::Pages>>("wrong_state", "Pages is starting.");
        let asks = host.stream::<WatchListAsks>();
        notifier.start();
        host.stream::<HostSession>().send(Session {
            account: Some(15),
            ..Session::default()
        });
        asks.send(ListAsked::Open { ask: 2, limit: 3 });
        notifier.run_until_parked();
        let told = host.requests::<AnswerList>().pop();
        let told = told.map(|answer| answer.listing);
        assert_eq!(told, Some(Listing::Failed("Pages is starting.".to_owned())));
    }

    #[test]
    fn a_list_reads_no_page_past_the_widest_it_shows() {
        let mut notifier = TestNotifier::<PagesLists>::new();
        let host = notifier.host();
        host.handle::<view::methods::Query<pages::Pages>>(|query| {
            let Query::Titles { list, .. } = query else {
                return Err(view::host::malformed("not asked in this test".to_owned()));
            };
            let rows = list.limit.expect("a bound");
            let items = (1..=rows).map(|page| titled(page, "Spec")).collect();
            Ok(Reply::Titles(PageRows {
                items,
                next: Some(vec![1]),
            }))
        });
        let asks = host.stream::<WatchListAsks>();
        notifier.start();
        host.stream::<HostSession>().send(Session {
            account: Some(15),
            ..Session::default()
        });
        asks.send(ListAsked::Open { ask: 2, limit: 3 });
        notifier.run_until_parked();
        let asked = host.requests::<view::methods::Query<pages::Pages>>();
        let places: Vec<Place> = (asked.iter())
            .filter_map(|query| match query {
                Query::Titles { place, .. } => Some(place.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(places, [Place::Shared], "the shared pages fill it");
    }
}
