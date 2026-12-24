//! A cursored listing read as far as its list is scrolled, held in a slot of the view that
//! shows it and kept current: the pages held stand on the node (`asks`).
use std::future::Future;
use std::ops::Range;
use std::rc::Rc;

use ::design::wanted::Wanted;
use futures::FutureExt;
use futures::future::LocalBoxFuture;

use crate::asks::{Asks, Reading};
use crate::host::{Error, Page};
use crate::{AsyncApp, Context, Task, WeakEntity};

type Ask<T> =
    Rc<dyn Fn(&Reading, Option<Vec<u8>>) -> LocalBoxFuture<'static, Result<Page<T>, Error>>>;
type At<T, V> = Rc<dyn Fn(&mut V) -> Option<&mut Paged<T, V>>>;
type Moved<V> = Rc<dyn Fn(&mut V, &mut Context<V>)>;
type Told<V> = Box<dyn FnOnce(&mut V, &mut Context<V>)>;

/// A cursored listing held a page at a time in a slot of the view `V` that shows it, which `at`
/// finds: it reads into that slot, notifies the view when its rows move, and replacing or
/// dropping the slot cancels the read on its way. Each page held stands on the node: when one
/// moves it is read again, and the pages after it only where it now ends on another row. A
/// `stale` cursor reads the listing again from its first page; any other refusal takes the rows'
/// place only while none are held.
pub struct Paged<T, V> {
    ask: Ask<T>,
    at: At<T, V>,
    moved: Option<Moved<V>>,
    awaited: Vec<Told<V>>,
    asks: Asks,
    rows: Vec<T>,
    held: Vec<Held>,
    next: Option<Vec<u8>>,
    reading: Option<(usize, Task<()>)>,
    hearing: Option<Task<()>>,
    failed: Option<Error>,
    refused: Option<(usize, Error)>,
    reached: Range<usize>,
    shown: Wanted<Option<Range<usize>>>,
    _heeding: Task<()>,
    stays: bool,
    behind: bool,
}

/// A page held: the cursor that asked it, and where its rows end.
struct Held {
    after: Option<Vec<u8>>,
    end: usize,
}

struct Walked<T> {
    rows: Vec<T>,
    held: Vec<Held>,
    next: Option<Vec<u8>>,
}

impl<T, V> Paged<T, V> {
    /// The list shows `rows` (the range a `uniform_list` hands its
    /// processor): when they reach past the rows held and the listing goes
    /// on, its next page is read, once, after the draw that found them
    /// missing. The processor is also handed the row the list measures its
    /// width from, on screen or not: a list measured from its last row
    /// (`with_width_from_item`) reads every page as it opens.
    pub fn show(&self, rows: Range<usize>) {
        let is_answered = self.refused.is_some() || self.is_reading_more();
        let is_known = rows == self.reached && is_answered;
        let goes_past = rows.end > self.rows.len() && self.goes_on();
        let left_the_end = !self.reached.is_empty() && rows.len() > 1;
        if is_known || !(goes_past || left_the_end) {
            return;
        }
        self.shown.note(|shown| {
            let is_farther = (shown.as_ref()).is_none_or(|noted| rows.end > noted.end);
            if is_farther {
                *shown = Some(rows);
            }
            is_farther
        });
    }

    /// The rows read so far. A list of them has [`count`](Self::count)
    /// rows: the one past these is the page on its way.
    pub fn rows(&self) -> &[T] {
        &self.rows
    }

    /// How many rows a list of this shows: the rows held, and one more
    /// while the listing goes on, which the list draws as loading.
    pub fn count(&self) -> usize {
        self.rows.len() + usize::from(self.goes_on())
    }

    pub fn goes_on(&self) -> bool {
        self.next.is_some()
    }

    /// Nothing is read yet: the first page is on its way.
    pub fn is_loading(&self) -> bool {
        self.held.is_empty() && self.failed.is_none()
    }

    pub fn is_behind(&self) -> bool {
        self.behind
    }

    pub fn is_reading_more(&self) -> bool {
        (self.reading.as_ref()).is_some_and(|(pages, _)| *pages > self.held.len())
    }

    pub fn failed(&self) -> Option<&Error> {
        self.failed.as_ref()
    }

    pub fn refused(&self) -> Option<&Error> {
        self.refused.as_ref().map(|(_, refusal)| refusal)
    }
}

impl<T: PartialEq + 'static, V: 'static> Paged<T, V> {
    pub fn new<F>(
        ask: impl Fn(&Reading, Option<Vec<u8>>) -> F + 'static,
        at: impl Fn(&mut V) -> Option<&mut Paged<T, V>> + 'static,
        cx: &mut Context<V>,
    ) -> Self
    where
        F: Future<Output = Result<Page<T>, Error>> + 'static,
    {
        let at: At<T, V> = Rc::new(at);
        let (shown, found) = (Wanted::default(), at.clone());
        let heeding = cx.heed(&shown, move |view, rows: Option<Range<usize>>, cx| {
            if let (Some(paged), Some(rows)) = (found(view), rows) {
                paged.reach(rows, cx);
            }
        });
        let mut paged = Paged {
            ask: Rc::new(move |reading, after| ask(reading, after).boxed_local()),
            at,
            moved: None,
            awaited: Vec::new(),
            asks: Asks::new(cx),
            rows: Vec::new(),
            held: Vec::new(),
            next: None,
            reading: None,
            hearing: None,
            failed: None,
            refused: None,
            reached: 0..0,
            shown,
            _heeding: heeding,
            stays: false,
            behind: false,
        };
        paged.read(1, cx);
        paged
    }

    pub fn stays(mut self) -> Self {
        self.stays = true;
        self
    }

    pub fn on_moved(mut self, moved: impl Fn(&mut V, &mut Context<V>) + 'static) -> Self {
        self.moved = Some(Rc::new(moved));
        self
    }

    fn reach(&mut self, rows: Range<usize>, cx: &mut Context<V>) {
        let shown = rows.end <= self.rows.len() || self.failed.is_some();
        if shown {
            let scrolled_away = rows.len() > 1;
            if scrolled_away {
                self.reached = 0..0;
            }
            return;
        }
        let Some(after) = self.next.clone() else {
            return;
        };
        let drawn_refused = self.refused.is_some() && self.reached == rows;
        if drawn_refused {
            return;
        }
        self.reached = rows;
        match &mut self.reading {
            None => self.read_next(after, cx),
            Some((pages, _)) if *pages > self.held.len() => {}
            Some(_) => self.read(self.held.len() + 1, cx),
        }
    }

    fn read_next(&mut self, after: Vec<u8>, cx: &mut Context<V>) {
        self.asks.let_go_refused();
        let page = (self.ask)(&self.asks.reading(), Some(after.clone()));
        let at = self.at.clone();
        let task = cx.spawn(async move |view, cx| {
            let page = page.await;
            let _ = view.update(cx, |view, cx| {
                let Some(paged) = at(view) else { return };
                paged.reading = None;
                match page {
                    Ok((rows, next)) => {
                        paged.refused = None;
                        paged.rows.extend(rows);
                        let after = Some(after);
                        let end = paged.rows.len();
                        paged.held.push(Held { after, end });
                        paged.next = next;
                    }
                    Err(refusal) if refusal.code == ::error::code::STALE => {
                        return paged.walk(paged.held.len() + 1, true, cx);
                    }
                    Err(_) if paged.asks.waits_for_a_node() => {
                        return paged.read(paged.held.len() + 1, cx);
                    }
                    Err(refusal) => {
                        paged.was_refused(paged.held.len() + 1, refusal, cx);
                        return;
                    }
                }
                told(view, &at, cx);
            });
        });
        self.reading = Some((self.held.len() + 1, task));
    }

    pub fn more(&mut self, cx: &mut Context<V>) {
        let refused = self.failed.is_some() || self.refused.is_some();
        if refused {
            return self.reread(cx);
        }
        self.reach(0..self.count(), cx);
    }

    pub fn reread(&mut self, cx: &mut Context<V>) {
        self.asks.let_go_refused();
        self.read(self.wanted(), cx);
    }

    pub fn rest(&mut self) {
        self.reading = None;
        self.hearing = None;
        self.asks.let_go();
    }

    pub fn read_anew(
        &mut self,
        then: impl FnOnce(&mut V, &mut Context<V>) + 'static,
        cx: &mut Context<V>,
    ) {
        self.awaited.push(Box::new(then));
        self.asks.forget();
        self.reread(cx);
    }

    fn wanted(&self) -> usize {
        let reading = self.reading.as_ref().map_or(0, |(pages, _)| *pages);
        let refused = self.refused.as_ref().map_or(0, |(pages, _)| *pages);
        self.held.len().max(reading).max(refused).max(1)
    }

    fn read(&mut self, pages: usize, cx: &mut Context<V>) {
        self.walk(pages, false, cx);
    }

    fn walk(&mut self, pages: usize, anew: bool, cx: &mut Context<V>) {
        self.asks.begin();
        self.hearing = None;
        let (ask, at, asks) = (self.ask.clone(), self.at.clone(), self.asks.clone());
        let task = cx.spawn(async move |view, cx| {
            let walked = walk(&view, cx, &at, &ask, &asks.reading(), (pages, anew)).await;
            let _ = view.update(cx, |view, cx| {
                let Some(paged) = at(view) else { return };
                let was_read = walked.is_ok();
                let landed = paged.land(walked, cx);
                let awaited = match was_read {
                    true => std::mem::take(&mut paged.awaited),
                    false => Vec::new(),
                };
                if landed {
                    told(view, &at, cx);
                }
                for then in awaited {
                    then(view, cx);
                }
            });
        });
        self.reading = Some((pages, task));
    }

    fn land(&mut self, walked: Result<Walked<T>, Error>, cx: &mut Context<V>) -> bool {
        let wanted = self.wanted();
        self.reading = None;
        if walked.is_err() && self.asks.waits_for_a_node() {
            self.read(wanted, cx);
            return false;
        }
        self.behind = false;
        self.asks.landed();
        let moved = match walked {
            Ok(walked) => {
                let goes_on_moved = walked.next.is_some() != self.next.is_some();
                let first = self.held.is_empty();
                let moved =
                    first || goes_on_moved || self.failed.is_some() || self.rows != walked.rows;
                (self.rows, self.held, self.next) = (walked.rows, walked.held, walked.next);
                self.failed = None;
                if self.refused.take().is_some() {
                    cx.notify();
                }
                moved
            }
            Err(refusal) => self.was_refused(wanted, refusal, cx),
        };
        if self.asks.has_moved() {
            self.read(wanted, cx);
            return moved;
        }
        let (heard, at) = (self.asks.moved(), self.at.clone());
        self.hearing = Some(cx.spawn_hearing(async move |view, cx| {
            heard.await;
            let _ = view.update(cx, |view, cx| {
                let Some(paged) = at(view) else { return };
                paged.behind = paged.stays && paged.wanted() > 1;
                match paged.behind {
                    true => cx.notify(),
                    false => paged.read(paged.wanted(), cx),
                }
            });
        }));
        moved
    }

    fn was_refused(&mut self, pages: usize, refusal: Error, cx: &mut Context<V>) -> bool {
        if !self.held.is_empty() {
            cx.host()
                .log(format!("a listing read again was refused: {refusal}"));
            self.refused = Some((pages, refusal));
            cx.notify();
            return false;
        }
        let moved = self.failed.as_ref() != Some(&refusal);
        self.failed = Some(refusal);
        moved
    }

    fn cursor_after(&self, index: usize, last: Option<&T>) -> Option<Vec<u8>> {
        let page = self.held.get(index)?;
        let ends_on = page.end.checked_sub(1).and_then(|at| self.rows.get(at));
        let same_end = ends_on.is_some() && ends_on == last;
        if !same_end {
            return None;
        }
        match self.held.get(index + 1) {
            Some(page) => page.after.clone(),
            None => self.next.clone(),
        }
    }
}

fn told<T, V: 'static>(view: &mut V, at: &At<T, V>, cx: &mut Context<V>) {
    cx.notify();
    let moved = at(view).and_then(|paged| paged.moved.clone());
    if let Some(moved) = moved {
        moved(view, cx);
    }
}

async fn walk<T: PartialEq + 'static, V: 'static>(
    view: &WeakEntity<V>,
    cx: &mut AsyncApp,
    at: &At<T, V>,
    ask: &Ask<T>,
    reading: &Reading,
    (pages, mut anew): (usize, bool),
) -> Result<Walked<T>, Error> {
    let mut walked = Walked {
        rows: Vec::new(),
        held: Vec::new(),
        next: None,
    };
    let mut after: Option<Vec<u8>> = None;
    loop {
        let page = ask(reading, after.clone()).await;
        let stale = page
            .as_ref()
            .is_err_and(|refusal| refusal.code == ::error::code::STALE);
        let started_over = after.is_some() && stale;
        if started_over {
            (walked.rows, walked.held, after) = (Vec::new(), Vec::new(), None);
            anew = true;
            continue;
        }
        let (rows, next) = page?;
        walked.rows.extend(rows);
        walked.held.push(Held {
            after,
            end: walked.rows.len(),
        });
        let index = walked.held.len() - 1;
        let last = walked.rows.last();
        let kept = view.update(cx, |view, _| {
            let paged = at(view).filter(|_| !anew);
            paged.and_then(|paged| paged.cursor_after(index, last))
        });
        walked.next = next.map(|next| kept.ok().flatten().unwrap_or(next));
        let done = walked.held.len() >= pages || walked.next.is_none();
        if done {
            return Ok(walked);
        }
        after = walked.next.clone();
    }
}

#[cfg(test)]
mod tests {
    use super::Paged;
    use crate::host::Page;
    use crate::methods::{self, Capability, Method, Program, Query};
    use crate::testing::TestAppContext;
    use crate::wire::Event;
    use crate::{Context, Entity, IntoElement, ParentElement, Render, Styled, View, Window};
    use serde::{Deserialize, Serialize};
    use std::cell::Cell;
    use std::ops::Range;
    use std::rc::Rc;

    struct Numbers;
    impl Program for Numbers {
        const NAME: &'static str = "numbers";
        type Op = ();
        type Query = Option<Vec<u8>>;
        type Reply = Page<u64>;

        fn execute(_: &program::ExecCtx, _: Self::Op) -> Result<(), program::Error> {
            unreachable!()
        }

        fn query(_: &program::QueryCtx, _: Self::Query) -> Result<Self::Reply, program::Error> {
            unreachable!()
        }
    }

    #[derive(Default, Serialize, Deserialize)]
    struct History {
        #[serde(skip)]
        rows: Option<Paged<u64, History>>,
        #[serde(skip)]
        moved: usize,
        #[serde(skip)]
        told: usize,
    }
    impl History {
        fn read(&mut self, cx: &mut Context<Self>) {
            let page =
                |reading: &crate::Reading, after| reading.host().ask::<Query<Numbers>>(after);
            let rows = Paged::new(page, |history: &mut History| history.rows.as_mut(), cx)
                .on_moved(|history: &mut History, _| history.moved += 1);
            self.rows = Some(rows);
        }

        fn listing(&mut self) -> &mut Paged<u64, History> {
            self.rows.as_mut().expect("attach built it")
        }
    }
    impl View for History {
        const NAME: &'static str = "History";
        const CAPABILITIES: &'static [Capability] = &[Capability::Program, Capability::Host];
        fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
            self.read(cx);
        }
    }
    impl Render for History {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let rows = self.listing();
            if let Some(refusal) = rows.failed() {
                return crate::div()
                    .child(refusal.message.clone())
                    .into_any_element();
            }
            let count = rows.count();
            let list = cx.processor(|history: &mut History, range: Range<usize>, _, _| {
                let rows = history.listing();
                rows.show(range.clone());
                range
                    .map(|index| match rows.rows().get(index) {
                        Some(row) => crate::div().child(format!("row {row}")),
                        None => crate::div().child("Reading…"),
                    })
                    .collect::<Vec<_>>()
            });
            crate::uniform_list("history", count, list)
                .size_full()
                .into_any_element()
        }
    }

    #[derive(Clone)]
    struct Listing {
        len: Rc<Cell<u64>>,
        version: Rc<Cell<u8>>,
        write_after_first_page: Rc<Cell<bool>>,
    }
    const PER_PAGE: u64 = 64;

    fn serve(cx: &TestAppContext, len: u64) -> Listing {
        let listing = Listing {
            len: Rc::new(Cell::new(len)),
            version: Rc::default(),
            write_after_first_page: Rc::default(),
        };
        let served = listing.clone();
        cx.host()
            .handle::<Query<Numbers>>(move |after| served.page(after));
        listing
    }

    impl Listing {
        fn page(&self, after: Option<Vec<u8>>) -> Result<Page<u64>, crate::host::Error> {
            let start = match after.as_deref() {
                None => 0,
                Some([version, offset @ ..]) if *version == self.version.get() => {
                    u64::from_be_bytes(offset.try_into().unwrap())
                }
                Some(_) => {
                    return Err(crate::host::Error::new(
                        ::error::code::STALE,
                        "the listing changed; restart it",
                    ));
                }
            };
            let end = (start + PER_PAGE).min(self.len.get());
            let next = (end < self.len.get()).then(|| {
                let mut cursor = vec![self.version.get()];
                cursor.extend(end.to_be_bytes());
                cursor
            });
            if after.is_none() && self.write_after_first_page.take() {
                self.version.set(self.version.get() + 1);
            }
            Ok(((start..end).collect(), next))
        }
    }

    fn asked(cx: &TestAppContext) -> Vec<Option<u64>> {
        cx.host()
            .requests::<Query<Numbers>>()
            .into_iter()
            .map(|after| after.map(|cursor| u64::from_be_bytes(cursor[1..].try_into().unwrap())))
            .collect()
    }

    fn rows<R>(view: &Entity<History>, read: impl FnOnce(&Paged<u64, History>) -> R) -> R {
        view.read(|history| read(history.rows.as_ref().expect("attach built it")))
    }

    fn moved(view: &Entity<History>) -> usize {
        view.read(|history| history.moved)
    }

    fn reread(cx: &mut TestAppContext, view: &Entity<History>) {
        cx.update(view, |history, _, cx| history.listing().reread(cx));
    }

    #[test]
    fn a_listing_reads_the_pages_its_list_shows() {
        let mut cx = TestAppContext::new();
        serve(&cx, 500);
        let view = cx.open::<History>();
        assert_eq!(asked(&cx), [None], "the first page alone");
        rows(&view, |rows| {
            assert_eq!((rows.rows().len(), rows.count()), (64, 65));
        });
        assert!(cx.has_text("row 0"), "{:?}", cx.texts());
        cx.simulate_range("history", 20..34);
        assert_eq!(asked(&cx), [None], "rows held ask nothing");
        cx.host().never::<Query<Numbers>>();
        cx.simulate_range("history", 50..64);
        assert_eq!(asked(&cx), [None, Some(64)], "the next page");
        assert!(cx.has_text("Reading…"), "{:?}", cx.texts());
        assert!(rows(&view, Paged::is_reading_more), "the next page is out");
        cx.update(&view, |_, _, cx| cx.notify());
        cx.run_until_parked();
        assert_eq!(asked(&cx), [None, Some(64)], "one read out");
    }

    fn unreached(answers: crate::asks::Answers) -> (TestAppContext, Entity<History>) {
        let view = crate::wire::try_encode(&History::default()).unwrap();
        let state = crate::snapshot::with_answers(view, answers).unwrap();
        let mut cx = TestAppContext::new();
        cx.host().never::<Query<Numbers>>();
        let view = cx.restore::<History>(&state).unwrap();
        cx.simulate_range("history", 50..64);
        (cx, view)
    }

    #[test]
    fn a_listing_shows_the_pages_it_last_heard_and_waits_for_the_node_on_one_it_cannot_read() {
        let mut cx = TestAppContext::new();
        serve(&cx, 100);
        cx.open::<History>();
        cx.simulate_range("history", 50..64);
        let state = cx.snapshot().unwrap();
        let heard = crate::wire::decode::<crate::snapshot::Remembered>(&state).unwrap();
        let (first, second) = {
            let mut calls: Vec<_> = heard.answers.keys().cloned().collect();
            calls.sort_by_key(Vec::len);
            assert_eq!(calls.len(), 2, "the two pages held");
            (calls.remove(0), calls.remove(0))
        };
        let (_cx, view) = unreached(heard.answers.clone());
        rows(&view, |rows| assert_eq!(rows.rows().len(), 100));
        for (unread, shown) in [(first, 0), (second, 64)] {
            let mut answers = heard.answers.clone();
            answers.insert(unread, vec![9]);
            let (mut cx, view) = unreached(answers);
            rows(&view, |rows| {
                assert_eq!(rows.rows().len(), shown);
                assert!(rows.failed().is_none() && rows.refused().is_none());
            });
            serve(&cx, 100);
            cx.host().answer_held::<Query<Numbers>>();
            cx.run_until_parked();
            cx.simulate_range("history", 50..64);
            rows(&view, |rows| assert_eq!(rows.rows().len(), 100));
        }
    }

    #[test]
    fn a_page_held_that_moved_is_drawn_and_one_that_did_not_asks_nothing() {
        let mut cx = TestAppContext::new();
        let listing = serve(&cx, 500);
        let view = cx.open::<History>();
        cx.simulate_range("history", 50..64);
        assert_eq!(asked(&cx), [None, Some(64)]);
        let (renders, told) = (cx.renders(), moved(&view));
        let node = cx.host().stand::<Numbers>();
        node.moved();
        reread(&mut cx, &view);
        cx.run_until_parked();
        assert_eq!(asked(&cx), [None, Some(64)], "the two pages held stand");
        assert_eq!(cx.renders(), renders, "the same rows drew nothing");
        assert_eq!(moved(&view), told, "and told the view nothing");
        listing.len.set(100);
        node.moved();
        cx.run_until_parked();
        rows(&view, |rows| {
            assert_eq!((rows.rows().len(), rows.count()), (100, 100));
            assert!(!rows.goes_on());
        });
        assert_eq!(cx.renders(), renders + 1, "the rows that moved, once");
        assert_eq!(moved(&view), told + 1, "told the view once");
    }

    #[test]
    fn a_stale_cursor_starts_the_listing_over() {
        let mut cx = TestAppContext::new();
        let listing = serve(&cx, 500);
        let view = cx.open::<History>();
        listing.version.set(1);
        cx.simulate_range("history", 50..64);
        assert_eq!(asked(&cx), [None, Some(64), None, Some(64)]);
        rows(&view, |rows| {
            assert_eq!(rows.rows().len(), 128);
            assert!(rows.failed().is_none());
        });
        assert!(cx.has_text("row 64"), "{:?}", cx.texts());
    }

    #[test]
    fn a_write_between_two_pages_of_a_walk_starts_the_walk_over() {
        let mut cx = TestAppContext::new();
        let listing = serve(&cx, 500);
        let view = cx.open::<History>();
        cx.simulate_range("history", 50..64);
        assert_eq!(asked(&cx), [None, Some(64)]);
        let renders = cx.renders();
        listing.write_after_first_page.set(true);
        cx.host().stand::<Numbers>().moved();
        cx.run_until_parked();
        rows(&view, |rows| {
            assert_eq!(rows.failed(), None);
            assert_eq!((rows.rows().len(), rows.count()), (128, 129));
        });
        assert_eq!(cx.renders(), renders, "the rows on screen never left");
        let reread = [None, Some(64), None, Some(64)];
        assert_eq!(asked(&cx), reread, "started over once");
        listing.version.set(listing.version.get() + 1);
        listing.write_after_first_page.set(true);
        cx.simulate_range("history", 114..128);
        let start_over = [Some(128), None, Some(64), None, Some(64), Some(128)];
        assert_eq!(asked(&cx)[reread.len()..], start_over);
        rows(&view, |rows| {
            assert_eq!((rows.rows().len(), rows.count()), (192, 193));
            assert_eq!(rows.failed(), None);
        });
        assert!(cx.has_text("row 128"), "{:?}", cx.texts());
    }

    #[test]
    fn a_listing_refused_from_its_start_shows_why_until_a_reread_answers() {
        let mut cx = TestAppContext::new();
        let listing = serve(&cx, 500);
        cx.host()
            .refuse::<Query<Numbers>>("not_found", "no such listing");
        let view = cx.open::<History>();
        assert!(cx.has_text("no such listing"), "{:?}", cx.texts());
        rows(&view, |rows| assert_eq!(rows.count(), 0));
        cx.host()
            .handle::<Query<Numbers>>(move |after| listing.page(after));
        reread(&mut cx, &view);
        cx.run_until_parked();
        assert!(!cx.has_text("no such listing"), "{:?}", cx.texts());
        rows(&view, |rows| {
            assert_eq!((rows.rows().len(), rows.count()), (64, 65));
        });
    }

    #[test]
    fn a_refused_page_leaves_the_rows_drawn_and_is_asked_again_when_the_list_reaches_it() {
        let mut cx = TestAppContext::new();
        let listing = serve(&cx, 500);
        let view = cx.open::<History>();
        cx.host()
            .refuse::<Query<Numbers>>("unreachable", "the link is down");
        cx.simulate_range("history", 50..64);
        reread(&mut cx, &view);
        cx.run_until_parked();
        assert!(cx.has_text("row 0"), "{:?}", cx.texts());
        rows(&view, |rows| {
            assert!(rows.failed().is_none());
            assert!(rows.refused().is_some());
            assert_eq!((rows.rows().len(), rows.count()), (64, 65));
        });
        cx.host()
            .handle::<Query<Numbers>>(move |after| listing.page(after));
        cx.update(&view, |_, _, cx| cx.notify());
        cx.run_until_parked();
        rows(&view, |rows| {
            assert_eq!(
                rows.rows().len(),
                64,
                "the same rows drawn again ask nothing"
            );
        });
        cx.simulate_range("history", 0..14);
        cx.simulate_range("history", 50..64);
        rows(&view, |rows| {
            assert_eq!((rows.rows().len(), rows.count()), (128, 129));
            assert!(rows.refused().is_none());
        });
    }

    #[test]
    fn a_listing_read_anew_asks_each_page_held_and_tells_once_it_is_read() {
        let mut cx = TestAppContext::new();
        let listing = serve(&cx, 500);
        let view = cx.open::<History>();
        cx.simulate_range("history", 50..64);
        let before = asked(&cx).len();
        let read_anew = |cx: &mut TestAppContext| {
            cx.update(&view, |history, _, cx| {
                let told = |history: &mut History, _: &mut Context<History>| history.told += 1;
                history.listing().read_anew(told, cx);
            });
            cx.run_until_parked();
        };
        cx.host()
            .refuse::<Query<Numbers>>("unreachable", "the link is down");
        read_anew(&mut cx);
        view.read(|history| assert_eq!(history.told, 0, "a refused read reads nothing"));
        cx.host()
            .handle::<Query<Numbers>>(move |after| listing.page(after));
        let refused = asked(&cx).len();
        read_anew(&mut cx);
        assert!(before < refused);
        assert_eq!(asked(&cx)[refused..], [None, Some(64)]);
        view.read(|history| assert_eq!(history.told, 2, "no row moved"));
        reread(&mut cx, &view);
        cx.run_until_parked();
        view.read(|history| assert_eq!(history.told, 2, "each is told once"));
    }

    #[test]
    fn a_listing_dropped_mid_read_cancels_the_read() {
        let mut cx = TestAppContext::new();
        let listing = serve(&cx, 500);
        let view = cx.open::<History>();
        cx.host().never::<Query<Numbers>>();
        cx.simulate_range("history", 50..64);
        let out = cx
            .last_frame()
            .requests
            .iter()
            .find(|request| request.kind == "program.watch")
            .expect("the next page is out")
            .id;
        cx.update(&view, |history, _, cx| {
            history.read(cx);
            cx.notify();
        });
        cx.tick(vec![]);
        assert!(
            cx.last_frame().cancels.contains(&out),
            "the page on its way is cancelled: {:?}",
            cx.last_frame().cancels
        );
        let page = listing.page(asked(&cx)[1].map(|offset| {
            let mut cursor = vec![0];
            cursor.extend(offset.to_be_bytes());
            cursor
        }));
        let pushed = methods::Watch::<Numbers>::encode_reply(&page.ok());
        cx.tick(vec![Event::Response {
            id: out,
            result: Ok(pushed),
            done: false,
        }]);
        rows(&view, |rows| {
            assert!(rows.is_loading() && rows.rows().is_empty());
        });
    }
}
