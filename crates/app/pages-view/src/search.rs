//! What the search field found: the text asked and, for each place, the hits pages' Search answered
//! and the cursor to the rest, read a page at a time; a newer text's reads replace and so cancel
//! the older ones. A `[[` menu finds the pages it links the same way, by their titles.
use std::ops::Range;

use pages_contract::{BlockId, Hit, PageId, PageRequest, PageResponse, Place};
use view::design::Further;
use view::prelude::*;

use crate::edit::Target;
use crate::{Cx, Pages};

pub(crate) const FIELD: &str = "pages-search";

/// One place's hits for the text asked, and the cursor to the rest.
#[derive(Default)]
pub(crate) struct Hits {
    pub(crate) found: Loadable<Vec<Hit>>,
    pub(crate) more: Option<Vec<u8>>,
    pub(crate) refused: Option<Error>,
}

impl Hits {
    pub(crate) fn further(&self) -> Further<'_> {
        let is_reading = matches!(self.found, Loadable::Reloading(..));
        Further::of(
            self.more.is_some() | is_reading,
            is_reading,
            self.refused.as_ref(),
        )
    }

    fn landed(&mut self, asked: Option<Vec<u8>>, answer: Result<PageResponse<Hit>, Error>) {
        let mut shown = match self.found.take() {
            Loadable::Ready(hits) | Loadable::Reloading(hits, _) => hits,
            _ => Vec::new(),
        };
        match answer {
            Ok(page) => {
                shown.extend(page.items);
                self.more = page.next;
                self.found = Loadable::Ready(shown);
            }
            Err(refusal) if asked.is_some() => {
                self.more = asked;
                self.refused = Some(refusal);
                self.found = Loadable::Ready(shown);
            }
            Err(refusal) => {
                self.more = None;
                self.found = Loadable::Failed(refusal);
            }
        }
    }
}

/// The text the search field asks for, and what the shared pages and the account's own answered.
#[derive(Default)]
pub(crate) struct Search {
    pub(crate) asked: String,
    pub(crate) shared: Hits,
    pub(crate) mine: Hits,
}

impl Search {
    pub(crate) fn of(&self, mine: bool) -> &Hits {
        match mine {
            true => &self.mine,
            false => &self.shared,
        }
    }

    fn of_mut(&mut self, mine: bool) -> &mut Hits {
        match mine {
            true => &mut self.mine,
            false => &mut self.shared,
        }
    }
}

pub(crate) fn excerpt(text: &str, terms: &[String]) -> (String, Vec<Range<usize>>) {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let found = ::words::found_ranges(&line, terms);
    let first = found.first().map(|range| range.start).unwrap_or(0);
    let word_start = line[..first].rfind(' ').map(|at| at + 1).unwrap_or(0);
    let lead = match word_start > 0 {
        true => "…",
        false => "",
    };
    let moved = |at: usize| at - word_start + lead.len();
    let marked = (found.into_iter())
        .map(|range| moved(range.start)..moved(range.end))
        .collect();
    (format!("{lead}{}", &line[word_start..]), marked)
}

async fn found(
    host: Host,
    place: Place,
    text: String,
    mut after: Option<Vec<u8>>,
) -> Result<PageResponse<Hit>, Error> {
    loop {
        let page = host
            .query(pages_contract::ask::Search {
                place: place.clone(),
                text: text.clone(),
                list: PageRequest { after, limit: None },
            })
            .await?;
        let is_shown = !page.items.is_empty() || page.next.is_none();
        if is_shown {
            return Ok(page);
        }
        after = page.next;
    }
}

impl Pages {
    pub(crate) fn searching(&self) -> bool {
        !self.hits.asked.is_empty()
    }

    pub(crate) fn search_changed(&mut self, cx: Cx) {
        let asked = self.search.text().trim().to_owned();
        if asked != self.hits.asked {
            self.hits = Search {
                asked,
                ..Search::default()
            };
        }
        if self.searching() {
            let places = [Some(Place::Shared), self.home()];
            for place in places.into_iter().flatten() {
                let found = &self.hits.of(matches!(place, Place::Home(_))).found;
                if matches!(found, Loadable::Idle | Loadable::Failed(_)) {
                    self.read_hits(place, None, cx);
                }
            }
        }
        cx.notify();
    }

    pub(crate) fn clear_search(&mut self, window: &mut Window, cx: Cx) {
        self.search.reset("");
        self.search_changed(cx);
        if !cx.touch() {
            window.focus(FIELD);
        }
    }

    pub(crate) fn more_hits(&mut self, mine: bool, cx: Cx) {
        let place = match mine {
            true => self.home(),
            false => Some(Place::Shared),
        };
        let next = self.hits.of_mut(mine).more.take();
        let Some((place, next)) = place.zip(next) else {
            return;
        };
        self.read_hits(place, Some(next), cx);
        cx.notify();
    }

    pub(crate) fn open_hit(&mut self, page: PageId, block: Option<BlockId>, cx: Cx) {
        match block {
            Some(block) => self.go(Target::Block(page, block), cx),
            None => self.open(page, cx),
        }
    }

    fn read_hits(&mut self, place: Place, after: Option<Vec<u8>>, cx: Cx) {
        let mine = matches!(place, Place::Home(_));
        let asked = after.clone();
        let read = found(cx.host(), place, self.hits.asked.clone(), after);
        let task = cx.land(read, move |view, answer, cx| {
            view.hits.of_mut(mine).landed(asked, answer);
            cx.notify();
        });
        let hits = self.hits.of_mut(mine);
        hits.refused = None;
        hits.found = match hits.found.take() {
            Loadable::Ready(shown) | Loadable::Reloading(shown, _) => {
                Loadable::Reloading(shown, task)
            }
            _ => Loadable::Loading(task),
        };
    }
}

/// The pages a `[[` menu lists: the first found by the words typed in it, and which words those were.
#[derive(Default)]
pub(crate) struct Linkable {
    typed: Option<String>,
    landed: Option<String>,
    found: Vec<(PageId, String)>,
    reading: Option<Task<()>>,
}

impl Linkable {
    pub(crate) fn choices(&self, typed: &str) -> impl Iterator<Item = &(PageId, String)> {
        let is_answered = self.landed.as_deref() == Some(typed);
        let fits = move |title: &str| is_answered || title.to_lowercase().contains(typed);
        self.found.iter().filter(move |(_, title)| fits(title))
    }

    pub(crate) fn is_looking(&self) -> bool {
        self.typed != self.landed
    }
}

async fn linkable(
    host: Host,
    places: Vec<Place>,
    typed: String,
) -> Result<Vec<(PageId, String)>, Error> {
    let nothing_typed = ::words::search_terms(&typed).is_empty();
    let mut found = Vec::new();
    for place in places {
        if nothing_typed {
            let list = PageRequest::default();
            let first = host.query(pages_contract::ask::Titles { place, list });
            let titled = first.await?.items.into_iter();
            let holds = |title: &str| title.to_lowercase().contains(&typed);
            let titled = titled.filter(|titled| holds(&titled.title));
            found.extend(titled.map(|titled| (titled.page, titled.title)));
            continue;
        }
        let hits = self::found(host.clone(), place, typed.clone(), None).await?;
        let titled = hits.items.into_iter().filter(|hit| hit.in_title);
        found.extend(titled.map(|hit| (hit.page.id, hit.title)));
    }
    Ok(found)
}

impl Pages {
    pub(crate) fn look_for_pages(&mut self, typed: Option<String>, cx: Cx) {
        let Some(typed) = typed else {
            self.linkable = Linkable::default();
            return;
        };
        if self.linkable.typed.as_deref() == Some(typed.as_str()) {
            return;
        }
        let places = [Some(Place::Shared), self.home()];
        let places = places.into_iter().flatten().collect();
        let read = linkable(cx.host(), places, typed.clone());
        self.linkable.typed = Some(typed);
        self.linkable.reading = Some(cx.land(read, |view, found, cx| {
            let linkable = &mut view.linkable;
            linkable.landed = linkable.typed.clone();
            linkable.found = found.unwrap_or_default();
            cx.notify();
        }));
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    use pages::{Hit, Kind, Page, PageBlock, PageResponse, PageRows, Place, Query, Reply};
    use view::prelude::*;
    use view::testing::TestAppContext;
    use view::wire::Node;

    use super::{FIELD, excerpt};
    use crate::Pages;

    fn hit(page: u64, said: Option<&str>) -> Hit {
        let block = said.map(|text| PageBlock {
            id: 4,
            parent: None,
            pos: vec![1],
            kind: Kind::Paragraph,
            text: text.into(),
            marks: Vec::new(),
            checked: false,
            rev: 0,
            by: 15,
        });
        Hit {
            page: Page {
                id: page,
                place: Place::Shared,
                parent: None,
                by: 15,
                made: page,
                seq: 0,
            },
            title: format!("page {page}"),
            in_title: block.is_none(),
            block,
        }
    }

    fn answer(cx: &TestAppContext, down: Arc<AtomicBool>) {
        let host = cx.host();
        host.never::<view::methods::Query<identity::Identity>>();
        host.never::<view::methods::Query<chat::Chat>>();
        host.never::<view::methods::Query<conversations::Conversations>>();
        host.never::<view::methods::Query<harness::Harness>>();
        host.handle::<view::methods::Query<pages::Pages>>(move |query| match query {
            Query::Search { .. } if down.load(Ordering::SeqCst) => {
                Err(view::host::malformed("pages is down".to_owned()))
            }
            Query::Search { list, .. } => {
                let first = list.after.is_none();
                let items = match first {
                    true => vec![hit(2, None)],
                    false => vec![hit(1, Some("the listening rules say"))],
                };
                let next = first.then(|| vec![7]);
                Ok(Reply::Hits(PageResponse {
                    height: 3,
                    items,
                    next,
                }))
            }
            Query::Titles { .. } => Ok(Reply::Titles(PageRows {
                items: Vec::new(),
                next: None,
            })),
            _ => Err(view::host::malformed("not asked in this test".to_owned())),
        });
    }

    fn shown(cx: &mut TestAppContext, pages: &Entity<Pages>) -> (Vec<u64>, bool) {
        cx.update(pages, |view, _, _| {
            let hits = view.hits.of(false);
            let found = hits.found.ready().cloned().unwrap_or_default();
            let ids = found.iter().map(|hit| hit.page.id).collect();
            (ids, hits.more.is_some())
        })
    }

    #[test]
    fn a_typed_text_reads_a_page_of_hits_then_the_next_and_a_cleared_field_drops_them() {
        let mut cx = TestAppContext::new();
        answer(&cx, Arc::default());
        let pages = cx.open::<Pages>();
        cx.run_until_parked();
        cx.update(&pages, |view, _, cx| {
            view.search.reset("listening ");
            view.search_changed(cx);
        });
        cx.run_until_parked();
        assert_eq!(shown(&mut cx, &pages), (vec![2], true));
        cx.update(&pages, |view, _, cx| view.more_hits(false, cx));
        cx.run_until_parked();
        assert_eq!(shown(&mut cx, &pages), (vec![2, 1], false));
        let asked = cx.host().requests::<view::methods::Query<pages::Pages>>();
        let texts: Vec<String> = (asked.iter())
            .filter_map(|query| match query {
                Query::Search { text, place, .. } => {
                    assert_eq!(*place, Place::Shared);
                    Some(text.clone())
                }
                _ => None,
            })
            .collect();
        assert_eq!(texts, ["listening", "listening"]);
        cx.update(&pages, |view, _, cx| {
            view.search.reset("");
            view.search_changed(cx);
        });
        cx.run_until_parked();
        let searching = cx.update(&pages, |view, _, _| view.searching());
        assert!(!searching);
        assert_eq!(shown(&mut cx, &pages), (Vec::new(), false));
    }

    #[test]
    fn a_search_is_let_go_at_one_press_and_the_caret_waits_for_the_next() {
        let mut cx = TestAppContext::new();
        answer(&cx, Arc::default());
        let pages = cx.open::<Pages>();
        cx.run_until_parked();
        assert!(cx.find("pages-search-clear").is_none(), "nothing to clear");
        cx.simulate_input(FIELD, "listening");
        cx.run_until_parked();
        assert_eq!(shown(&mut cx, &pages), (vec![2], true));
        cx.simulate_click("pages-search-clear");
        cx.run_until_parked();
        assert_eq!(shown(&mut cx, &pages), (Vec::new(), false));
        assert!(cx.find("pages-search-clear").is_none());
        assert_eq!(cx.focused().and_then(Node::key), Some(FIELD));
        cx.update(&pages, |view, _, _| assert_eq!(view.search.text(), ""));
    }

    #[test]
    fn a_failed_read_keeps_what_was_shown_and_the_same_text_asks_again() {
        let mut cx = TestAppContext::new();
        let down = Arc::new(AtomicBool::new(false));
        answer(&cx, down.clone());
        let pages = cx.open::<Pages>();
        cx.run_until_parked();
        cx.update(&pages, |view, _, cx| {
            view.search.reset("listening");
            view.search_changed(cx);
        });
        cx.run_until_parked();
        down.store(true, Ordering::SeqCst);
        cx.simulate_click("pages-shared-hits-more");
        cx.run_until_parked();
        assert_eq!(shown(&mut cx, &pages), (vec![2], true));
        let says_why = |cx: &TestAppContext| cx.texts().iter().any(|text| text.contains("is down"));
        assert!(says_why(&cx), "{:?}", cx.texts());
        down.store(false, Ordering::SeqCst);
        cx.simulate_click("pages-shared-hits-more-retry");
        cx.run_until_parked();
        assert_eq!(shown(&mut cx, &pages), (vec![2, 1], false));
        down.store(true, Ordering::SeqCst);
        cx.update(&pages, |view, _, cx| {
            view.search.reset("rules");
            view.search_changed(cx);
        });
        cx.run_until_parked();
        let failed = cx.update(&pages, |view, _, _| {
            view.hits.of(false).found.failed().is_some()
        });
        assert!(failed);
        down.store(false, Ordering::SeqCst);
        cx.simulate_click("pages-shared-hits-retry");
        cx.run_until_parked();
        assert_eq!(shown(&mut cx, &pages), (vec![2], true));
    }

    #[test]
    fn the_phones_list_is_searched_in_the_field_over_it() {
        let mut cx = TestAppContext::new();
        answer(&cx, Arc::default());
        cx.open::<Pages>();
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
        cx.run_until_parked();
        cx.simulate_input("pages-search", "listening");
        cx.run_until_parked();
        assert!(cx.find("pages-hit-2").is_some(), "{:?}", cx.texts());
        cx.simulate_click("pages-shared-hits-more");
        cx.run_until_parked();
        assert!(cx.find("pages-hit-1").is_some(), "{:?}", cx.texts());
        cx.simulate_input("pages-search", "");
        cx.run_until_parked();
        assert!(cx.find("pages-hit-2").is_none());
        assert!(cx.has_text(crate::words::NONE_YET), "{:?}", cx.texts());
    }

    #[test]
    fn a_page_of_no_hits_that_goes_on_is_read_past() {
        let mut cx = TestAppContext::new();
        answer(&cx, Arc::default());
        cx.host()
            .handle::<view::methods::Query<pages::Pages>>(|query| {
                let Query::Search { list, .. } = query else {
                    return Err(view::host::malformed("not asked in this test".to_owned()));
                };
                let (items, next) = match list.after.as_deref() {
                    None => (Vec::new(), Some(vec![7])),
                    Some([7]) => (Vec::new(), Some(vec![8])),
                    _ => (vec![hit(1, Some("the listening rules say"))], None),
                };
                Ok(Reply::Hits(PageResponse {
                    height: 3,
                    items,
                    next,
                }))
            });
        let pages = cx.open::<Pages>();
        cx.run_until_parked();
        cx.update(&pages, |view, _, cx| {
            view.search.reset("listening");
            view.search_changed(cx);
        });
        cx.run_until_parked();
        assert_eq!(shown(&mut cx, &pages), (vec![1], false));
    }

    #[test]
    fn an_excerpt_starts_at_the_word_holding_the_first_found_term() {
        let terms = ::words::search_terms("rules");
        let (line, marked) = excerpt("the listening\nrules say", &terms);
        assert_eq!(line, "…rules say");
        assert_eq!(
            marked
                .iter()
                .map(|range| &line[range.clone()])
                .collect::<Vec<_>>(),
            ["rules"]
        );
        let (line, marked) = excerpt("대화에서 누가", &::words::search_terms("대화"));
        assert_eq!(line, "대화에서 누가");
        assert_eq!(marked.len(), 1);
        assert_eq!(marked[0], 0..6);
    }
}
