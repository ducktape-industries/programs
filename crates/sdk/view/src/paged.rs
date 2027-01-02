//! A cursored listing read as far as its list is scrolled, held in a slot of the view that
//! shows it and kept current: the pages held stand on the node (`asks`).
use std::future::Future;
use std::ops::Range;
use std::rc::Rc;

use ::design::wanted::Wanted;
use futures::FutureExt;
use futures::future::LocalBoxFuture;

use crate::asks::{Asks, Given, Landed, Reading};
use crate::design::{Further, Newer};
use crate::executor::Run;
use crate::host::{Error, Page};
use crate::{AsyncApp, Context, Task, WeakEntity, Whence};

type Ask<T> =
    Rc<dyn Fn(&Reading, Option<Vec<u8>>) -> LocalBoxFuture<'static, Result<Page<T>, Error>>>;
type At<T, V> = Rc<dyn Fn(&mut V) -> Option<&mut Paged<T, V>>>;
type Moved<V> = Rc<dyn Fn(&mut V, &mut Context<V>)>;
type Told<V> = Box<dyn FnOnce(&mut V, &mut Context<V>)>;

/// A cursored listing held a page at a time in a slot of the view `V` that shows it, which `at`
/// finds: it reads into that slot, notifies the view when its rows move, and replacing or
/// dropping the slot cancels the read on its way. Each page held stands on the node, and is asked
/// again by no write above it: where rows came or went, the walk reads what is new up to the next
/// row a page held ended on, and goes on with the pages held after that one, so one new row at
/// the top asks one page however many are held, in a listing whose cursor names a row. `ask` runs for
/// a page held only once something it was answered moved: what a page's rows are made of is what it
/// asks. As the top grows, the end goes, back to the rows the list was read to, or the rows shown
/// stay and what comes above them is counted ([`stays`](Self::stays)). A `stale` cursor reads the
/// listing again from its first page; any other refusal takes the rows' place only while none are held.
/// Its answers land in it alone: where `at` finds another listing by then, since the view has put this
/// one away whole, nobody is told them, and this one [`is_at_rest`](Self::is_at_rest) once it is back.
pub struct Paged<T, V> {
    ask: Ask<T>,
    at: At<T, V>,
    moved: Option<Moved<V>>,
    awaited: Vec<Told<V>>,
    asks: Asks,
    rows: Vec<T>,
    held: Vec<Held>,
    next: Option<Vec<u8>>,
    /// The rows held when the list last read on.
    depth: usize,
    reading: Option<(usize, Task<()>)>,
    hearing: Option<Task<()>>,
    failed: Option<Error>,
    refused: Option<(usize, Error)>,
    reached: Range<usize>,
    shown: Wanted<Option<Range<usize>>>,
    _heeding: Task<()>,
    stays: bool,
    came: Option<Came<T>>,
    before: Option<Before<T>>,
}

/// The rows that came above those shown since they were read, the newest first: whether that is all
/// of them, and whether they were asked for.
struct Came<T> {
    rows: Vec<T>,
    is_all: bool,
    is_asked_for: bool,
}

/// What stands until the first page of a listing asked in place of another: the rows the other was
/// answered, none too, and whether it went on.
struct Before<T> {
    rows: Vec<T>,
    goes_on: bool,
}

/// A page held: the cursor that asked it, where its rows end, and the answers they were made of,
/// unless some of its rows were cut or it is to be asked anew.
struct Held {
    after: Option<Vec<u8>>,
    end: usize,
    given: Option<Given>,
}

struct Walked<T> {
    rows: Vec<T>,
    held: Vec<Held>,
    next: Option<Vec<u8>>,
}

/// How far a walk goes: past `pages` of the `held` pages there were, or to `depth` rows.
struct Until {
    pages: usize,
    held: usize,
    depth: usize,
}

/// Where a page read has the last row of a page held: how many of those are then passed, where
/// that row ends, and the cursor that asked the held page after it.
struct Met {
    passed: usize,
    end: usize,
    next: Option<Vec<u8>>,
}

/// What a page had past the row a held one ends on. The held page after it begins with these rows,
/// or the walk takes them back and goes on with the cursor their own page gave.
struct Cut<T> {
    rows: Vec<T>,
    next: Option<Vec<u8>>,
    given: Option<Given>,
    passed: usize,
}

impl<T: PartialEq> Cut<T> {
    fn goes_on_in(&self, page: &Result<Page<T>, Error>) -> bool {
        let first = page.as_ref().ok().and_then(|(rows, _)| rows.first());
        first.is_some() && first == self.rows.first()
    }
}

impl<T> Walked<T> {
    fn new() -> Self {
        Walked {
            rows: Vec::new(),
            held: Vec::new(),
            next: None,
        }
    }

    fn take(&mut self, after: Option<Vec<u8>>, (rows, next): Page<T>, given: Given) {
        self.rows.extend(rows);
        let (end, given) = (self.rows.len(), Some(given));
        self.held.push(Held { after, end, given });
        self.next = next;
    }

    fn cut(&mut self, met: Met, passed: usize) -> Cut<T> {
        let rows = self.rows.split_off(met.end);
        let given = self.held.last_mut().and_then(|page| {
            page.end = met.end;
            page.given.take()
        });
        let next = std::mem::replace(&mut self.next, met.next);
        Cut {
            rows,
            next,
            given,
            passed,
        }
    }

    fn take_back(&mut self, cut: Cut<T>) {
        self.rows.extend(cut.rows);
        if let Some(page) = self.held.last_mut() {
            (page.end, page.given) = (self.rows.len(), cut.given);
        }
        self.next = cut.next;
    }

    fn is_over(&self, passed: usize, until: &Until) -> bool {
        self.next.is_none() | (passed >= until.pages) | (self.rows.len() >= until.depth)
    }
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
        let is_known = (rows == self.reached && is_answered) || self.stands_in();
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
        (self.before.as_ref()).map_or(&self.rows, |before| &before.rows)
    }

    /// How many rows a list of this shows: the rows held, and one more
    /// while the listing goes on, which the list draws as loading.
    pub fn count(&self) -> usize {
        self.rows().len() + usize::from(self.goes_on())
    }

    pub fn goes_on(&self) -> bool {
        (self.before.as_ref()).map_or(self.next.is_some(), |before| before.goes_on)
    }

    /// Nothing is read yet: the first page is on its way, and no listing before it stands.
    pub fn is_loading(&self) -> bool {
        self.held.is_empty() && self.failed.is_none() && self.before.is_none()
    }

    /// The rows are those of the listing this one was asked in place of ([`after`](Self::after)).
    pub fn stands_in(&self) -> bool {
        self.before.is_some()
    }

    /// The rows of a list that [`stays`](Self::stays) that came above those shown.
    pub fn newer(&self) -> Option<Newer> {
        let came = self.came.as_ref()?;
        Some(Newer {
            rows: came.rows.len(),
            is_all: came.is_all,
            is_reading: came.is_asked_for,
        })
    }

    /// Every row read, shown or not, from the newest.
    pub fn known(&self) -> impl Iterator<Item = &T> {
        let above = self.came.iter().flat_map(|came| &came.rows);
        above.chain(self.rows())
    }

    /// Nothing is heard or read for it: it was told to [`rest`](Self::rest), or was put away whole
    /// while what it read or heard was over. [`reread`](Self::reread) goes on with it.
    pub fn is_at_rest(&self) -> bool {
        let mut tasks = self.tasks().peekable();
        tasks.peek().is_none() || tasks.any(Task::is_over)
    }

    fn tasks(&self) -> impl Iterator<Item = &Task<()>> {
        let reading = self.reading.as_ref().map(|(_, task)| task);
        reading.into_iter().chain(&self.hearing)
    }

    /// How many pages the read that is out goes to.
    fn reads_to(&self) -> Option<usize> {
        let (pages, task) = self.reading.as_ref()?;
        (!task.is_over()).then_some(*pages)
    }

    pub fn is_reading_more(&self) -> bool {
        let reads_on = |pages| pages > self.held.len();
        !self.stands_in() && self.reads_to().is_some_and(reads_on)
    }

    pub fn failed(&self) -> Option<&Error> {
        self.failed.as_ref()
    }

    pub fn refused(&self) -> Option<&Error> {
        self.refused.as_ref().map(|(_, refusal)| refusal)
    }

    pub fn further(&self) -> Further<'_> {
        let refused = self.refused().filter(|_| self.is_refused_further());
        Further::of(self.goes_on(), self.is_reading_more(), refused)
    }

    pub fn stale(&self) -> Option<&Error> {
        self.refused().filter(|_| !self.is_refused_further())
    }

    fn is_refused_further(&self) -> bool {
        (self.refused.as_ref()).is_some_and(|(pages, _)| *pages > self.held.len())
    }
}

impl<T: PartialEq + Clone + 'static, V: 'static> Paged<T, V> {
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
            depth: 1,
            reading: None,
            hearing: None,
            failed: None,
            refused: None,
            reached: 0..0,
            shown,
            _heeding: heeding,
            stays: false,
            came: None,
            before: None,
        };
        paged.read(1, cx);
        paged
    }

    /// The rows shown stand still under the person reading them: what comes above them is counted
    /// ([`newer`](Self::newer)), and comes in once asked for ([`show_newer`](Self::show_newer)). For
    /// a log: its rows come at the top and change no more, and its cursor names a row.
    pub fn stays(mut self) -> Self {
        self.stays = true;
        self
    }

    /// Asks other words than `last`: a listing whose question a person writes, as a search does. What
    /// `last` was answered, nothing too, stays on screen until the first page of this one lands, so a
    /// letter typed neither empties the list nor says that it reads.
    pub fn after(mut self, last: Option<Self>) -> Self {
        self.before = last.and_then(Self::answered);
        self
    }

    fn answered(self) -> Option<Before<T>> {
        if self.before.is_some() {
            return self.before;
        }
        let is_answered = !self.held.is_empty();
        is_answered.then(|| Before {
            goes_on: self.next.is_some(),
            rows: self.rows,
        })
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
        match self.reads_to() {
            None => self.read_next(after, cx),
            Some(pages) if pages > self.held.len() => {}
            Some(_) => self.read(self.held.len() + 1, cx),
        }
    }

    fn read_next(&mut self, after: Vec<u8>, cx: &mut Context<V>) {
        self.asks.let_go_refused();
        let given = Given::default();
        let page = (self.ask)(
            &self.asks.starting().reading_into(&given),
            Some(after.clone()),
        );
        let at = self.at.clone();
        let task = cx.spawn(async move |view, cx| {
            let page = page.await;
            let run = cx.run();
            let _ = view.update(cx, |view, cx| {
                let Some(paged) = holder(&run, view, &at) else {
                    return;
                };
                paged.reading = None;
                match page {
                    Ok((rows, next)) => {
                        paged.asks.landed(Landed::Further);
                        paged.refused = None;
                        paged.rows.extend(rows);
                        let (after, given) = (Some(after), Some(given));
                        let end = paged.rows.len();
                        paged.held.push(Held { after, end, given });
                        paged.next = next;
                        paged.depth = end.max(1);
                    }
                    Err(refusal) if refusal.code == ::error::code::STALE => {
                        return paged.walk(paged.held.len() + 1, true, cx);
                    }
                    Err(_) if paged.asks.waits_for_a_node() => {
                        return paged.read(paged.held.len() + 1, cx);
                    }
                    Err(refusal) => {
                        paged.asks.landed(Landed::Refused);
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
        let is_read_again = self.failed.is_some() | self.stale().is_some();
        if is_read_again {
            return self.reread(cx);
        }
        let was_on_its_way = self.is_reading_more();
        match self.is_refused_further() {
            true => self.ask_the_refused_page(cx),
            false => self.reach(0..self.count(), cx),
        }
        if self.is_reading_more() != was_on_its_way {
            cx.notify();
        }
    }

    fn ask_the_refused_page(&mut self, cx: &mut Context<V>) {
        let is_asked = self.reads_to().is_some() | !self.is_refused_further();
        if let Some(after) = self.next.clone().filter(|_| !is_asked) {
            self.read_next(after, cx);
        }
    }

    pub fn reread(&mut self, cx: &mut Context<V>) {
        self.asks.let_go_refused();
        for page in &mut self.held {
            page.given = None;
        }
        let wanted = self.wanted();
        self.answer_who_asked(cx);
        self.read(wanted, cx);
    }

    fn answer_who_asked(&mut self, cx: &mut Context<V>) {
        let is_refused = self.failed.is_some() | self.refused.is_some();
        if cx.by_hand() & is_refused {
            (self.failed, self.refused) = (None, None);
            cx.notify();
        }
    }

    /// Brings in the rows that came above those shown, all those read to staying.
    pub fn show_newer(&mut self, cx: &mut Context<V>) {
        let Some(came) = self.came.as_mut().filter(|came| !came.is_asked_for) else {
            return;
        };
        came.is_asked_for = true;
        self.read(self.wanted(), cx);
        cx.notify();
    }

    /// Reads the first page alone, as a list just opened does.
    pub fn start_over(&mut self, cx: &mut Context<V>) {
        self.depth = 1;
        self.read(1, cx);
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
        let asks = self.asks.begin();
        self.hearing = None;
        let (ask, at) = (self.ask.clone(), self.at.clone());
        let reads_on = pages > self.held.len();
        let until = Until {
            pages,
            held: if anew { 0 } else { self.held.len() },
            depth: if reads_on {
                self.rows.len() + 1
            } else {
                self.depth
            },
        };
        let task = cx.spawn(async move |view, cx| {
            let walked = walk(&view, cx, &at, &ask, &asks, until).await;
            let run = cx.run();
            let _ = view.update(cx, |view, cx| {
                let Some(paged) = holder(&run, view, &at) else {
                    return;
                };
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
        self.before = None;
        self.asks.landed(Landed::of(&walked));
        let moved = match walked {
            Ok(walked) => {
                let goes_on_moved = walked.next.is_some() != self.next.is_some();
                let first = self.held.is_empty();
                let moved =
                    first || goes_on_moved || self.failed.is_some() || self.rows != walked.rows;
                if wanted > self.held.len() {
                    self.depth = walked.rows.len().max(1);
                }
                (self.rows, self.held, self.next) = (walked.rows, walked.held, walked.next);
                (self.failed, self.came) = (None, None);
                if self.refused.take().is_some() {
                    cx.notify();
                }
                moved
            }
            Err(refusal) => {
                if let Some(came) = &mut self.came {
                    came.is_asked_for = false;
                }
                self.was_refused(wanted, refusal, cx)
            }
        };
        match self.asks.has_moved() {
            true => self.follow(self.asks.whence(), cx),
            false => self.hear(cx),
        }
        moved
    }

    fn hear(&mut self, cx: &mut Context<V>) {
        let (whence, at) = (self.asks.whence(), self.at.clone());
        let heard = self.asks.moved_or_given(whence);
        self.hearing = Some(cx.spawn_hearing(async move |view, cx| {
            heard.await;
            let run = cx.run();
            let _ = view.update(cx, |view, cx| {
                let Some(paged) = holder(&run, view, &at) else {
                    return;
                };
                match paged.asks.has_moved() {
                    true => paged.follow(whence, cx),
                    false => paged.hear(cx),
                }
            });
        }));
    }

    /// Takes in what moved. Rows as they were last heard are not what the person reads yet: the
    /// node's own answer takes their place whole.
    fn follow(&mut self, whence: Whence, cx: &mut Context<V>) {
        let is_read_now = !self.rows.is_empty() & (whence == Whence::Node);
        match self.stays & is_read_now {
            true => {
                self.ask_the_refused_page(cx);
                self.look_above(cx);
            }
            false => self.read(self.wanted(), cx),
        }
    }

    fn look_above(&mut self, cx: &mut Context<V>) {
        let page = (self.ask)(&self.asks.begin_beside().reading(), None);
        let at = self.at.clone();
        self.hearing = Some(cx.spawn_hearing(async move |view, cx| {
            let page = page.await;
            let run = cx.run();
            let _ = view.update(cx, |view, cx| {
                if let Some(paged) = holder(&run, view, &at) {
                    paged.saw_above(page, cx);
                }
            });
        }));
    }

    fn saw_above(&mut self, page: Result<Page<T>, Error>, cx: &mut Context<V>) {
        self.asks.landed(Landed::Beside);
        match page {
            Ok((rows, _)) => {
                let was_stale = self.stale().is_some();
                if was_stale {
                    self.refused = None;
                }
                if self.counts(rows) | was_stale {
                    cx.notify();
                }
            }
            Err(refusal) => {
                self.was_refused(self.wanted(), refusal, cx);
            }
        }
        self.hear(cx);
    }

    /// Counts the rows of the first page above the newest seen so far, and says whether there are any.
    fn counts(&mut self, page: Vec<T>) -> bool {
        let seen = self.known().next();
        let at = page.iter().position(|row| Some(row) == seen);
        let mut rows = page;
        rows.truncate(at.unwrap_or(rows.len()));
        if rows.is_empty() {
            return false;
        }
        let came = self.came.take();
        let was_all = came.as_ref().is_none_or(|came| came.is_all);
        rows.extend(came.into_iter().flat_map(|came| came.rows));
        self.came = Some(Came {
            rows,
            is_all: was_all & at.is_some(),
            is_asked_for: false,
        });
        true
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

    /// The page of the pages `held` that `after` asked, while everything it was made of stands.
    fn kept(&self, mut held: Range<usize>, after: &Option<Vec<u8>>) -> Option<(Page<T>, Given)> {
        let page_at = |index: usize| self.held.get(index);
        let index = held.find(|index| page_at(*index).is_some_and(|page| page.after == *after))?;
        let page = page_at(index)?;
        let given = page.given.clone().filter(|given| self.asks.stands(given))?;
        let start = index.checked_sub(1).and_then(page_at);
        let rows = self.rows[start.map_or(0, |before| before.end)..page.end].to_vec();
        let next = match page_at(index + 1) {
            Some(next) => next.after.clone(),
            None => self.next.clone(),
        };
        Some(((rows, next), given))
    }

    /// The page read ends `rows` from `start` on: where it has the last row of one of the pages
    /// `held`, the first where it ends on that very row, else the farthest.
    fn meets(&self, held: Range<usize>, rows: &[T], start: usize) -> Option<Met> {
        let last_of = |index: usize| {
            let page = self.held.get(index)?;
            self.rows.get(page.end.checked_sub(1)?)
        };
        let first = held.clone().next()?;
        let (index, end) = match last_of(first) == rows.last() {
            true => (first, rows.len()),
            false => held.rev().find_map(|index| {
                let last = last_of(index)?;
                let at = rows[start..].iter().rposition(|row| row == last)?;
                Some((index, start + at + 1))
            })?,
        };
        let after = self.held.get(index + 1);
        Some(Met {
            passed: index + 1,
            end,
            next: after.and_then(|page| page.after.clone()),
        })
    }
}

/// The listing that holds the task `run` is of: none where the view has put it away whole.
fn holder<'view, T, V>(
    run: &Run,
    view: &'view mut V,
    at: &At<T, V>,
) -> Option<&'view mut Paged<T, V>> {
    at(view).filter(|paged| paged.tasks().any(|task| task.is(run)))
}

fn told<T, V: 'static>(view: &mut V, at: &At<T, V>, cx: &mut Context<V>) {
    cx.notify();
    let moved = at(view).and_then(|paged| paged.moved.clone());
    if let Some(moved) = moved {
        moved(view, cx);
    }
}

async fn walk<T: PartialEq + Clone + 'static, V: 'static>(
    view: &WeakEntity<V>,
    cx: &mut AsyncApp,
    at: &At<T, V>,
    ask: &Ask<T>,
    asks: &Asks,
    mut until: Until,
) -> Result<Walked<T>, Error> {
    let run = cx.run();
    let mut walked = Walked::new();
    let mut after: Option<Vec<u8>> = None;
    let mut cut: Option<Cut<T>> = None;
    let mut passed = 0;
    loop {
        let kept = view.update(cx, |view, _| {
            let held = passed..until.held;
            holder(&run, view, at).and_then(|paged| paged.kept(held, &after))
        });
        let (page, given) = match kept.ok().flatten() {
            Some((page, given)) => (Ok(page), given),
            None => {
                let given = Given::default();
                let page = ask(&asks.reading_into(&given), after.clone()).await;
                (page, given)
            }
        };
        let stale = page
            .as_ref()
            .is_err_and(|refusal| refusal.code == ::error::code::STALE);
        let elsewhere = cut.take().filter(|cut| !cut.goes_on_in(&page));
        if let Some(cut) = elsewhere {
            passed = cut.passed;
            walked.take_back(cut);
            if stale {
                (until.held, passed) = (0, walked.held.len());
            }
        } else {
            let started_over = after.is_some() && stale;
            if started_over {
                (walked, after, passed) = (Walked::new(), None, 0);
                until.held = 0;
                continue;
            }
            let start = walked.rows.len();
            walked.take(after.clone(), page?, given);
            let met = view.update(cx, |view, _| {
                let held = passed..until.held;
                holder(&run, view, at).and_then(|paged| paged.meets(held, &walked.rows, start))
            });
            let before = passed;
            match met.ok().flatten() {
                None => passed += usize::from(passed >= until.held),
                Some(met) => {
                    passed = met.passed;
                    let has_more = met.end < walked.rows.len();
                    let goes_on_elsewhere = (passed < until.held) & (met.next != after);
                    if has_more & goes_on_elsewhere & !walked.is_over(passed, &until) {
                        cut = Some(walked.cut(met, before));
                    }
                }
            }
        }
        if walked.is_over(passed, &until) {
            return Ok(walked);
        }
        after = walked.next.clone();
    }
}

#[cfg(test)]
mod tests {
    use super::{Further, Newer, Paged};
    use crate::host::Page;
    use crate::methods::{self, Capability, Method, Program, Query};
    use crate::schema::tests::{host_with_plain, plain_section};
    use crate::testing::{FakeHost, TestAppContext};
    use crate::wire::Event;
    use crate::{
        ClickEvent, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render, Role,
        StatefulInteractiveElement, Styled, View, Window,
    };
    use serde::{Deserialize, Serialize};
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeMap;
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
        /// How many times a page was worked out.
        #[serde(skip)]
        worked_out: Rc<Cell<usize>>,
        #[serde(skip)]
        beside: Rc<Cell<Beside>>,
        #[serde(skip)]
        stays: bool,
    }
    /// What a page reads beside its question.
    #[derive(Clone, Copy, Default)]
    enum Beside {
        #[default]
        Nothing,
        AManifest,
        AnInterface,
    }
    impl History {
        fn read(&mut self, cx: &mut Context<Self>) {
            let (worked_out, beside) = (self.worked_out.clone(), self.beside.clone());
            let page = move |reading: &crate::Reading, after| {
                worked_out.set(worked_out.get() + 1);
                let (host, beside) = (reading.host(), beside.get());
                let page = host.ask::<Query<Numbers>>(after);
                async move {
                    match beside {
                        Beside::Nothing => {}
                        Beside::AManifest => {
                            let code = "sha256:00".to_owned();
                            let _ = host.ask::<methods::BlobManifest>(code).await;
                        }
                        Beside::AnInterface => {
                            let _ = crate::schema::read(&host, "plain").await;
                        }
                    }
                    page.await
                }
            };
            let rows = Paged::new(page, |history: &mut History| history.rows.as_mut(), cx)
                .on_moved(|history: &mut History, _| history.moved += 1);
            self.rows = Some(match self.stays {
                true => rows.stays(),
                false => rows,
            });
        }

        fn listing(&mut self) -> &mut Paged<u64, History> {
            self.rows.as_mut().expect("attach built it")
        }
    }
    impl View for History {
        const NAME: &'static str = "History";
        const CAPABILITIES: &'static [Capability] = &[
            Capability::Program,
            Capability::Store,
            Capability::Blob,
            Capability::Host,
        ];
        fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
            self.read(cx);
        }
    }
    impl Render for History {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let rows = self.listing();
            if let Some(refusal) = rows.failed() {
                let again = cx.listener(|history: &mut History, _: &ClickEvent, _, cx| {
                    history.listing().reread(cx);
                });
                return crate::div()
                    .id("again")
                    .role(Role::Button)
                    .focusable()
                    .on_click(again)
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

    fn outrun() -> crate::host::Error {
        crate::host::Error::new(::error::code::STALE, "the listing changed; restart it")
    }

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
                Some(_) => return Err(outrun()),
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
        let remembered = crate::snapshot::Remembered {
            answers,
            time: None,
            words: None,
            landing: None,
        };
        let state = crate::snapshot::remembering(view, &remembered).unwrap();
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
    fn a_page_opened_again_hears_what_lasts_of_the_host_as_it_last_did() {
        let beside_a_manifest: fn(&mut History) = |history| history.beside.set(Beside::AManifest);
        let of_a_view = |view| methods::Manifested { size: 1, view };
        let unread = methods::CarriedView {
            size: 1,
            manifest: None,
        };
        let answers = [
            (Some(of_a_view(None)), PER_PAGE as usize),
            (Some(of_a_view(Some(unread))), 0),
            (None, 0),
        ];
        for (manifest, shown) in answers {
            let mut cx = TestAppContext::new();
            serve(&cx, 100);
            cx.host()
                .handle::<methods::BlobManifest>(move |_| Ok(manifest.clone()));
            cx.open_dressed::<History>(beside_a_manifest);
            let state = cx.snapshot().unwrap();
            let mut cx = TestAppContext::new();
            cx.host().never::<Query<Numbers>>();
            cx.host().never::<methods::BlobManifest>();
            let view = cx
                .restore_dressed::<History>(&state, beside_a_manifest)
                .unwrap();
            rows(&view, |rows| assert_eq!(rows.rows().len(), shown));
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

    /// What a listing's cursor holds beside its place: nothing, the rows before it in place of the
    /// last row's own, or the writes it was made after, which the next write outruns.
    #[derive(Clone, Copy, PartialEq)]
    enum Cursors {
        NameARow,
        CountRows,
        PinWrites,
    }

    /// A listing newest first: each row under the place it is listed at, the highest first.
    #[derive(Clone)]
    struct Newest {
        rows: Rc<RefCell<BTreeMap<u64, u64>>>,
        writes: Rc<Cell<u64>>,
        cursors: Cursors,
    }

    impl Newest {
        fn of(rows: u64, cursors: Cursors) -> Newest {
            Newest {
                rows: Rc::new(RefCell::new((0..rows).map(|row| (row, row)).collect())),
                writes: Rc::default(),
                cursors,
            }
        }

        fn answers(&self, cx: &TestAppContext) {
            let served = self.clone();
            cx.host()
                .handle::<Query<Numbers>>(move |after| served.page(after));
        }

        fn newest(&self, count: usize) -> Vec<u64> {
            let rows = self.rows.borrow();
            rows.values().rev().take(count).copied().collect()
        }

        fn pin(&self) -> u64 {
            match self.cursors {
                Cursors::PinWrites => self.writes.get(),
                Cursors::NameARow | Cursors::CountRows => 0,
            }
        }

        fn page(&self, after: Option<Vec<u8>>) -> Result<Page<u64>, crate::host::Error> {
            let number = |bytes: &[u8]| u64::from_be_bytes(bytes.try_into().unwrap());
            let after = after.map(|cursor| (number(&cursor[..8]), number(&cursor[8..])));
            if after.is_some_and(|(pin, _)| pin != self.pin()) {
                return Err(outrun());
            }
            let at = after.map(|(_, at)| at);
            let (skipped, below) = match self.cursors {
                Cursors::CountRows => (at.unwrap_or(0), u64::MAX),
                Cursors::NameARow | Cursors::PinWrites => (0, at.unwrap_or(u64::MAX)),
            };
            let rows = self.rows.borrow();
            let newest = rows.iter().rev().map(|(place, row)| (*place, *row));
            let mut left = newest
                .filter(|(place, _)| *place < below)
                .skip(skipped as usize)
                .peekable();
            let page: Vec<_> = left.by_ref().take(PER_PAGE as usize).collect();
            let next = left.peek().and(page.last()).map(|(place, _)| {
                let at = match self.cursors {
                    Cursors::CountRows => skipped + PER_PAGE,
                    Cursors::NameARow | Cursors::PinWrites => *place,
                };
                [self.pin(), at].map(u64::to_be_bytes).concat()
            });
            Ok((page.into_iter().map(|(_, row)| row).collect(), next))
        }

        fn add(&self, row: u64) {
            let mut rows = self.rows.borrow_mut();
            let top = rows.keys().next_back().map_or(0, |place| place + 1);
            rows.insert(top, row);
            self.writes.set(self.writes.get() + 1);
        }

        fn remove(&self, row: u64) {
            self.rows.borrow_mut().retain(|_, held| *held != row);
            self.writes.set(self.writes.get() + 1);
        }
    }

    struct Read {
        cx: TestAppContext,
        listing: Newest,
        view: Entity<History>,
    }

    impl Read {
        /// A listing of 10,000 rows, its newest the highest, read `pages` pages far.
        fn to(pages: usize, cursors: Cursors) -> Read {
            Read::dressed(pages, cursors, |_| {})
        }

        /// The same, whose rows stay as more come above them.
        fn staying(pages: usize) -> Read {
            Read::dressed(pages, Cursors::NameARow, STAYS)
        }

        fn dressed(pages: usize, cursors: Cursors, dress: fn(&mut History)) -> Read {
            let mut cx = TestAppContext::new();
            let listing = Newest::of(10_000, cursors);
            listing.answers(&cx);
            let view = cx.open_dressed::<History>(dress);
            for held in 1..pages {
                let end = held * PER_PAGE as usize;
                cx.simulate_range("history", end - 14..end);
            }
            let read = Read { cx, listing, view };
            assert_eq!(read.asked(), pages);
            assert_eq!(read.held(), pages * PER_PAGE as usize);
            read
        }

        fn asked(&self) -> usize {
            self.cx.host().requests::<Query<Numbers>>().len()
        }

        fn held(&self) -> usize {
            rows(&self.view, |rows| rows.rows().len())
        }

        /// How many pages the write made the list ask.
        fn writes(&mut self, write: impl FnOnce(&Newest)) -> usize {
            let before = self.asked();
            write(&self.listing);
            self.cx.host().stand::<Numbers>().moved();
            self.cx.run_until_parked();
            self.asked() - before
        }

        /// How many pages the write made the list ask, which then shows what the listing holds.
        fn asks_after(&mut self, write: impl FnOnce(&Newest)) -> usize {
            let asked = self.writes(write);
            self.shows_the_newest();
            asked
        }

        fn shows_the_newest(&self) {
            rows(&self.view, |rows| {
                assert_eq!(rows.rows(), self.listing.newest(rows.rows().len()));
                assert!(rows.goes_on() && rows.refused().is_none());
                assert_eq!(rows.newer(), None);
            });
        }

        fn rows(&self) -> Vec<u64> {
            rows(&self.view, |rows| rows.rows().to_vec())
        }

        fn newer(&self) -> Option<Newer> {
            rows(&self.view, Paged::newer)
        }

        /// How many pages the list asked as the newer rows were asked for.
        fn shows_newer(&mut self) -> usize {
            let before = self.asked();
            self.cx.update(&self.view, |history, _, cx| {
                history.listing().show_newer(cx)
            });
            self.cx.run_until_parked();
            self.asked() - before
        }

        fn worked_out(&self) -> usize {
            self.view.read(|history| history.worked_out.get())
        }

        /// How many pages a new row at the top made the list work out.
        fn works_out_after(&mut self, row: u64) -> usize {
            let before = self.worked_out();
            self.asks_after(|listing| listing.add(row));
            self.worked_out() - before
        }
    }

    #[test]
    fn a_new_row_at_the_top_asks_one_page_however_far_the_list_was_read() {
        for (pages, asks) in [(1, 0), (2, 1), (20, 1)] {
            let mut read = Read::to(pages, Cursors::NameARow);
            for row in 10_000..10_003 {
                let asked = read.asks_after(|listing| listing.add(row));
                assert_eq!(asked, asks, "{pages} pages held, row {row}");
            }
        }
    }

    const STAYS: fn(&mut History) = |history| history.stays = true;

    fn came(rows: usize) -> Newer {
        Newer {
            rows,
            is_all: true,
            is_reading: false,
        }
    }

    #[test]
    fn a_list_that_stays_counts_what_comes_above_it_and_takes_it_in_once_asked() {
        for (pages, asks) in [(1, 0), (2, 1), (20, 1)] {
            let mut read = Read::staying(pages);
            let shown = read.rows();
            for (count, row) in (1..=3).zip(10_000..) {
                let asked = read.writes(|listing| listing.add(row));
                assert_eq!(asked, 0, "{pages} pages held, row {row}");
                assert_eq!(read.rows(), shown, "{pages} pages held, row {row}");
                assert_eq!(read.newer(), Some(came(count)));
                rows(&read.view, |rows| {
                    assert_eq!(rows.known().next(), Some(&row));
                    assert_eq!(rows.known().count(), shown.len() + count);
                });
            }
            assert_eq!(read.shows_newer(), asks, "{pages} pages held");
            read.shows_the_newest();
            assert!(read.held() >= shown.len());
        }
    }

    #[test]
    fn what_comes_above_a_list_is_all_counted_unless_more_than_a_page_comes_at_once() {
        let mut read = Read::staying(1);
        let mut row = 10_000..;
        let mut come = |read: &mut Read, rows: usize| {
            let rows: Vec<u64> = row.by_ref().take(rows).collect();
            read.writes(|listing| rows.iter().for_each(|row| listing.add(*row)));
            read.newer()
        };
        assert_eq!(come(&mut read, 40), Some(came(40)));
        assert_eq!(come(&mut read, 40), Some(came(80)));
        let page = PER_PAGE as usize;
        let at_least = |rows| {
            Some(Newer {
                is_all: false,
                ..came(rows)
            })
        };
        assert_eq!(come(&mut read, page + 1), at_least(80 + page));
        assert_eq!(come(&mut read, 1), at_least(81 + page));
    }

    #[test]
    fn a_list_that_stays_reads_on_from_where_it_stands() {
        let mut read = Read::staying(1);
        read.writes(|listing| listing.add(10_000));
        let page = PER_PAGE as usize;
        read.cx.simulate_range("history", page - 14..page);
        let shown: Vec<u64> = (10_000 - 2 * PER_PAGE..10_000).rev().collect();
        assert_eq!(read.rows(), shown);
        assert_eq!(read.newer(), Some(came(1)));
    }

    #[test]
    fn a_page_refused_under_a_list_that_stays_is_asked_again_and_moves_no_row_above_it() {
        let presses: fn(&mut Read) = |read| {
            read.cx
                .update(&read.view, |history, _, cx| history.listing().more(cx));
            read.cx.run_until_parked();
        };
        let writes: fn(&mut Read) = |read| {
            read.writes(|listing| listing.add(10_001));
        };
        for (is_asked_again, come) in [(presses, 1), (writes, 2)] {
            let mut read = Read::staying(1);
            read.writes(|listing| listing.add(10_000));
            let host = read.cx.host();
            host.refuse::<Query<Numbers>>("unreachable", "the link is down");
            let page = PER_PAGE as usize;
            read.cx.simulate_range("history", page - 14..page);
            rows(&read.view, |rows| {
                assert!(matches!(rows.further(), Further::Refused(_)));
            });
            read.listing.answers(&read.cx);
            is_asked_again(&mut read);
            let shown: Vec<u64> = (10_000 - 2 * PER_PAGE..10_000).rev().collect();
            assert_eq!(read.rows(), shown);
            assert_eq!(read.newer(), Some(came(come)));
            rows(&read.view, |rows| {
                assert_eq!(rows.further(), Further::Offered)
            });
        }
    }

    #[test]
    fn newer_rows_asked_for_and_refused_are_offered_again() {
        let mut read = Read::staying(2);
        let shown = read.rows();
        read.writes(|listing| listing.add(10_000));
        let host = read.cx.host();
        host.never::<Query<Numbers>>();
        assert_eq!(read.shows_newer(), 1);
        let on_their_way = Newer {
            is_reading: true,
            ..came(1)
        };
        assert_eq!(read.newer(), Some(on_their_way));
        assert_eq!(read.shows_newer(), 0, "they are asked for once");
        host.refuse::<Query<Numbers>>("unreachable", "the link is down");
        host.answer_held::<Query<Numbers>>();
        read.cx.run_until_parked();
        assert_eq!((read.rows(), read.newer()), (shown, Some(came(1))));
        rows(&read.view, |rows| assert!(rows.stale().is_some()));
        read.listing.answers(&read.cx);
        read.shows_newer();
        read.shows_the_newest();
    }

    #[test]
    fn a_list_that_starts_over_shows_its_newest_page_at_once() {
        let mut read = Read::staying(3);
        read.writes(|listing| listing.add(10_000));
        read.cx.simulate_range("history", 0..14);
        let asked = read.asked();
        read.cx.update(&read.view, |history, _, cx| {
            history.listing().start_over(cx)
        });
        read.cx.run_until_parked();
        assert_eq!(read.asked(), asked, "the first page stands answered");
        assert_eq!(read.held(), PER_PAGE as usize);
        read.shows_the_newest();
    }

    #[test]
    fn a_list_that_stays_takes_in_whole_what_it_had_no_rows_for() {
        let cx = &mut TestAppContext::new();
        let listing = Newest::of(0, Cursors::NameARow);
        listing.answers(cx);
        let view = cx.open_dressed::<History>(STAYS);
        for (shown, newer) in [(vec![7], None), (vec![7], Some(came(1)))] {
            listing.add(7 + listing.writes.get());
            cx.host().stand::<Numbers>().moved();
            cx.run_until_parked();
            rows(&view, |rows| {
                assert_eq!((rows.rows(), rows.newer()), (&shown[..], newer));
            });
        }
    }

    #[test]
    fn a_list_that_stays_opens_on_the_nodes_own_answer_over_the_one_it_last_heard() {
        for grew_while_away in [true, false] {
            let mut cx = TestAppContext::new();
            let listing = Newest::of(100, Cursors::NameARow);
            listing.answers(&cx);
            cx.open_dressed::<History>(STAYS);
            let state = cx.snapshot().unwrap();
            let mut cx = TestAppContext::new();
            cx.host().never::<Query<Numbers>>();
            let view = cx.restore_dressed::<History>(&state, STAYS).unwrap();
            let page = PER_PAGE as usize;
            let shows = |rows: Vec<u64>, newer: Option<Newer>| {
                view.read(|history| {
                    let listing = history.rows.as_ref().expect("attach built it");
                    assert_eq!((listing.rows(), listing.newer()), (&rows[..], newer));
                });
            };
            shows(listing.newest(page), None);
            if grew_while_away {
                listing.add(100);
            }
            listing.answers(&cx);
            cx.host().answer_held::<Query<Numbers>>();
            cx.run_until_parked();
            let shown = listing.newest(page);
            shows(shown.clone(), None);
            listing.add(101);
            cx.host().stand::<Numbers>().moved();
            cx.run_until_parked();
            shows(shown, Some(came(1)));
        }
    }

    #[test]
    fn a_page_held_is_worked_out_again_only_once_an_answer_of_its_moved() {
        for pages in [3, 20] {
            let mut read = Read::to(pages, Cursors::NameARow);
            for row in 10_000..10_003 {
                let worked_out = read.works_out_after(row);
                assert_eq!(worked_out, 2, "{pages} pages held, row {row}");
            }
        }
    }

    #[test]
    fn a_page_made_of_what_may_change_is_worked_out_until_all_it_heard_lasts() {
        type IsNotRead = fn(&FakeHost);
        let not_read_now: [(Beside, IsNotRead); 3] = [
            (Beside::AManifest, |host| {
                host.refuse::<methods::BlobManifest>("unavailable", "no node was reached");
            }),
            (Beside::AManifest, |host| {
                host.handle::<methods::BlobManifest>(|_| Ok(None));
            }),
            (Beside::AnInterface, |host| {
                host.handle::<methods::BlobSection>(|_| Ok(None));
            }),
        ];
        for (case, (beside, is_not_read)) in not_read_now.into_iter().enumerate() {
            let mut read = Read::to(3, Cursors::NameARow);
            host_with_plain(&mut read.cx);
            let host = read.cx.host();
            is_not_read(&host);
            read.cx.update(&read.view, |history, _, cx| {
                history.beside.set(beside);
                history.listing().reread(cx);
            });
            read.cx.run_until_parked();
            let worked_out = read.works_out_after(10_000);
            assert_eq!(worked_out, 4, "case {case}: all three, and the new one");
            host.handle::<methods::BlobManifest>(|_| {
                Ok(Some(methods::Manifested {
                    size: 1,
                    view: None,
                }))
            });
            host.handle::<methods::BlobSection>(|_| Ok(plain_section()));
            let worked_out = read.works_out_after(10_001);
            assert_eq!(worked_out, 4, "case {case}: all of them, once more");
            let worked_out = read.works_out_after(10_002);
            assert_eq!(worked_out, 2, "case {case}: all they heard lasts");
        }
    }

    #[test]
    fn a_list_left_open_as_its_top_grows_keeps_the_rows_it_was_read_to() {
        let mut read = Read::to(3, Cursors::NameARow);
        let (depth, page) = (read.held(), PER_PAGE as usize);
        for row in 10_000..10_200 {
            let asked = read.asks_after(|listing| listing.add(row));
            let held = read.held();
            assert_eq!(asked, 1, "row {row}");
            assert!((depth..depth + page).contains(&held), "{held} rows held");
        }
        let end = read.held();
        read.cx.simulate_range("history", end - 14..end);
        assert!(read.held() > end, "scrolled to its end, it reads on");
    }

    #[test]
    fn a_row_that_leaves_or_climbs_asks_only_the_pages_it_touches() {
        let page = PER_PAGE as usize;
        let ends_the_fifth = 10_000 - 5 * PER_PAGE;
        let mut read = Read::to(20, Cursors::NameARow);
        let left = read.asks_after(|listing| listing.remove(ends_the_fifth + 9));
        assert_eq!(
            (left, read.held()),
            (0, 20 * page - 1),
            "a row within a page"
        );
        let mut read = Read::to(20, Cursors::NameARow);
        let left = read.asks_after(|listing| listing.remove(ends_the_fifth));
        assert_eq!(
            (left, read.held()),
            (1, 20 * page - 1),
            "the row a page ends on"
        );
        let mut read = Read::to(20, Cursors::NameARow);
        let climbed = read.asks_after(|listing| {
            listing.remove(ends_the_fifth);
            listing.add(ends_the_fifth);
        });
        assert_eq!(
            (climbed, read.held()),
            (2, 20 * page),
            "it climbs to the top"
        );
        let mut read = Read::to(20, Cursors::NameARow);
        let grown = read.asks_after(|listing| (10_000..10_100).for_each(|row| listing.add(row)));
        assert_eq!(grown, 2, "more rows than a page holds");
        assert!((20 * page..21 * page).contains(&read.held()));
    }

    #[test]
    fn a_page_of_rows_that_comes_or_leaves_whole_is_neither_doubled_nor_skipped() {
        let page = PER_PAGE as usize;
        let come = 10_000..10_000 + PER_PAGE;
        for cursors in [Cursors::NameARow, Cursors::CountRows, Cursors::PinWrites] {
            for pages in [3, 20] {
                let mut read = Read::to(pages, cursors);
                read.cx.simulate_range("history", 0..14);
                read.asks_after(|listing| come.clone().for_each(|row| listing.add(row)));
                assert_eq!(read.held(), pages * page);
                read.asks_after(|listing| come.clone().for_each(|row| listing.remove(row)));
                assert_eq!(
                    read.held(),
                    (pages - 1) * page,
                    "a reader at the top is read no further"
                );
            }
        }
    }

    #[test]
    fn a_listing_whose_cursor_counts_rows_asks_nothing_new_and_shows_every_row_once() {
        let ends_the_fifth = 10_000 - 5 * PER_PAGE;
        let mut read = Read::to(20, Cursors::CountRows);
        assert_eq!(read.asks_after(|listing| listing.add(10_000)), 0);
        assert_eq!(read.held(), 20 * PER_PAGE as usize);
        read.asks_after(|listing| listing.remove(ends_the_fifth + 9));
        read.asks_after(|listing| listing.remove(ends_the_fifth));
        read.asks_after(|listing| (10_001..10_101).for_each(|row| listing.add(row)));
    }

    #[test]
    fn a_listing_whose_cursors_a_write_outruns_asks_each_page_once() {
        let mut read = Read::to(20, Cursors::PinWrites);
        for row in 10_000..10_003 {
            assert_eq!(read.asks_after(|listing| listing.add(row)), 19);
        }
        assert_eq!(read.held(), 20 * PER_PAGE as usize);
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

    fn asks_other_words(cx: &mut TestAppContext, view: &Entity<History>) {
        cx.update(view, |history, _, cx| {
            let last = history.rows.take();
            history.read(cx);
            history.rows = history.rows.take().map(|rows| rows.after(last));
            cx.notify();
        });
        cx.run_until_parked();
    }

    #[test]
    fn what_a_listing_was_answered_none_too_stays_until_the_one_after_it_is() {
        let mut cx = TestAppContext::new();
        let listing = serve(&cx, 100);
        let answers = |cx: &mut TestAppContext| {
            let served = listing.clone();
            cx.host()
                .handle::<Query<Numbers>>(move |after| served.page(after));
            cx.host().answer_held::<Query<Numbers>>();
            cx.run_until_parked();
        };
        let view = cx.open::<History>();
        cx.host().never::<Query<Numbers>>();
        for _ in 0..2 {
            asks_other_words(&mut cx, &view);
            rows(&view, |rows| {
                assert!(rows.stands_in() && !rows.is_loading());
                assert_eq!((rows.rows().len(), rows.count()), (64, 65));
            });
        }
        listing.len.set(0);
        answers(&mut cx);
        rows(&view, |rows| {
            assert!(!rows.stands_in() && rows.rows().is_empty())
        });
        cx.host().never::<Query<Numbers>>();
        asks_other_words(&mut cx, &view);
        rows(&view, |rows| {
            let says_none = rows.rows().is_empty() && !rows.is_loading();
            assert!(says_none, "none were found, and it does not say it reads");
        });
        listing.len.set(2);
        answers(&mut cx);
        rows(&view, |rows| assert_eq!(rows.rows(), [0, 1]));
    }

    #[test]
    fn a_listing_after_one_that_was_refused_shows_its_own_read() {
        let mut cx = TestAppContext::new();
        cx.host()
            .refuse::<Query<Numbers>>("not_found", "no such listing");
        let view = cx.open::<History>();
        cx.host().never::<Query<Numbers>>();
        asks_other_words(&mut cx, &view);
        rows(&view, |rows| {
            assert!(rows.is_loading() && !rows.stands_in())
        });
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
    fn a_refused_listing_a_person_asks_again_gives_way_to_its_read() {
        let mut cx = TestAppContext::new();
        cx.host()
            .refuse::<Query<Numbers>>("not_found", "no such listing");
        let view = cx.open::<History>();
        cx.run_until_parked();
        cx.host().never::<Query<Numbers>>();
        reread(&mut cx, &view);
        cx.tick(vec![]);
        rows(&view, |rows| assert!(rows.failed().is_some()));
        cx.simulate_click("again");
        rows(&view, |rows| assert!(rows.is_loading()));
        assert!(!cx.has_text("no such listing"), "{:?}", cx.texts());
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
    fn a_page_a_press_asks_for_says_it_reads_and_why_it_did_not_come() {
        let mut cx = TestAppContext::new();
        let listing = serve(&cx, 200);
        let view = cx.open::<History>();
        let more = |cx: &mut TestAppContext| {
            cx.update(&view, |history, _, cx| history.listing().more(cx));
            cx.run_until_parked();
        };
        rows(&view, |rows| assert_eq!(rows.further(), Further::Offered));
        cx.host().never::<Query<Numbers>>();
        more(&mut cx);
        rows(&view, |rows| assert_eq!(rows.further(), Further::Reading));
        let renders = cx.renders();
        more(&mut cx);
        assert_eq!(cx.renders(), renders, "the page asked for is on its way");
        cx.host()
            .refuse::<Query<Numbers>>("unreachable", "the link is down");
        cx.host().answer_held::<Query<Numbers>>();
        cx.run_until_parked();
        let down = crate::host::Error::new("unreachable", "the link is down");
        rows(&view, |rows| {
            assert_eq!(rows.further(), Further::Refused(&down));
            assert!(
                rows.stale().is_none(),
                "the rows held are as they were read"
            );
        });
        cx.host()
            .handle::<Query<Numbers>>(move |after| listing.page(after));
        more(&mut cx);
        more(&mut cx);
        more(&mut cx);
        rows(&view, |rows| {
            assert_eq!((rows.rows().len(), rows.further()), (200, Further::Ended))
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
    fn a_listing_put_away_whole_is_answered_for_no_other_and_goes_on_once_back() {
        let mut cx = TestAppContext::new();
        serve(&cx, 500);
        let view = cx.open::<History>();
        let turns = |cx: &mut TestAppContext, back: Option<Paged<u64, History>>| {
            let left = cx.update(&view, |history, _, cx| {
                let left = history.rows.take();
                match back {
                    Some(back) => history.rows = Some(back),
                    None => history.read(cx),
                }
                cx.notify();
                left
            });
            cx.run_until_parked();
            left
        };
        cx.host().never::<Query<Numbers>>();
        cx.simulate_range("history", 50..64);
        serve(&cx, 10);
        let left = turns(&mut cx, None);
        let listing = serve(&cx, 500);
        cx.host().answer_held::<Query<Numbers>>();
        cx.run_until_parked();
        rows(&view, |rows| assert_eq!(rows.rows().len(), 10, "its own"));
        turns(&mut cx, left);
        cx.simulate_range("history", 50..64);
        rows(&view, |rows| {
            assert_eq!(rows.rows().len(), 128, "the page that came meanwhile");
        });
        let left = turns(&mut cx, None);
        listing.len.set(100);
        cx.host().landed();
        cx.run_until_parked();
        turns(&mut cx, left);
        rows(&view, |rows| {
            assert!(rows.is_at_rest(), "it heard what moved")
        });
        reread(&mut cx, &view);
        cx.run_until_parked();
        rows(&view, |rows| {
            assert_eq!(rows.rows().len(), 100);
            assert!(!rows.is_at_rest());
        });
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
