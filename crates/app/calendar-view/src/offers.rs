//! What can be done with the event that is open, with whatever stands on the calendar where it stands
//! and with the days, each as a line of a menu, and what stands over the page.
use calendar_contract::{Answer, EventId, Listed, Op, Shown, Stands, Time, Whole, ask};
use view::design::MenuOrigin;
use view::methods::ClipboardWrite;
use view::prelude::*;
use view::{Bounds, Pixels};

use crate::days::{At, Day};
use crate::drawn::over;
use crate::finding::Finding;
use crate::held::{Of, Span, Thing, there};
use crate::moves::Moving;
use crate::sends::{ActId, Then};
use crate::{Calendar, Route, words};

/// The menu of what stands on the calendar, by which it is given the keys.
pub(crate) const HERE: &str = "calendar-here";

pub(crate) enum Over {
    Menu(Menu),
    Here(Here),
    Move(Box<Moving>),
    /// Which place's clock the reader goes by, with what they typed to find it.
    Clock(TextField),
    /// Whose days and which lists stand here, with whom they look for.
    Whose(TextField),
    Find(Box<Finding>),
    /// A calendar to add by its address (`Pasting`).
    Address,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Menu {
    /// The event that is open.
    Event,
    /// How the days are shown, where there is no room for all of it beside them.
    Days,
}

/// A place on the calendar that is acted on where it is.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum On {
    Day(Day),
    /// An empty hour.
    Hour(At),
    /// A thing, on one of the days it takes.
    Thing(Of, Day),
    /// The event that is open.
    Open,
}

/// The menu of such a place.
pub(crate) struct Here {
    pub(crate) on: On,
    pub(crate) at: MenuOrigin,
    pub(crate) active: usize,
    /// What it was asked for on, which it stands under where the keys asked.
    pub(crate) from: SharedString,
}

/// A line of a menu.
pub(crate) struct Offer {
    pub(crate) words: String,
    pub(crate) icon: &'static str,
    pub(crate) does: Does,
    pub(crate) is_danger: bool,
    pub(crate) is_picked: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Does {
    Makes(At),
    ShowsTheDay(Day),
    Opens(Of, Day),
    Changes(EventId, Option<Time>),
    AsksWhereTo(Of),
    /// Of the event that is open.
    WorksNow,
    CallsOff(EventId, Option<Time>),
    BringsBack(EventId, Option<Time>),
    Finishes(EventId, Time, bool),
    /// The link of something, to the clipboard.
    Copies(String),
    Shows(Span),
    Finds,
    AsksWhose,
    AsksWhichClock,
}

fn offer(words: impl Into<String>, icon: &'static str, does: Does) -> Offer {
    Offer {
        words: words.into(),
        icon,
        does,
        is_danger: false,
        is_picked: false,
    }
}

fn copies(link: String) -> Offer {
    offer(say!(copy_link), "link", Does::Copies(link))
}

impl Over {
    /// It waits for how this act ends.
    pub(crate) fn waits_for(&self, act: ActId) -> bool {
        matches!(self, Over::Move(moving) if moving.out == Some(act))
    }
}

/// Whether somebody marks it done by hand: what is due with a thing that takes place once is over
/// as soon as that thing is.
fn is_marked(shown: &Shown) -> Option<bool> {
    let due = shown.due.as_ref()?.read()?;
    let is_done = due
        .stands
        .read()
        .as_ref()
        .is_some_and(|stands| over(stands).is_some());
    (!due.by_the_thing).then_some(is_done)
}

fn danger(offer: Offer) -> Offer {
    Offer {
        is_danger: true,
        ..offer
    }
}

impl Calendar {
    pub(crate) fn offers(&self, menu: Menu) -> Vec<Offer> {
        match menu {
            Menu::Event => self
                .open
                .whole()
                .map(|whole| self.of_the_open(whole))
                .unwrap_or_default(),
            Menu::Days => {
                let spans = [
                    (Span::Week, say!(week), "calendar-days"),
                    (Span::Month, say!(month), "calendar"),
                    (Span::Plan, say!(plan), "chart-gantt"),
                ];
                let is_listed = self.alone & (self.span() == Span::Day);
                let shown = if is_listed { Span::Week } else { self.span() };
                let spans = spans.into_iter().map(|(span, words, icon)| Offer {
                    is_picked: span == shown,
                    ..offer(words, icon, Does::Shows(span))
                });
                let mut offers: Vec<Offer> = spans.collect();
                offers.push(offer(say!(look_for_an_event), "search", Does::Finds));
                offers.push(offer(say!(what_stands_here), "users", Does::AsksWhose));
                offers.push(offer(say!(your_clock), "clock", Does::AsksWhichClock));
                offers
            }
        }
    }

    /// What is offered where something stands on the calendar.
    pub(crate) fn offers_on(&self, on: &On) -> Vec<Offer> {
        let of_a_day = |day: Day, at: At| {
            let makes = offer(say!(new_event), "plus", Does::Makes(at));
            let opens = offer(say!(open_this_day), "calendar-days", Does::ShowsTheDay(day));
            let makes = self.may_write().then_some(makes);
            let opens = self.has_days_to_open().then_some(opens);
            makes.into_iter().chain(opens).collect()
        };
        match on {
            On::Day(day) => of_a_day(*day, self.next_hour_on(*day)),
            On::Hour(at) => of_a_day(at.day, *at),
            On::Thing(of, day) => match self.held.find(of) {
                Some(Thing::Event(shown)) => self.of_event(shown, self.may_rewrite(shown)),
                Some(Thing::Listed(listed)) => self.of_listed(listed, of, *day),
                None => Vec::new(),
            },
            On::Open => self.offers(Menu::Event),
        }
    }

    /// What another app keeps: what it is changed by stands there.
    fn of_listed(&self, listed: &Listed, of: &Of, day: Day) -> Vec<Offer> {
        let mut offers = vec![offer(
            say!(open),
            "arrow-up-right",
            Does::Opens(of.clone(), day),
        )];
        if listed.moves & self.may_write() {
            offers.push(offer(
                say!(move_it),
                "calendar-clock",
                Does::AsksWhereTo(of.clone()),
            ));
        }
        offers.extend(self.link_of(&listed.address).map(copies));
        offers
    }

    /// One time of an event: what people do most with it, and none of what is over all its times.
    fn of_event(&self, shown: &Shown, may_rewrite: bool) -> Vec<Offer> {
        let (event, time) = (shown.event, shown.time);
        let is_on = shown.stands == Stands::On;
        // nobody but its people reads what the link of a private one leads to
        let reads = !shown.is_private | self.is_in(shown);
        let is_theirs = self.may_write() & reads;
        let mut offers = Vec::new();
        if let Some(is_done) = is_marked(shown).filter(|_| is_on & is_theirs) {
            let words = if is_done {
                say!(it_isnt_done)
            } else {
                say!(mark_done)
            };
            offers.push(offer(words, "check", Does::Finishes(event, time, !is_done)));
        }
        if may_rewrite {
            // a time that takes place no more is changed by the one that comes next
            let time = Some(time).filter(|_| shown.stands != Stands::NoLonger);
            offers.push(offer(say!(change), "pencil", Does::Changes(event, time)));
        }
        if is_on & is_theirs {
            let moves = Does::AsksWhereTo(Of::Event(event, time));
            offers.push(offer(say!(move_it), "calendar-clock", moves));
        }
        if reads {
            offers.extend(self.link_to(shown).map(copies));
        }
        let time = Some(time);
        match (shown.stands, shown.repeats) {
            _ if !is_theirs => {}
            (Stands::On, true) => {
                let once = Does::CallsOff(event, time);
                offers.push(danger(offer(say!(call_off_this_time), "x", once)));
            }
            (Stands::On, false) => {
                let all = Does::CallsOff(event, None);
                offers.push(danger(offer(say!(call_off), "calendar-x", all)));
            }
            (Stands::CalledOff, _) => {
                let back = Does::BringsBack(event, time);
                offers.push(offer(say!(bring_it_back), "undo-2", back));
            }
            _ => {}
        }
        offers
    }

    /// The event that is open, with what is done to all of its times.
    fn of_the_open(&self, whole: &Whole) -> Vec<Offer> {
        let shown = &whole.shown;
        let is_theirs = self.may_write() & (!shown.is_private | self.is_in(shown));
        if whole.event.off.is_some() & is_theirs {
            // all of it was called off, whichever of its times is looked at
            let back = offer(
                say!(bring_all_back),
                "undo-2",
                Does::BringsBack(shown.event, None),
            );
            let copies = self.link_to(shown).map(copies);
            return std::iter::once(back).chain(copies).collect();
        }
        let may_rewrite = self.may_rewrite(shown) & self.words(&whole.event).is_some();
        let mut offers = self.of_event(shown, may_rewrite);
        let is_on = is_theirs & (shown.stands == Stands::On);
        let people = there(&shown.people);
        if is_on & people.iter().any(|there| there.does.is_some()) {
            let now = offer(say!(do_it_now), "play", Does::WorksNow);
            let after = |offer: &Offer| matches!(offer.does, Does::Copies(_));
            let place = offers.iter().position(after).unwrap_or(offers.len());
            offers.insert(place, now);
        }
        if is_on & shown.repeats {
            let all = Does::CallsOff(shown.event, None);
            offers.push(danger(offer(say!(call_off_all), "calendar-x", all)));
        }
        offers
    }

    /// The link of an event, or of one of its times where it has several.
    fn link_to(&self, shown: &Shown) -> Option<String> {
        let route = match shown.repeats {
            true => Route::at(shown.event, shown.time),
            false => Route::Event(shown.event, None),
        };
        self.link_of(&format!("@{}/{}", self.runs_as, route.tail().join("/")))
    }

    /// Opens the menu of what stands somewhere, `from` being what it was asked for on.
    pub(crate) fn opens_here(
        &mut self,
        (on, from): (On, SharedString),
        at: MenuOrigin,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.offers_on(&on).is_empty() {
            return;
        }
        if matches!(at, MenuOrigin::Placed(_)) {
            window.focus(HERE);
        }
        self.drag = None;
        self.over = Some(Over::Here(Here {
            on,
            at,
            active: 0,
            from,
        }));
        cx.notify();
    }

    /// The menu waited to be told where the button or the row lies that it was asked for on.
    pub(crate) fn places_here(
        &mut self,
        under: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(Over::Here(here)) = &mut self.over
            && here.at.place(under)
        {
            window.focus(HERE);
            cx.notify();
        }
    }

    pub(crate) fn walks_here(&mut self, to: usize, cx: &mut Context<Self>) {
        if let Some(Over::Here(here)) = &mut self.over {
            here.active = to;
            cx.notify();
        }
    }

    pub(crate) fn opens_menu(&mut self, menu: Menu, cx: &mut Context<Self>) {
        self.over = Some(Over::Menu(menu));
        cx.notify();
    }

    pub(crate) fn has_open(&self, menu: Menu) -> bool {
        matches!(&self.over, Some(Over::Menu(open)) if *open == menu)
    }

    pub(crate) fn closes_over(&mut self, cx: &mut Context<Self>) {
        match self.over {
            Some(Over::Move(_)) => self.leaves_the_move(cx),
            Some(Over::Address) => self.leaves_the_address(cx),
            _ => self.over = None,
        }
        self.people.close();
        cx.notify();
    }

    pub(crate) fn does(&mut self, does: Does, window: &mut Window, cx: &mut Context<Self>) {
        self.over = None;
        match does {
            Does::Makes(at) => self.makes(Some(at), cx),
            Does::ShowsTheDay(day) => self.shows_day(day, cx),
            Does::Opens(of, day) => self.opens(&of, day, cx),
            Does::Changes(event, time) => self.changes(event, time, cx),
            Does::AsksWhereTo(of) => self.asks_where_to(&of, cx),
            Does::WorksNow => self.works_now(cx),
            Does::CallsOff(event, time) => {
                let back = vec![self.step(&Op::BringBack { event, time })];
                let words = self.says_it_is_off(event, time);
                let then = Then::Says { words, back };
                self.act(&[Op::CallOff { event, time }], then, cx);
            }
            Does::BringsBack(event, time) => {
                self.act(&[Op::BringBack { event, time }], Then::Nothing, cx);
            }
            Does::Finishes(event, time, done) => self.finishes(event, time, done, cx),
            Does::Copies(link) => self.copies(link, cx),
            Does::Shows(span) => self.shows_span(span, cx),
            Does::Finds => self.begins_to_find(window, cx),
            Does::AsksWhose => self.over = Some(Over::Whose(TextField::default())),
            Does::AsksWhichClock => self.asks_the_clock(cx),
        }
        cx.notify();
    }

    /// Of what goes on at its other times it is said which one is off.
    fn says_it_is_off(&self, event: EventId, time: Option<Time>) -> String {
        let name = self.title_of(event).unwrap_or_default();
        let shown = time.and_then(|time| match self.held.find(&Of::Event(event, time)) {
            Some(Thing::Event(shown)) => Some(shown),
            _ => self.shown_open().filter(|shown| shown.time == time),
        });
        match shown.and_then(|shown| At::read(&shown.starts)) {
            Some(at) => say!(
                one_time_is_called_off,
                name,
                when = words::at(at, self.today)
            ),
            None => say!(it_is_called_off, name),
        }
    }

    fn copies(&mut self, link: String, cx: &mut Context<Self>) {
        let copied = cx.host().ask::<ClipboardWrite>(link);
        cx.land(copied, |view, copied, cx| {
            match copied {
                Ok(()) => view.says(say!(link_copied), Vec::new()),
                Err(refused) => view.refuses(design::sentence(&refused)),
            }
            cx.notify();
        })
        .detach();
    }

    /// The reader's own answer, for the time that is open or for every time they said nothing else
    /// for.
    pub(crate) fn answers_whether(
        &mut self,
        answer: Answer,
        this_time: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(shown) = self.open.whole().map(|whole| &whole.shown) else {
            return;
        };
        let op = Op::Answer {
            event: shown.event,
            time: Some(shown.time).filter(|_| this_time),
            answer,
        };
        self.act(&[op], Then::Nothing, cx);
    }

    /// Comes to an event whose people nobody counted the reader among.
    pub(crate) fn joins(&mut self, cx: &mut Context<Self>) {
        let event = self.open.whole().map(|whole| whole.shown.event);
        let Some((event, me)) = event.zip(self.account) else {
            return;
        };
        let comes = Op::AddPeople {
            event,
            people: vec![me],
        };
        let answers = Op::Answer {
            event,
            time: None,
            answer: Answer::Yes,
        };
        self.act(&[comes, answers], Then::Nothing, cx);
    }

    /// Puts a list of another app on everybody's calendar, or takes it off.
    pub(crate) fn shows_a_list(&mut self, list: String, is_shown: bool, cx: &mut Context<Self>) {
        let op = match is_shown {
            true => {
                self.keeps(|kept| kept.whom.turns_list_on(&list), cx);
                Op::Show { list }
            }
            false => Op::Hide { list },
        };
        self.act(&[op], Then::Nothing, cx);
    }

    pub(crate) fn tells_the_clock(&mut self, tells: bool, cx: &mut Context<Self>) {
        let zone = self.zone().map(str::to_owned).filter(|_| tells);
        self.act(&[Op::SetZone { zone }], Then::Nothing, cx);
    }

    /// The zone the reader told the others, where they did.
    pub(crate) fn told_zone(&self) -> Option<&str> {
        self.answers.told.ready()?.as_deref()
    }

    pub(crate) fn asks_the_clock(&mut self, cx: &mut Context<Self>) {
        self.over = Some(Over::Clock(TextField::default()));
        if let Some(account) = self.account {
            cx.stand(
                self,
                |view| &mut view.answers.told,
                ask::ClockOf { account },
                |told| told,
                |_, cx| cx.notify(),
            );
        }
        cx.notify();
    }

    pub(crate) fn finishes(
        &mut self,
        event: EventId,
        time: Time,
        done: bool,
        cx: &mut Context<Self>,
    ) {
        let op = Op::Finish {
            event,
            time: Some(time),
            done,
        };
        self.act(&[op], Then::Nothing, cx);
    }

    /// Has its agents begin: again at a time that nothing came of, else at a time of its own.
    fn works_now(&mut self, cx: &mut Context<Self>) {
        let Some(whole) = self.open.whole() else {
            return;
        };
        let shown = &whole.shown;
        let is_asked_again = (shown.from <= self.now) & !shown.is_over;
        let op = Op::DoNow {
            event: shown.event,
            time: Some(shown.time).filter(|_| is_asked_again),
        };
        let words = say!(it_is_begun, name = self.open_title());
        let back = Vec::new();
        self.act(&[op], Then::Says { words, back }, cx);
    }

    /// What is known of the event that is open: what was read of it, else what stands of it on the
    /// days while it is read.
    pub(crate) fn shown_open(&self) -> Option<&Shown> {
        let Route::Event(event, Some((rule, n))) = self.route else {
            return Some(&self.open.whole()?.shown);
        };
        let of = Of::Event(event, Time { rule, n });
        let on_the_days = || match self.held.find(&of)? {
            Thing::Event(shown) => Some(shown),
            Thing::Listed(_) => None,
        };
        match self.open.whole.ready() {
            Some(whole) => whole.as_ref().map(|whole| &whole.shown),
            None => on_the_days(),
        }
    }

    pub(crate) fn open_title(&self) -> String {
        match (self.shown_open(), self.open.whole.ready()) {
            (Some(shown), _) => self.called(shown),
            (None, Some(_)) => say!(no_such_event).to_owned(),
            (None, None) => say!(reading_it).to_owned(),
        }
    }
}
