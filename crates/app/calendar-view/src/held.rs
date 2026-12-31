//! What the reader's device keeps of the calendar, the days that are shown with what stands on
//! them, and the event that is open.
use borsh::{BorshDeserialize, BorshSerialize};
use calendar_contract::{
    Came, EventId, Item, List, Listed, PageRequest, Shown, Silent, There, Time, Whole, ask,
};
use view::prelude::*;
use view::wire::gpui::point;
use view::{Paged, ScrollHandle, design};

use crate::days::{At, Day, HOUR, Minute, WEEK, date, monday, month_grid};
use crate::sends::ActId;
use crate::ui::HOUR_H;
use crate::whom::{Everybody, Whom};
use crate::{Calendar, Route, laid};

/// How much one answer brings, and how many links are asked about in one question.
const ITEMS_AT_ONCE: u64 = 200;
const LISTS_AT_ONCE: u64 = 100;
const LINKS_AT_ONCE: u64 = 200;

/// How many days a phone's list shows, and how many a plan does.
const LISTED_DAYS: Day = 14;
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
    /// The first and the last of the days that are shown. A list on a phone begins with the day
    /// itself.
    pub(crate) fn window(self, day: Day, is_listed: bool) -> (Day, Day) {
        match self {
            Span::Day | Span::Week if is_listed => (day, day + LISTED_DAYS - 1),
            Span::Day => (day, day),
            Span::Week => (monday(day), monday(day) + WEEK - 1),
            Span::Month => (month_grid(day), month_grid(day) + 6 * WEEK - 1),
            Span::Plan => (monday(day), monday(day) + PLANNED_DAYS - 1),
        }
    }

    /// The day looked at after a step back or ahead.
    pub(crate) fn turned(self, day: Day, ahead: bool, is_listed: bool) -> Day {
        let way = if ahead { 1 } else { -1 };
        match self {
            Span::Day | Span::Week if is_listed => day + way * LISTED_DAYS,
            Span::Day => day + way,
            Span::Week => day + way * WEEK,
            Span::Month => date(day).months_later(way).number(),
            Span::Plan => day + way * 4 * WEEK,
        }
    }
}

/// What a reader chose for themselves, which stays on their device.
#[derive(Clone, Debug, Default, PartialEq, BorshSerialize, BorshDeserialize)]
pub(crate) struct Kept {
    /// The place whose clock they go by.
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
#[derive(Clone, Debug, PartialEq, Eq)]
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

/// What the days on the screen are asked by.
#[derive(Clone, Debug, PartialEq)]
struct Asked {
    window: (Day, Day),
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

#[derive(Default)]
pub(crate) struct Held {
    asked: Option<Asked>,
    days: Option<Paged<Item, Calendar>>,
    /// The rows as they are drawn, with what is on its way at the place it goes to.
    items: Vec<Thing>,
    /// The lists that some of these days are missing of, each once.
    silent: Vec<Silent>,
    put: Vec<Put>,
    /// Where the hours are scrolled to, and whether they are yet to open at the first thing in
    /// them.
    pub(crate) hours: ScrollHandle,
    pub(crate) is_opened: bool,
    /// The empty hour a person on the keys walked to.
    pub(crate) hour: Option<At>,
}

#[derive(Default)]
pub(crate) struct Open {
    pub(crate) whole: Reread<Option<Whole>>,
    /// The field that adds a link or an event to it.
    pub(crate) adds: TextField,
    /// The days were brought to it once.
    is_found: bool,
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

    pub(crate) fn silent(&self) -> &[Silent] {
        &self.silent
    }

    pub(crate) fn find(&self, of: &Of) -> Option<&Thing> {
        self.items.iter().find(|item| Of::item(item) == *of)
    }

    pub(crate) fn failed(&self) -> Option<&view::host::Error> {
        self.days.as_ref()?.failed()
    }

    /// Nothing of these days is here yet.
    pub(crate) fn is_coming(&self) -> bool {
        self.days.as_ref().is_none_or(Paged::is_loading)
    }

    pub(crate) fn is_turned(&mut self) {
        self.is_opened = false;
    }

    fn rows(&self) -> &[Item] {
        self.days.as_ref().map(Paged::rows).unwrap_or_default()
    }

    fn things(&self) -> Vec<Thing> {
        self.rows().iter().cloned().filter_map(Thing::of).collect()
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
            view.read_days(cx);
            view.read_open(cx);
            view.begins_asked(cx);
            cx.notify();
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
        self.span().window(self.day(), self.alone)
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
        let (Some(zone), Some(kept), true) = (self.drawn_by(), &self.kept, is_known) else {
            return;
        };
        let lists = self
            .lists()
            .iter()
            .filter(|list| kept.whom.is_list_on(list));
        let mut lists: Vec<String> = lists.map(|list| list.address.clone()).collect();
        lists.truncate(calendar_contract::AT_ONCE);
        let asked = Asked {
            window: self.window(),
            zone,
            of: kept.whom.asked(&self.only, &self.everybody, self.account),
            lists,
        };
        if self.held.asked.as_ref() == Some(&asked) {
            return;
        }
        self.held.asked = Some(asked.clone());
        let last = self.held.days.take();
        let days = Paged::new(
            move |reading, after| {
                let days = reading.host().query(ask::Days {
                    from: crate::days::written(asked.window.0),
                    to: crate::days::written(asked.window.1),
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
            |view: &mut Calendar| view.held.days.as_mut(),
            cx,
        );
        self.held.days = Some(days.after(last).on_moved(Self::days_moved));
        cx.notify();
    }

    pub(crate) fn read_days_again(&mut self, cx: &mut Context<Self>) {
        self.held.asked = None;
        self.held.days = None;
        self.read_days(cx);
    }

    /// Asks everything the screen is drawn from anew, after some of it was refused.
    pub(crate) fn reads_all_again(&mut self, cx: &mut Context<Self>) {
        self.clocks.asks_again();
        self.everybody = Everybody::default();
        self.reads_alike(cx);
        self.private.opens_again();
        self.read_everybody(cx);
        self.read_days_again(cx);
        self.read_open(cx);
        cx.notify();
    }

    /// Brings the hours to where the first thing of these days begins, once for each days that are
    /// turned to: the reader scrolls them from there.
    fn opens_the_hours(&mut self, cx: &mut Context<Self>) {
        if self.held.is_opened | self.held.is_coming() {
            return;
        }
        self.held.is_opened = true;
        let (first, last) = self.window();
        let placed = laid::in_hours(&self.held.items, first, last);
        self.scrolls_to(laid::opens_at(&placed), cx);
    }

    /// Scrolls the hours to one that the keys went to, under some hours that come before it.
    pub(crate) fn brings_the_hour(&self, minute: Minute, cx: &Context<Self>) {
        self.scrolls_to((minute - 3 * HOUR).max(0), cx);
    }

    fn scrolls_to(&self, minute: Minute, cx: &Context<Self>) {
        let hours = minute as f32 / HOUR as f32;
        let down = design::rem(HOUR_H).to_pixels(cx.rem_size()) * hours;
        self.held.hours.set_offset(point(px(0.), -down));
    }

    fn days_moved(&mut self, cx: &mut Context<Self>) {
        let goes_on = |days: &&mut Paged<Item, Calendar>| days.goes_on() & !days.is_reading_more();
        if let Some(days) = self.held.days.as_mut().filter(goes_on) {
            days.more(cx);
        }
        self.held.settle();
        self.only.sees(&self.held.items);
        self.opens_the_hours(cx);
        self.opens_private(cx);
        self.asks_of_links(cx);
        cx.notify();
    }

    pub(crate) fn read_open(&mut self, cx: &mut Context<Self>) {
        let Route::Event(event, time) = self.route else {
            return;
        };
        let Some(zone) = self.drawn_by() else {
            return;
        };
        cx.stand(
            self,
            |view| &mut view.open.whole,
            ask::Whole {
                event,
                time: time.map(|(rule, n)| Time { rule, n }),
                zone: Some(zone),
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

    /// Brings the days to the event that was opened, once: the reader may turn them from there.
    fn took_open(&mut self, cx: &mut Context<Self>) {
        let starts = self
            .open
            .whole()
            .and_then(|whole| At::read(&whole.shown.starts));
        if let Some(starts) = starts.filter(|_| !self.open.is_found) {
            self.open.is_found = true;
            let (first, last) = self.window();
            if !(first..=last).contains(&starts.day) {
                self.held.is_turned();
                self.looks_at(starts.day, cx);
            }
        }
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
