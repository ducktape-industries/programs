//! What the reader's device keeps of the calendar, the days that are shown with what stands on
//! them, and the event that is open.
use std::collections::BTreeSet;

use borsh::{BorshDeserialize, BorshSerialize};
use calendar_contract::{
    Came, EventId, Item, List, Listed, PageRequest, Shown, Silent, There, Time, Whole, ask,
};
use view::Paged;
use view::prelude::*;

use crate::days::{At, Day, WEEK, date, monday};
use crate::endless::IN_SIGHT;
use crate::sends::ActId;
use crate::ui::Sight;
use crate::whom::{Everybody, Whom};
use crate::{Calendar, Route, laid};

/// How much one answer brings, and how many links are asked about in one question.
const ITEMS_AT_ONCE: u64 = 200;
const LISTS_AT_ONCE: u64 = 100;
const LINKS_AT_ONCE: u64 = 200;

/// How many days a plan shows.
const PLANNED_DAYS: Day = 6 * WEEK;

const KEPT: &str = "kept";

/// How many days are looked at together.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub(crate) enum Span {
    Day,
    #[default]
    Week,
    Month,
    Plan,
}

impl Span {
    /// The first and the last of the days that are shown around one, where they have an end.
    fn window(self, day: Day) -> (Day, Day) {
        let days = match self {
            Span::Day => return (day, day),
            Span::Week => WEEK,
            Span::Month => IN_SIGHT as Day * WEEK,
            Span::Plan => PLANNED_DAYS,
        };
        (monday(day), monday(day) + days - 1)
    }

    /// The day looked at after a step back or ahead.
    pub(crate) fn turned(self, day: Day, ahead: bool, is_listed: bool) -> Day {
        let way = if ahead { 1 } else { -1 };
        match self {
            Span::Day if !is_listed => day + way,
            Span::Day | Span::Week => day + way * WEEK,
            Span::Month => date(day).months_later(way).number(),
            Span::Plan => day + way * 4 * WEEK,
        }
    }
}

/// What a reader chose for themselves, which stays on their device.
#[derive(Clone, Debug, Default, PartialEq, BorshSerialize, BorshDeserialize)]
pub(crate) struct Kept {
    /// The place whose clock they go by, none for their device's.
    pub(crate) zone: Option<String>,
    pub(crate) span: Span,
    pub(crate) whom: Whom,
}

/// What stands on the days.
#[derive(Clone, Debug, PartialEq)]
#[allow(clippy::large_enum_variant)]
pub(crate) enum Thing {
    Event(Shown),
    Listed(Listed),
}

impl Thing {
    /// None for what tells of the days and stands on none.
    pub(crate) fn of(item: Item) -> Option<Thing> {
        match item {
            Item::Event(shown) => Some(Thing::Event(shown)),
            Item::Listed(listed) => Some(Thing::Listed(listed)),
            Item::Silent(_) => None,
        }
    }
}

/// A thing on the calendar, by what stays the same while it is there.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Of {
    Event(EventId, Time),
    /// Of another program: its address, and when it begins, since one that repeats has one address.
    Listed(String, String),
}

impl Of {
    pub(crate) fn item(item: &Thing) -> Of {
        match item {
            Thing::Event(shown) => Of::Event(shown.event, shown.time),
            Thing::Listed(listed) => Of::Listed(listed.address.clone(), listed.starts.clone()),
        }
    }

    /// What its element is named by.
    pub(crate) fn id(&self) -> String {
        match self {
            Of::Event(event, time) => {
                format!("calendar-{}", calendar_contract::id_of(*event, *time))
            }
            Of::Listed(address, starts) => format!("calendar-{address}-{starts}"),
        }
    }
}

/// What the days are asked by, whichever of them.
#[derive(Clone, Debug, PartialEq)]
struct Asked {
    zone: String,
    of: Vec<u64>,
    lists: Vec<String>,
}

/// Something that was let go of at another time.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Gone {
    pub(crate) of: Of,
    pub(crate) starts: At,
    pub(crate) ends: At,
}

/// It stands there until its row says another time than it did as it was let go of.
struct Put {
    gone: Gone,
    was: (At, At),
    /// What was sent to have it there, once something was.
    act: Option<ActId>,
}

/// Days that were asked for together, the first and the last of them.
struct Stretch {
    window: (Day, Day),
    days: Paged<Item, Calendar>,
}

#[derive(Default)]
pub(crate) struct Held {
    asked: Option<Asked>,
    /// In their order: the days in sight and those beside them.
    stretches: Vec<Stretch>,
    /// The rows as they are drawn, with what is on its way at the place it goes to.
    items: Vec<Thing>,
    /// The lists that some of these days are missing of, each once.
    silent: Vec<Silent>,
    put: Vec<Put>,
    pub(crate) sight: Sight,
    /// The empty hour a person on the keys walked to.
    pub(crate) hour: Option<At>,
}

#[derive(Default)]
pub(crate) struct Open {
    pub(crate) whole: Reread<Option<Whole>>,
    /// The field that adds a link or an event to it.
    pub(crate) adds: TextField,
    /// The reader pressed it on the days, or they were brought to it once.
    pub(crate) is_found: bool,
}

impl Open {
    pub(crate) fn whole(&self) -> Option<&Whole> {
        self.whole.ready().and_then(Option::as_ref)
    }

    pub(crate) fn of(&self) -> Option<Of> {
        let shown = &self.whole()?.shown;
        Some(Of::Event(shown.event, shown.time))
    }

    /// The events that lead to it, and those that wait for it.
    pub(crate) fn joined(&self) -> Vec<EventId> {
        let Some(whole) = self.whole() else {
            return Vec::new();
        };
        let steps = whole.before.iter().chain(&whole.later);
        steps.filter_map(|step| Some(step.read()?.event)).collect()
    }
}

impl Held {
    pub(crate) fn items(&self) -> &[Thing] {
        &self.items
    }

    /// The zone by whose clock what stands here was asked for.
    pub(crate) fn zone(&self) -> Option<&str> {
        self.asked.as_ref().map(|asked| asked.zone.as_str())
    }

    pub(crate) fn silent(&self) -> &[Silent] {
        &self.silent
    }

    pub(crate) fn find(&self, of: &Of) -> Option<&Thing> {
        self.items.iter().find(|item| Of::item(item) == *of)
    }

    /// What tells of some days: the stretch that was asked for just these, else all that hold some of
    /// them. What is read ahead of a turn can hold some of them too, and tells of the turn alone.
    fn telling(&self, (first, last): (Day, Day)) -> impl Iterator<Item = &Stretch> {
        let is_these = move |one: &Stretch| one.window == (first, last);
        let is_asked_for = self.stretches.iter().any(is_these);
        self.stretches.iter().filter(move |one| match is_asked_for {
            true => is_these(one),
            false => (one.window.0 <= last) & (first <= one.window.1),
        })
    }

    /// Why some of these days couldn't be read.
    pub(crate) fn failed(&self, days: (Day, Day)) -> Option<&view::host::Error> {
        self.telling(days).find_map(|one| one.days.failed())
    }

    /// Whether what stands on days that are asked for by themselves is known.
    pub(crate) fn has(&self, days: (Day, Day)) -> bool {
        let mut stretches = self.stretches.iter();
        stretches.any(|one| (one.window == days) & !one.days.is_loading())
    }

    /// Whether what stands on a day is known.
    pub(crate) fn is_read(&self, day: Day) -> bool {
        let here = |one: &&Stretch| (one.window.0..=one.window.1).contains(&day);
        let mut stretches = self.stretches.iter().filter(here);
        stretches.any(|one| !one.days.is_loading())
    }

    pub(crate) fn is_turned(&mut self) {
        self.hour = None;
        self.sight.turned();
    }

    fn stretch(&mut self, window: (Day, Day)) -> Option<&mut Paged<Item, Calendar>> {
        let mut stretches = self.stretches.iter_mut();
        let found = stretches.find(|one| one.window == window);
        found.map(|one| &mut one.days)
    }

    fn rows(&self) -> impl Iterator<Item = &Item> {
        self.stretches.iter().flat_map(|one| one.days.rows())
    }

    /// Each once: what lasts from one stretch into the next is told of in both.
    fn things(&self) -> Vec<Thing> {
        let mut met = BTreeSet::new();
        let things = self.rows().cloned().filter_map(Thing::of);
        things
            .filter(|thing| met.insert(Of::item(thing).id()))
            .collect()
    }

    pub(crate) fn goes(&mut self, gone: Gone) {
        let things = self.things();
        let row = things.iter().find(|row| Of::item(row) == gone.of);
        let Some(was) = row.and_then(laid::span) else {
            return;
        };
        self.put.retain(|other| other.gone.of != gone.of);
        self.put.push(Put {
            gone,
            was,
            act: None,
        });
        self.settle();
    }

    /// What was let go of is on its way there.
    pub(crate) fn is_sent(&mut self, of: &Of, act: ActId) {
        if let Some(put) = self.put.iter_mut().find(|put| put.gone.of == *of) {
            put.act = Some(act);
        }
    }

    /// What was let go of stands where its row has it: what an act was to move, else what nobody sent.
    pub(crate) fn comes_back(&mut self, act: Option<ActId>) {
        self.put.retain(|put| put.act != act);
        self.settle();
    }

    fn settle(&mut self) {
        let mut items = self.things();
        let mut silent: Vec<Silent> = Vec::new();
        for row in self.rows() {
            // each page of an answer tells of the lists it lacks
            if let Item::Silent(one) = row
                && !silent.iter().any(|other| other.list == one.list)
            {
                silent.push(one.clone());
            }
        }
        self.silent = silent;
        self.put.retain(|Put { gone, was, .. }| {
            let row = items.iter_mut().find(|row| Of::item(row) == gone.of);
            let Some(row) = row.filter(|row| laid::span(row) == Some(*was)) else {
                return false;
            };
            let (starts, ends) = match row {
                Thing::Event(shown) => (&mut shown.starts, &mut shown.ends),
                Thing::Listed(listed) => (&mut listed.starts, &mut listed.ends),
            };
            (*starts, *ends) = (gone.starts.written(), gone.ends.written());
            true
        });
        // by what they are where they begin together, so that what was let go of beside others keeps its
        // place among them as it is read again
        items.sort_by_cached_key(|item| {
            let starts = laid::span(item).map(|(starts, _)| starts.count());
            (starts, Of::item(item))
        });
        self.items = items;
    }
}

impl Calendar {
    pub(crate) fn reads_what_is_kept(&mut self, cx: &mut Context<Self>) {
        let kept = cx.store().get::<Kept>(KEPT);
        cx.hear(kept, |view, kept, cx| {
            let kept = kept.unwrap_or_else(|refused| {
                cx.log_refused("what this device keeps", &refused);
                None
            });
            view.kept.get_or_insert(kept.unwrap_or_default());
            view.takes_the_place();
            view.goes_by_another_clock(cx);
        })
        .detach();
    }

    /// Changes what the reader's device keeps.
    pub(crate) fn keeps(&mut self, change: impl FnOnce(&mut Kept), cx: &mut Context<Self>) {
        let kept = self.kept.get_or_insert_default();
        change(kept);
        cx.store().set(KEPT, kept);
    }

    pub(crate) fn span(&self) -> Span {
        self.kept.as_ref().map(|kept| kept.span).unwrap_or_default()
    }

    /// The first and the last day that are shown.
    pub(crate) fn window(&self) -> (Day, Day) {
        match self.endless() {
            Some(rows) => rows.window(),
            None => self.span().window(self.day()),
        }
    }

    /// Whether the days can't be drawn yet: it isn't known which they are, or nothing of them is here.
    /// Days without an end are drawn meanwhile, each saying whether it is read.
    pub(crate) fn is_coming(&self) -> bool {
        let is_known = self.kept.is_some() & (self.now != 0);
        !(is_known & (self.endless().is_some() | self.held.has(self.window())))
    }

    pub(crate) fn read_lists(&mut self, cx: &mut Context<Self>) {
        let lists = Paged::new(
            |reading, after| {
                let page = PageRequest::resume(after, LISTS_AT_ONCE);
                let lists = reading.host().query(ask::Lists { page });
                async move {
                    let lists = lists.await?;
                    let read = lists.items.iter().filter_map(|list| list.read());
                    Ok((read.collect(), lists.next))
                }
            },
            |view: &mut Calendar| view.lists.as_mut(),
            cx,
        );
        self.lists = Some(lists.on_moved(Self::lists_moved));
    }

    fn lists_moved(&mut self, cx: &mut Context<Self>) {
        let goes_on =
            |lists: &&mut Paged<List, Calendar>| lists.goes_on() & !lists.is_reading_more();
        if let Some(lists) = self.lists.as_mut().filter(goes_on) {
            lists.more(cx);
        }
        self.read_days(cx);
        self.asks_of_links(cx);
        cx.notify();
    }

    pub(crate) fn lists(&self) -> &[List] {
        self.lists.as_ref().map(Paged::rows).unwrap_or_default()
    }

    /// Asks for the days once it is known whose they are, by which clock and with which lists, so
    /// that nothing is asked twice; and again when one of these changes.
    pub(crate) fn read_days(&mut self, cx: &mut Context<Self>) {
        if !self.card.is_a_page() {
            return;
        }
        let knows_the_lists = self.lists.as_ref().is_some_and(|lists| !lists.is_loading());
        let is_known = knows_the_lists & self.everybody.is_known() & (self.now != 0);
        let (Some(zone), Some(kept), true) = (self.zone(), &self.kept, is_known) else {
            return;
        };
        let lists = self
            .lists()
            .iter()
            .filter(|list| kept.whom.is_list_on(list));
        let mut lists: Vec<String> = lists.map(|list| list.address.clone()).collect();
        lists.truncate(calendar_contract::AT_ONCE);
        let asked = Asked {
            zone: zone.to_owned(),
            of: kept.whom.asked(&self.only, &self.everybody, self.account),
            lists,
        };
        let span = self.span();
        let beside = |ahead| span.window(span.turned(self.day(), ahead, self.alone));
        let windows = match self.endless() {
            Some(rows) => rows.near(),
            // what a turn leads to is there as the days are turned
            None => vec![self.window(), beside(true), beside(false)],
        };
        let was = self.held.asked.replace(asked.clone());
        let mut others = match was.as_ref() == Some(&asked) {
            true => Vec::new(),
            false => std::mem::take(&mut self.held.stretches),
        };
        // by another clock the same things stand at other hours
        others.retain(|_| was.as_ref().is_some_and(|was| was.zone == asked.zone));
        self.held
            .stretches
            .retain(|one| windows.contains(&one.window));
        for window in windows {
            if self.held.stretch(window).is_none() {
                let stood = others.iter().position(|one| one.window == window);
                let stood = stood.map(|at| others.swap_remove(at).days);
                let days = Self::reads_a_stretch(asked.clone(), window, stood, cx);
                self.held.stretches.push(Stretch { window, days });
                cx.notify();
            }
        }
        self.held.stretches.sort_by_key(|one| one.window);
        self.held.settle();
    }

    /// Reads some days, in place of what stood on them for others or with other lists until it is here.
    fn reads_a_stretch(
        asked: Asked,
        window: (Day, Day),
        stood: Option<Paged<Item, Calendar>>,
        cx: &mut Context<Self>,
    ) -> Paged<Item, Calendar> {
        let days = Paged::new(
            move |reading, after| {
                let days = reading.host().query(ask::Days {
                    from: crate::days::written(window.0),
                    to: crate::days::written(window.1),
                    zone: asked.zone.clone(),
                    of: asked.of.clone(),
                    lists: asked.lists.clone(),
                    page: PageRequest::resume(after, ITEMS_AT_ONCE),
                });
                async move {
                    let days = days.await?;
                    let read = days.items.iter().filter_map(|item| item.read());
                    Ok((read.collect(), days.next))
                }
            },
            move |view: &mut Calendar| view.held.stretch(window),
            cx,
        );
        days.after(stood).on_moved(Self::days_moved)
    }

    pub(crate) fn read_days_again(&mut self, cx: &mut Context<Self>) {
        self.held.asked = None;
        self.held.stretches.clear();
        self.read_days(cx);
    }

    /// Asks everything the screen is drawn from anew, after some of it was refused.
    pub(crate) fn reads_all_again(&mut self, cx: &mut Context<Self>) {
        self.everybody = Everybody::default();
        self.private.opens_again();
        self.read_everybody(cx);
        self.read_days_again(cx);
        self.read_open(cx);
        cx.notify();
    }

    fn days_moved(&mut self, cx: &mut Context<Self>) {
        for Stretch { days, .. } in &mut self.held.stretches {
            if days.goes_on() & !days.is_reading_more() {
                days.more(cx);
            }
        }
        self.held.settle();
        self.drops_what_is_gone();
        self.only.sees(&self.held.items);
        self.opens_private(cx);
        self.asks_of_links(cx);
        cx.notify();
    }

    pub(crate) fn read_open(&mut self, cx: &mut Context<Self>) {
        let Route::Event(event, time) = self.route else {
            return;
        };
        let Some(zone) = self.zone() else {
            return;
        };
        cx.stand(
            self,
            |view| &mut view.open.whole,
            ask::Whole {
                event,
                time: time.map(|(rule, n)| Time { rule, n }),
                zone: Some(zone.to_owned()),
            },
            |whole| whole.and_then(|whole| whole.read()),
            Self::took_open,
        );
    }

    pub(crate) fn read_open_again(&mut self, cx: &mut Context<Self>) {
        self.open.whole = Reread::default();
        self.read_open(cx);
        cx.notify();
    }

    /// Brings the days to the event that was opened, once: the reader may turn them from there. A link
    /// to the event alone opens the time that is on or comes next, and it goes on being that one: what
    /// is called off then is brought back there, and not the time after it called off next.
    fn took_open(&mut self, cx: &mut Context<Self>) {
        let shown = self
            .open
            .whole()
            .map(|whole| (whole.shown.event, whole.shown.time));
        if let (Route::Event(_, None), Some((event, time))) = (&self.route, shown) {
            self.route = Route::at(event, time);
            self.stands_here(cx);
            self.read_open(cx);
        }
        let starts = self
            .open
            .whole()
            .and_then(|whole| At::read(&whole.shown.starts));
        if let Some(starts) = starts.filter(|_| !self.open.is_found) {
            self.open.is_found = true;
            let (first, last) = self.window();
            if !(first..=last).contains(&starts.day) {
                self.looks_at(starts.day, cx);
            }
            self.held.sight.bring(starts, self.open.of());
        }
        self.asks_who_takes_it(cx);
        self.opens_the_proposal(cx);
        self.opens_private(cx);
        self.asks_of_links(cx);
        cx.notify();
    }

    /// Asks what the things on the screen are called and how they are, each its own program.
    pub(crate) fn asks_of_links(&mut self, cx: &mut Context<Self>) {
        let Some(chain) = self.chain.clone() else {
            return;
        };
        let mut named: Vec<String> = Vec::new();
        let mut stands: Vec<String> = Vec::new();
        for list in self.lists() {
            named.extend(self.link_of(&list.address));
        }
        for item in self.held.items() {
            match item {
                Thing::Event(shown) => {
                    let due = shown.due.as_ref().and_then(|due| due.read());
                    stands.extend(due.and_then(|due| due.with));
                }
                // a public calendar among many lists is known by its own icon
                Thing::Listed(listed) => named.extend(self.link_of(&listed.list)),
            }
        }
        if let Some(whole) = self.open.whole() {
            let links = self.links_of(&whole.event);
            named.extend(links.iter().cloned());
            stands.extend(links);
        }
        if let Some(form) = &self.form {
            named.extend(form.about());
        }
        let takers = self.pasting.programs().into_iter();
        named.extend(takers.filter_map(|program| self.link_of(&format!("@{program}"))));
        for links in [&mut named, &mut stands] {
            links.sort_unstable();
            links.dedup();
        }
        self.labels
            .show(&chain, named, LINKS_AT_ONCE, cx, |view| &mut view.labels);
        self.glances
            .show(&chain, stands, LINKS_AT_ONCE, cx, |view| &mut view.glances);
    }
}

/// Those in one time of an event, as far as this reads them.
pub(crate) fn there(people: &[abi::open::Open<There>]) -> Vec<There> {
    people.iter().filter_map(|there| there.read()).collect()
}

pub(crate) fn came(there: &There) -> Option<Came> {
    there.came.as_ref()?.read()
}
