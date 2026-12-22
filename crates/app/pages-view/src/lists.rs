//! Pages' notifier: it posts no notices, answers `notify.lists` and `notify.titles` with the pages
//! each place holds (read whole while an ask is open, then the pages each block wrote alone), and
//! `notify.items_of` with the page each asked address belongs to. Where a page sits is the workspace's.
use std::collections::BTreeMap;

use pages_contract::Place;
use pages_contract::tables::{PAGES, REMOVED};
use view::Notifier;
use view::methods::{
    AnswerItemsOf, AnswerList, AnswerTitles, Change, HostSession, ItemsOfAnswer, ListAsks, ListRow,
    TitleAsks, WatchItemsOfAsks, WatchListAsks, WatchTitleAsks, refusal,
};
use view::prelude::*;

use crate::places::{self, Asked, Held};
use crate::words;

/// Pages' notifier: the session's account, the open list and title asks, each place held while an
/// ask is open, and the list as last read.
#[derive(Default)]
pub struct PagesLists {
    account: Option<Option<u64>>,
    asks: ListAsks,
    title_asks: TitleAsks,
    places: Vec<Held>,
    rows: Option<Result<Vec<ListRow>, String>>,
}

impl Notifier for PagesLists {
    const NAME: &'static str = "Pages";
    const CAPABILITIES: &'static [Capability] =
        &[Capability::Program, Capability::Host, Capability::Notify];

    fn new(cx: &mut Context<Self>) -> Self {
        cx.follow::<HostSession>((), |lists, session, cx| match session {
            Ok(session) if lists.account != Some(session.account) => {
                lists.account = Some(session.account);
                lists.rows = None;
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
        cx.follow_reads::<pages_contract::Contract>(&[&PAGES, &REMOVED], |lists, change, cx| {
            match change {
                Ok(Some(change)) => lists.written(&change, cx),
                Ok(None) => lists.read_places(Held::every, cx),
                Err(refused) => cx
                    .host()
                    .log(format!("Pages: pages' changes refused: {refused}")),
            }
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

    fn let_go(&mut self) {
        self.places.clear();
        self.rows = None;
    }

    fn stand(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.account else {
            return;
        };
        let wanted: Vec<Place> = std::iter::once(Place::Shared)
            .chain(account.map(Place::Home))
            .collect();
        self.places.retain(|held| wanted.contains(&held.place));
        for place in wanted {
            if self.held_mut(&place).is_some() {
                continue;
            }
            let mut held = Held::new(place.clone());
            let asked = held.every();
            self.places.push(held);
            if let Some(asked) = asked {
                self.read_place(place, asked, cx);
            }
        }
    }

    fn held_mut(&mut self, place: &Place) -> Option<&mut Held> {
        self.places.iter_mut().find(|held| held.place == *place)
    }

    fn written(&mut self, change: &Change, cx: &mut Context<Self>) {
        let pages = pages_contract::written::pages(&change.keys);
        if !pages.is_empty() {
            self.read_places(|held| held.heard(&pages), cx);
        }
    }

    fn read_places(&mut self, next: impl Fn(&mut Held) -> Option<Asked>, cx: &mut Context<Self>) {
        let held = self.places.iter_mut();
        let asks: Vec<(Place, Asked)> = held
            .filter_map(|held| Some((held.place.clone(), next(held)?)))
            .collect();
        for (place, asked) in asks {
            self.read_place(place, asked, cx);
        }
    }

    fn read_place(&mut self, place: Place, asked: Asked, cx: &mut Context<Self>) {
        let read = places::read(cx.host(), place.clone(), asked.clone());
        cx.land(read, move |lists, read, cx| {
            if let Err(refused) = &read {
                let refused = format!("Pages: a place's pages refused: {refused}");
                cx.host().log(refused);
            }
            let Some(held) = lists.held_mut(&place) else {
                return;
            };
            let (moved, next) = held.landed(asked, read);
            if moved {
                lists.place_moved(cx);
            }
            if let Some(next) = next {
                lists.read_place(place, next, cx);
            }
        })
        .detach();
    }

    fn place_moved(&mut self, cx: &mut Context<Self>) {
        self.rows = self.rows_of();
        self.answer(cx);
    }

    fn rows_of(&self) -> Option<Result<Vec<ListRow>, String>> {
        self.account?;
        let mut rows = Vec::new();
        for held in &self.places {
            match held.listed()? {
                Ok(listed) => rows.extend(listed.iter().map(|listed| ListRow {
                    item: listed.page.id.to_string(),
                    title: words::shown_title(&listed.title),
                })),
                Err(why) => return Some(Err(why.to_string())),
            }
        }
        Some(Ok(rows))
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
    fn a_title_ask_is_told_each_page_as_its_window_titles_it_then_only_the_titles_a_block_wrote() {
        let shared = Rc::new(RefCell::new(vec![listed(7, "Spec"), listed(8, "")]));
        let mut notifier = TestNotifier::<PagesLists>::new();
        let host = notifier.host();
        let read = shared.clone();
        host.handle::<view::methods::Query<pages::Pages>>(move |query| {
            let held = read.borrow().clone();
            fn page<T>(items: Vec<T>) -> PageResponse<T> {
                PageResponse {
                    height: 3,
                    items,
                    next: None,
                }
            }
            Ok(match query {
                Query::Placed {
                    place: Place::Shared,
                    ..
                } => Reply::Pages(page(held)),
                Query::Placed { .. } => Reply::Pages(page(Vec::new())),
                Query::PagesOf {
                    place: Place::Shared,
                    pages,
                    ..
                } => Reply::Pages(page(
                    (held.into_iter())
                        .filter(|listed| pages.contains(&listed.page.id))
                        .collect(),
                )),
                Query::PagesOf { .. } => Reply::Pages(page(Vec::new())),
                _ => return Err(view::host::malformed("not asked in this test".to_owned())),
            })
        });
        let node = host.stream::<Changes<pages::Pages>>();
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
        node.send(Some(Change {
            height: 4,
            keys: vec![pages::tables::PAGES.key(&7u64)],
        }));
        notifier.run_until_parked();
        assert_eq!(
            host.requests::<AnswerTitles>().last(),
            Some(&TitleAnswer {
                ask: 1,
                rows: vec![row("7", "Spec, shipped")],
            })
        );
        let asked = host.requests::<view::methods::Query<pages::Pages>>();
        let whole = |query: &&Query| {
            matches!(
                query,
                Query::Placed {
                    place: Place::Shared,
                    ..
                }
            )
        };
        assert_eq!(
            asked.iter().filter(whole).count(),
            1,
            "the place is read whole once, and a block's pages alone"
        );
    }
}
