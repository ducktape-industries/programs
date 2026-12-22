//! A cursored listing read as far as its list is scrolled, held in a slot of the view that
//! shows it.
use std::cmp::Ordering;
use std::future::Future;
use std::ops::Range;
use std::rc::Rc;

use futures::FutureExt;
use futures::future::LocalBoxFuture;

use crate::host::{Error, Landed, Page, walk};
use crate::{Context, Task};

type Ask<T> = Rc<dyn Fn(Option<Vec<u8>>) -> LocalBoxFuture<'static, Result<Page<T>, Error>>>;
type Order<T> = Rc<dyn Fn(&T, &T) -> Ordering>;
type At<T, V> = Rc<dyn Fn(&mut V) -> Option<&mut Paged<T, V>>>;
type Moved<V> = Rc<dyn Fn(&mut V, &mut Context<V>)>;
type Topped<T> = (Vec<T>, Option<Vec<u8>>, usize);

/// A cursored listing held a page at a time in a slot of the view `V` that shows it, which `at`
/// finds: it reads into that slot, notifies the view when its rows move, and replacing or
/// dropping the slot cancels the read on its way. A `stale` cursor reads the listing again from
/// its first page; any other refusal lands in place of the rows only while none are held.
pub struct Paged<T, V> {
    ask: Ask<T>,
    order: Option<Order<T>>,
    at: At<T, V>,
    moved: Option<Moved<V>>,
    rows: Vec<T>,
    next: Option<Vec<u8>>,
    pages: usize,
    reading: Option<(usize, Option<Vec<u8>>, Task<()>)>,
    topping: Option<Task<()>>,
    top_again: Option<Bottom<T>>,
    failed: Option<Error>,
}

/// How far down a read of a newest-first listing's top goes.
enum Bottom<T> {
    FirstPage,
    Row(T),
}

impl<T, V> Paged<T, V> {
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
        self.pages == 0 && self.failed.is_none()
    }

    pub fn is_reading_more(&self) -> bool {
        (self.reading.as_ref()).is_some_and(|(pages, _, _)| *pages > self.pages)
    }

    /// The refusal in place of the rows: the first read was refused, and is
    /// read again by [`reread`](Self::reread).
    pub fn failed(&self) -> Option<&Error> {
        self.failed.as_ref()
    }
}

impl<T: PartialEq + 'static, V: 'static> Paged<T, V> {
    pub fn new<F>(
        ask: impl Fn(Option<Vec<u8>>) -> F + 'static,
        at: impl Fn(&mut V) -> Option<&mut Paged<T, V>> + 'static,
        cx: &mut Context<V>,
    ) -> Self
    where
        F: Future<Output = Result<Page<T>, Error>> + 'static,
    {
        Self::listed(ask, None, Rc::new(at), cx)
    }

    pub fn on_moved(mut self, moved: impl Fn(&mut V, &mut Context<V>) + 'static) -> Self {
        self.moved = Some(Rc::new(moved));
        self
    }

    fn listed<F>(
        ask: impl Fn(Option<Vec<u8>>) -> F + 'static,
        order: Option<Order<T>>,
        at: At<T, V>,
        cx: &mut Context<V>,
    ) -> Self
    where
        F: Future<Output = Result<Page<T>, Error>> + 'static,
    {
        let mut paged = Paged {
            ask: Rc::new(move |after| ask(after).boxed_local()),
            order,
            at,
            moved: None,
            rows: Vec::new(),
            next: None,
            pages: 0,
            reading: None,
            topping: None,
            top_again: None,
            failed: None,
        };
        paged.read(1, None, cx);
        paged
    }

    /// The list shows `rows` (the range a `uniform_list` hands its
    /// processor): when they reach past the rows held and the listing goes
    /// on, its next page is read, once. The processor is also handed the
    /// row the list measures its width from, on screen or not: a list
    /// measured from its last row (`with_width_from_item`) reads every
    /// page as it opens.
    pub fn show(&mut self, rows: Range<usize>, cx: &mut Context<V>) {
        if rows.end <= self.rows.len() {
            return;
        }
        let Some(after) = self.next.clone() else {
            return;
        };
        let wanted = self.pages + 1;
        match &self.reading {
            Some((pages, _, _)) if *pages >= wanted => {}
            Some(_) => self.read(wanted, None, cx),
            None => self.read(wanted, Some(after), cx),
        }
    }

    /// Reads the listing again from its start, as far as it was read (the
    /// page on its way included): what a view does when a
    /// [`Change`](crate::methods::Change) touches it. The rows held stay
    /// until the answer lands, and stay when it is a refusal, which is
    /// logged; rows that land the same draw nothing.
    pub fn reread(&mut self, cx: &mut Context<V>) {
        let reading = self.reading.as_ref().map_or(0, |(pages, _, _)| *pages);
        self.read(self.pages.max(reading).max(1), None, cx);
    }

    pub fn put(&mut self, held: impl Fn(&T) -> bool, row: Option<T>, cx: &mut Context<V>) -> bool {
        self.read_again(cx);
        let at = self.rows.iter().position(held);
        let moved = match (at, row) {
            (Some(at), Some(row)) if self.rows[at] == row => false,
            (Some(at), Some(row)) if self.order.is_none() => {
                self.rows[at] = row;
                true
            }
            (Some(at), row) => {
                self.rows.remove(at);
                if let Some(row) = row {
                    self.place(row);
                }
                true
            }
            (None, Some(row)) => self.place(row),
            (None, None) => false,
        };
        if moved {
            cx.notify();
        }
        moved
    }

    fn place(&mut self, row: T) -> bool {
        let Some(order) = self.order.clone() else {
            return false;
        };
        let nothing_landed = self.pages == 0 || self.failed.is_some();
        if nothing_landed {
            return false;
        }
        let above = self.rows.iter().position(|held| order(&row, held).is_gt());
        let at = above.unwrap_or(self.rows.len());
        let below = at == self.rows.len() && self.next.is_some();
        if !below {
            self.rows.insert(at, row);
        }
        !below
    }

    fn read_again(&mut self, cx: &mut Context<V>) {
        if let Some((pages, after, _)) = &self.reading {
            let (pages, after) = (*pages, after.clone());
            self.read(pages, after, cx);
        }
        let topping_unasked_again = self.topping.is_some() && self.top_again.is_none();
        if topping_unasked_again {
            self.top_again = Some(Bottom::FirstPage);
        }
    }

    fn read(&mut self, pages: usize, after: Option<Vec<u8>>, cx: &mut Context<V>) {
        let (ask, at, from) = (self.ask.clone(), self.at.clone(), after.clone());
        let task = cx.spawn(async move |view, cx| {
            let landed = walk(|after| ask(after), pages, after).await;
            let _ = view.update(cx, |view, cx| {
                let Some(paged) = at(view) else { return };
                let moved = paged.moved.clone();
                if paged.land(landed, cx) {
                    tell_moved(view, moved, cx);
                }
            });
        });
        self.reading = Some((pages, from, task));
    }

    fn land(&mut self, landed: Result<Landed<T>, Error>, cx: &Context<V>) -> bool {
        self.reading = None;
        match landed {
            Ok(Landed::Next((rows, next))) => {
                let below = self.below_the_held(rows);
                self.rows.extend(below);
                self.next = next;
                self.pages += 1;
                true
            }
            Ok(Landed::Again((rows, next), pages)) => {
                let same =
                    self.pages > 0 && self.rows == rows && self.next.is_some() == next.is_some();
                (self.rows, self.next, self.pages) = (rows, next, pages);
                let was_refused = self.failed.take().is_some();
                was_refused || !same
            }
            Err(refusal) => self.refused(refusal, cx),
        }
    }

    fn below_the_held(&self, rows: Vec<T>) -> Vec<T> {
        match (&self.order, self.rows.last()) {
            (Some(order), Some(last)) => (rows.into_iter())
                .filter(|row| order(row, last).is_lt())
                .collect(),
            (None, _) | (_, None) => rows,
        }
    }

    fn refused(&mut self, refusal: Error, cx: &Context<V>) -> bool {
        if self.pages > 0 {
            cx.host()
                .log(format!("a listing read again was refused: {refusal}"));
            return false;
        }
        let moved = self.failed.as_ref() != Some(&refusal);
        self.failed = Some(refusal);
        moved
    }
}

impl<T: Clone + PartialEq + 'static, V: 'static> Paged<T, V> {
    pub fn newest_first<F, K: Ord>(
        ask: impl Fn(Option<Vec<u8>>) -> F + 'static,
        key: impl Fn(&T) -> K + 'static,
        at: impl Fn(&mut V) -> Option<&mut Paged<T, V>> + 'static,
        cx: &mut Context<V>,
    ) -> Self
    where
        F: Future<Output = Result<Page<T>, Error>> + 'static,
    {
        let order: Order<T> = Rc::new(move |row, other| key(row).cmp(&key(other)));
        Self::listed(ask, Some(order), Rc::new(at), cx)
    }

    pub fn read_top(&mut self, rows: usize, cx: &mut Context<V>) {
        let Some(order) = self.order.clone() else {
            return self.reread(cx);
        };
        let reach = rows.max(1).min(self.rows.len());
        let bottom = match reach.checked_sub(1) {
            Some(index) => Bottom::Row(self.rows[index].clone()),
            None => Bottom::FirstPage,
        };
        if self.topping.is_none() {
            return self.top(bottom, order, cx);
        }
        self.top_again = Some(match self.top_again.take() {
            Some(asked) => lower(&order, asked, bottom),
            None => bottom,
        });
    }

    fn top(&mut self, bottom: Bottom<T>, order: Order<T>, cx: &mut Context<V>) {
        let (ask, at) = (self.ask.clone(), self.at.clone());
        let task = cx.spawn(async move |view, cx| {
            let landed = read_down(ask, bottom, order.clone()).await;
            let _ = view.update(cx, |view, cx| {
                let Some(paged) = at(view) else { return };
                let moved = paged.moved.clone();
                if paged.topped(landed, order, cx) {
                    tell_moved(view, moved, cx);
                }
            });
        });
        self.topping = Some(task);
    }

    fn topped(
        &mut self,
        landed: Result<Topped<T>, Error>,
        order: Order<T>,
        cx: &mut Context<V>,
    ) -> bool {
        self.topping = None;
        let moved = match landed {
            Ok(top) => self.take_top(top, &order),
            Err(refusal) => self.refused(refusal, cx),
        };
        if let Some(bottom) = self.top_again.take() {
            self.top(bottom, order, cx);
        }
        moved
    }

    fn take_top(&mut self, (fresh, next, pages): Topped<T>, order: &Order<T>) -> bool {
        let older: Vec<T> = match (next.is_some(), fresh.last()) {
            (false, _) => Vec::new(),
            (true, None) => self.rows.clone(),
            (true, Some(last)) => (self.rows.iter())
                .filter(|row| order(row, last).is_lt())
                .cloned()
                .collect(),
        };
        let next = match older.is_empty() {
            true => next,
            false => self.next.clone(),
        };
        let mut rows = fresh;
        rows.extend(older);
        let goes_on_moved = next.is_some() != self.next.is_some();
        let moved = self.failed.take().is_some() || goes_on_moved || rows != self.rows;
        (self.rows, self.next) = (rows, next);
        self.pages = self.pages.max(pages);
        moved
    }
}

fn tell_moved<V: 'static>(view: &mut V, moved: Option<Moved<V>>, cx: &mut Context<V>) {
    cx.notify();
    if let Some(moved) = moved {
        moved(view, cx);
    }
}

fn lower<T>(order: &Order<T>, one: Bottom<T>, other: Bottom<T>) -> Bottom<T> {
    match (one, other) {
        (Bottom::FirstPage, other) => other,
        (one, Bottom::FirstPage) => one,
        (Bottom::Row(one), Bottom::Row(other)) => match order(&one, &other) {
            Ordering::Less => Bottom::Row(one),
            Ordering::Equal | Ordering::Greater => Bottom::Row(other),
        },
    }
}

async fn read_down<T>(ask: Ask<T>, bottom: Bottom<T>, order: Order<T>) -> Result<Topped<T>, Error> {
    let (mut fresh, mut read, mut after) = (Vec::new(), 0, None);
    loop {
        let (rows, next) = match walk(|after| ask(after), 1, after).await? {
            Landed::Next(page) => page,
            Landed::Again(page, _) => {
                (fresh, read) = (Vec::new(), 0);
                page
            }
        };
        read += 1;
        let reached = match (&bottom, rows.last()) {
            (Bottom::Row(bottom), Some(last)) => order(last, bottom).is_le(),
            (Bottom::FirstPage, _) | (Bottom::Row(_), None) => true,
        };
        fresh.extend(rows);
        let done = reached || next.is_none();
        if done {
            return Ok((fresh, next, read));
        }
        after = next;
    }
}

#[cfg(test)]
mod tests {
    use super::Paged;
    use crate::host::Page;
    use crate::methods::{self, Capability, Program, Query};
    use crate::testing::TestAppContext;
    use crate::wire::Event;
    use crate::{Context, Entity, IntoElement, ParentElement, Render, Styled, View, Window};
    use serde::{Deserialize, Serialize};
    use std::cell::{Cell, RefCell};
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
    }
    impl History {
        fn read(&mut self, cx: &mut Context<Self>) {
            let host = cx.host();
            let page = move |after| host.ask::<Query<Numbers>>(after);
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
            let list = cx.processor(|history: &mut History, range: Range<usize>, _, cx| {
                let rows = history.listing();
                rows.show(range.clone(), cx);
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

    #[test]
    fn a_reread_reads_the_pages_held_and_draws_what_moved() {
        let mut cx = TestAppContext::new();
        let listing = serve(&cx, 500);
        let view = cx.open::<History>();
        cx.simulate_range("history", 50..64);
        assert_eq!(asked(&cx), [None, Some(64)]);
        let (renders, told) = (cx.renders(), moved(&view));
        reread(&mut cx, &view);
        cx.run_until_parked();
        assert_eq!(
            asked(&cx),
            [None, Some(64), None, Some(64)],
            "the two pages held"
        );
        assert_eq!(cx.renders(), renders, "the same rows drew nothing");
        assert_eq!(moved(&view), told, "and told the view nothing");
        listing.len.set(100);
        reread(&mut cx, &view);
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
        reread(&mut cx, &view);
        cx.run_until_parked();
        rows(&view, |rows| {
            assert_eq!(rows.failed(), None);
            assert_eq!((rows.rows().len(), rows.count()), (128, 129));
        });
        assert_eq!(cx.renders(), renders, "the rows on screen never left");
        let reread = [None, Some(64), None, Some(64), None, Some(64)];
        assert_eq!(asked(&cx), reread, "the re-read, started over once");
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
    fn a_refused_listing_shows_its_refusal_until_a_reread_answers() {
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
        assert!(cx.has_text("row 0"), "{:?}", cx.texts());
    }

    #[test]
    fn a_listing_read_again_and_refused_keeps_the_rows_it_holds() {
        let mut cx = TestAppContext::new();
        let listing = serve(&cx, 500);
        let view = cx.open::<History>();
        cx.host()
            .refuse::<Query<Numbers>>("unreachable", "the link is down");
        reread(&mut cx, &view);
        cx.run_until_parked();
        assert!(cx.has_text("row 0"), "{:?}", cx.texts());
        rows(&view, |rows| assert!(rows.failed().is_none()));
        cx.host()
            .handle::<Query<Numbers>>(move |after| listing.page(after));
        cx.simulate_range("history", 50..64);
        assert!(cx.has_text("row 63"), "{:?}", cx.texts());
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
            .find(|request| request.kind == "program.query")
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
        cx.tick(vec![Event::Response {
            id: out,
            result: Ok(methods::encode(&page.unwrap())),
            done: true,
        }]);
        rows(&view, |rows| {
            assert!(rows.is_loading() && rows.rows().is_empty());
        });
    }

    type Post = (u64, u32);

    struct Feed;
    impl Program for Feed {
        const NAME: &'static str = "feed";
        type Op = ();
        type Query = Option<Vec<u8>>;
        type Reply = Page<Post>;

        fn execute(_: &program::ExecCtx, _: Self::Op) -> Result<(), program::Error> {
            unreachable!()
        }

        fn query(_: &program::QueryCtx, _: Self::Query) -> Result<Self::Reply, program::Error> {
            unreachable!()
        }
    }

    #[derive(Default, Serialize, Deserialize)]
    struct Newest {
        #[serde(skip)]
        rows: Option<Paged<Post, Newest>>,
    }
    impl Newest {
        fn feed(&mut self) -> &mut Paged<Post, Newest> {
            self.rows.as_mut().expect("attach built it")
        }
    }
    impl View for Newest {
        const NAME: &'static str = "Newest";
        const CAPABILITIES: &'static [Capability] = &[Capability::Program, Capability::Host];
        fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
            let host = cx.host();
            let page = move |after| host.ask::<Query<Feed>>(after);
            let by_seq = |post: &Post| post.0;
            let rows =
                Paged::newest_first(page, by_seq, |newest: &mut Newest| newest.rows.as_mut(), cx);
            self.rows = Some(rows);
        }
    }
    impl Render for Newest {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let count = self.feed().count();
            let list = cx.processor(|newest: &mut Newest, range: Range<usize>, _, cx| {
                let rows = newest.feed();
                rows.show(range.clone(), cx);
                range
                    .map(|index| match rows.rows().get(index) {
                        Some((seq, revision)) => {
                            crate::div().child(format!("post {seq}.{revision}"))
                        }
                        None => crate::div().child("Reading…"),
                    })
                    .collect::<Vec<_>>()
            });
            crate::uniform_list("feed", count, list)
                .size_full()
                .into_any_element()
        }
    }

    #[derive(Clone)]
    struct Posts(Rc<RefCell<Vec<Post>>>);
    const PER_SCREEN: usize = 10;

    fn post(cx: &TestAppContext, newest: u64) -> Posts {
        let posts = Posts(Rc::new(RefCell::new(
            (1..=newest).rev().map(|seq| (seq, 0)).collect(),
        )));
        let served = posts.clone();
        cx.host()
            .handle::<Query<Feed>>(move |after| Ok(served.page(after)));
        posts
    }

    impl Posts {
        fn page(&self, after: Option<Vec<u8>>) -> Page<Post> {
            let below = after.map_or(u64::MAX, |cursor| {
                u64::from_be_bytes(cursor.try_into().unwrap())
            });
            let posts = self.0.borrow();
            let older: Vec<Post> = (posts.iter().copied())
                .filter(|(seq, _)| *seq < below)
                .collect();
            let page: Vec<Post> = older.iter().copied().take(PER_SCREEN).collect();
            let goes_on = older.len() > PER_SCREEN;
            let next = goes_on.then(|| page.last().unwrap().0.to_be_bytes().to_vec());
            (page, next)
        }

        fn write(&self, change: impl FnOnce(&mut Vec<Post>)) {
            change(&mut self.0.borrow_mut());
        }
    }

    fn feed_asked(cx: &TestAppContext) -> Vec<Option<u64>> {
        cx.host()
            .requests::<Query<Feed>>()
            .into_iter()
            .map(|after| after.map(|cursor| u64::from_be_bytes(cursor.try_into().unwrap())))
            .collect()
    }

    fn feed<R>(view: &Entity<Newest>, read: impl FnOnce(&Paged<Post, Newest>) -> R) -> R {
        view.read(|newest| read(newest.rows.as_ref().expect("attach built it")))
    }

    fn read_top(cx: &mut TestAppContext, view: &Entity<Newest>, rows: usize) {
        cx.update(view, |newest, _, cx| newest.feed().read_top(rows, cx));
    }

    fn seqs(view: &Entity<Newest>) -> Vec<u64> {
        feed(view, |rows| {
            rows.rows().iter().map(|(seq, _)| *seq).collect()
        })
    }

    fn three_pages(cx: &mut TestAppContext) -> (Posts, Entity<Newest>) {
        let posts = post(cx, 100);
        let view = cx.open::<Newest>();
        cx.simulate_range("feed", 5..10);
        cx.simulate_range("feed", 15..20);
        assert_eq!(feed_asked(cx), [None, Some(91), Some(81)]);
        assert_eq!(seqs(&view).len(), 30);
        (posts, view)
    }

    fn put(cx: &mut TestAppContext, view: &Entity<Newest>, seq: u64, post: Option<Post>) -> bool {
        let mut moved = false;
        cx.update(view, |newest, _, cx| {
            moved = newest.feed().put(|held| held.0 == seq, post, cx);
        });
        moved
    }

    #[test]
    fn a_row_put_alone_lands_in_place_and_reads_nothing() {
        let mut cx = TestAppContext::new();
        let (_, view) = three_pages(&mut cx);
        assert!(put(&mut cx, &view, 85, Some((85, 1))), "an edit in place");
        assert!(put(&mut cx, &view, 88, None), "a row gone");
        assert!(
            put(&mut cx, &view, 101, Some((101, 0))),
            "a row above the held"
        );
        let below = put(&mut cx, &view, 40, Some((40, 1)));
        assert!(!below, "a row below the held is its page's to read");
        assert!(
            !put(&mut cx, &view, 85, Some((85, 1))),
            "the same row moves nothing"
        );
        cx.run_until_parked();
        let asked = feed_asked(&cx)[3..].to_vec();
        let held = [None, Some(91), Some(81)];
        let again = asked.iter().any(|after| held.contains(after));
        assert!(!again, "no page held is read again: {asked:?}");
        let seqs = seqs(&view);
        assert_eq!(seqs[..2], [101, 100]);
        assert!(!seqs.contains(&88) && !seqs.contains(&40), "{seqs:?}");
        assert!(feed(&view, |rows| rows.rows().contains(&(85, 1))));
    }

    #[test]
    fn a_top_read_reads_only_the_posts_above_the_newest_held() {
        let mut cx = TestAppContext::new();
        let (posts, view) = three_pages(&mut cx);
        posts.write(|posts| {
            posts.insert(0, (101, 0));
            posts.insert(0, (102, 0));
        });
        read_top(&mut cx, &view, 1);
        cx.run_until_parked();
        let asked = feed_asked(&cx)[3..].to_vec();
        assert_eq!(asked[0], None, "the first page reaches the top held");
        assert!(
            !asked[1..].contains(&None) && !asked[1..].contains(&Some(91)),
            "only the list's own tail after it: {asked:?}"
        );
        let seqs = seqs(&view);
        assert_eq!(seqs[..3], [102, 101, 100]);
        let in_order = seqs.windows(2).all(|pair| pair[0] > pair[1]);
        assert!(in_order, "the tail reads on from its own cursor: {seqs:?}");
        assert!(seqs.contains(&71), "the rows below stay as held");
    }

    #[test]
    fn a_top_read_reaches_down_to_the_row_asked_and_takes_what_changed_above_it() {
        let mut cx = TestAppContext::new();
        let (posts, view) = three_pages(&mut cx);
        posts.write(|posts| {
            posts.retain(|(seq, _)| *seq != 88);
            let edited = posts.iter_mut().find(|(seq, _)| *seq == 85).unwrap();
            edited.1 = 1;
        });
        let edited = seqs(&view).iter().position(|seq| *seq == 85).unwrap() + 1;
        read_top(&mut cx, &view, edited);
        cx.run_until_parked();
        let asked = feed_asked(&cx)[3..].to_vec();
        assert_eq!(asked[..2], [None, Some(91)], "down to the page holding it");
        assert!(!asked[2..].contains(&None), "{asked:?}");
        feed(&view, |rows| {
            assert!(rows.rows().contains(&(85, 1)), "the edit");
            assert!(
                !rows.rows().iter().any(|(seq, _)| *seq == 88),
                "the removal"
            );
            assert!(rows.rows().contains(&(71, 0)), "the rows below stay");
            let in_order = rows.rows().windows(2).all(|pair| pair[0].0 > pair[1].0);
            assert!(in_order, "{:?}", rows.rows());
        });
        assert!(cx.has_text("post 85.1"), "{:?}", cx.texts());
    }

    #[test]
    fn top_reads_asked_while_one_is_out_run_once_after_it_and_the_same_rows_draw_nothing() {
        let mut cx = TestAppContext::new();
        let (_posts, view) = three_pages(&mut cx);
        let renders = cx.renders();
        cx.update(&view, |newest, _, cx| {
            let rows = newest.feed();
            rows.read_top(1, cx);
            rows.read_top(1, cx);
            rows.read_top(12, cx);
        });
        cx.run_until_parked();
        assert_eq!(
            feed_asked(&cx)[3..],
            [None, None, Some(91)],
            "the first, then one more reaching the deepest asked"
        );
        assert_eq!(cx.renders(), renders, "the same rows drew nothing");
        assert_eq!(seqs(&view).len(), 30);
    }

    #[test]
    fn a_top_read_that_reaches_the_end_holds_the_listing_whole() {
        let mut cx = TestAppContext::new();
        let (posts, view) = three_pages(&mut cx);
        posts.write(|posts| posts.truncate(5));
        read_top(&mut cx, &view, 1);
        cx.run_until_parked();
        assert_eq!(seqs(&view), [100, 99, 98, 97, 96]);
        feed(&view, |rows| {
            assert_eq!(rows.count(), 5, "no page after the end");
        });
    }

    #[test]
    fn a_top_read_that_takes_the_lowest_row_held_takes_the_tail_cursor_with_it() {
        let mut cx = TestAppContext::new();
        let (posts, view) = three_pages(&mut cx);
        posts.write(|posts| posts.retain(|(seq, _)| *seq != 71));
        read_top(&mut cx, &view, 30);
        cx.run_until_parked();
        cx.simulate_range("feed", 25..30);
        let seqs = seqs(&view);
        let in_order = seqs.windows(2).all(|pair| pair[0] > pair[1]);
        assert!(in_order, "the next page reads on below 70, once: {seqs:?}");
        assert!(seqs.contains(&69), "{seqs:?}");
        assert!(!seqs.contains(&71));
    }

    #[test]
    fn a_top_read_after_a_refusal_reads_the_first_page_and_the_listing_goes_on() {
        let mut cx = TestAppContext::new();
        let posts = post(&cx, 100);
        cx.host().refuse::<Query<Feed>>("not_found", "no such feed");
        let view = cx.open::<Newest>();
        feed(&view, |rows| assert!(rows.failed().is_some()));
        cx.host()
            .handle::<Query<Feed>>(move |after| Ok(posts.page(after)));
        read_top(&mut cx, &view, 1);
        cx.run_until_parked();
        feed(&view, |rows| {
            assert!(rows.failed().is_none());
            assert_eq!(rows.rows()[0], (100, 0));
            assert!(rows.goes_on(), "more to read");
        });
    }

    #[test]
    fn a_top_read_asked_while_one_out_is_refused_still_runs() {
        let mut cx = TestAppContext::new();
        let (_posts, view) = three_pages(&mut cx);
        cx.host().refuse::<Query<Feed>>("not_found", "no such feed");
        cx.update(&view, |newest, _, cx| {
            let rows = newest.feed();
            rows.read_top(1, cx);
            rows.read_top(1, cx);
        });
        cx.run_until_parked();
        assert_eq!(
            feed_asked(&cx)[3..],
            [None, None],
            "the read asked meanwhile ran after the refusal"
        );
        feed(&view, |rows| assert!(rows.failed().is_none()));
    }

    #[test]
    fn a_top_read_of_a_listing_with_nothing_held_reads_its_first_page() {
        let mut cx = TestAppContext::new();
        let posts = post(&cx, 0);
        let view = cx.open::<Newest>();
        assert!(seqs(&view).is_empty());
        posts.write(|posts| posts.push((1, 0)));
        read_top(&mut cx, &view, 1);
        cx.run_until_parked();
        assert_eq!(feed_asked(&cx), [None, None]);
        assert_eq!(seqs(&view), [1]);
    }
}
