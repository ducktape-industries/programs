//! Moving something to another time: by hand over the days, or on the sheet that asks where to. The
//! sheet says what would come too early then, and of what repeats whether only this time is meant.
use abi::AccountNumber;
use calendar_contract::{EventId, Moved, OUTSIDE, Op, Shift, Shifted, Time, When, Whole, ask};
use view::host::{Error, Host};
use view::methods::BulkStep;
use view::prelude::*;
use view::{Div, Pixels, Size, Stateful};

use crate::Calendar;
use crate::days::{At, Day, FULL, HOUR, Minute, QUARTER, WEEK, typed_clock};
use crate::held::{Gone, Of, Span, Thing};
use crate::lifts::Finger;
use crate::offers::Over;
use crate::sends::{ActId, Then};
use crate::ui::week_h;
use crate::words::{self, Repeats};

/// Less than this is a press, and no drag.
pub(crate) const PRESS: f32 = 4.;

/// What is held by the hand, and how far it went.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Drag {
    pub(crate) of: Of,
    /// Only its end is held, so that it lasts longer or shorter.
    pub(crate) is_end: bool,
    pub(crate) went: Went,
}

/// How far what is held went.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Went {
    /// To the right and down under a hand, in pixels.
    Hand {
        right: f32,
        down: f32,
        /// The day held and the middle of the lane within it, for things in the hours.
        lane: Option<(Day, f32)>,
    },
    /// By the keys, in days and minutes.
    Keys(Day, Minute),
    /// To another day of a list.
    Finger(Finger),
}

impl Drag {
    pub(crate) fn is_press(&self) -> bool {
        match self.went {
            Went::Hand { right, down, .. } => (right.abs() < PRESS) & (down.abs() < PRESS),
            Went::Keys(days, minutes) => (days, minutes) == (0, 0),
            Went::Finger(finger) => finger.is_press(),
        }
    }

    /// Whether the keys took this along.
    pub(crate) fn is_by_keys(&self, of: &Of) -> bool {
        (self.of == *of) & matches!(self.went, Went::Keys(..))
    }
}

/// How the days are drawn, for a hand that moves over them: how wide each one is, and how high an
/// hour or a week.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Ground {
    /// The days beside each other, by their share of the whole width.
    pub(crate) shares: Vec<f32>,
    pub(crate) size: Size<Pixels>,
}

impl Ground {
    /// Which column something is over that began in one and went so far.
    fn column(&self, from: usize, within: f32, by: f32) -> usize {
        let all: f32 = self.shares.iter().sum();
        let width = f32::from(self.size.width);
        if self.shares.is_empty() | (all <= 0.) | (width <= 0.) {
            return from;
        }
        let before: f32 = self.shares[..from.min(self.shares.len())].iter().sum();
        let own = self.shares.get(from).copied().unwrap_or_default();
        let middle = (before + own * within) / all * width + by;
        let mut edge = 0.;
        for (at, share) in self.shares.iter().enumerate() {
            edge += share / all * width;
            if middle < edge {
                return at;
            }
        }
        self.shares.len() - 1
    }
}

/// How far a drag moves something: days, and minutes where it stands in the hours. `step` is how high
/// an hour is drawn, or a week of a month.
pub(crate) fn dragged(
    drag: &Drag,
    (starts, ends): (At, At),
    ground: &Ground,
    (span, first): (Span, Day),
    step: f32,
) -> (At, At) {
    let has_hours = stands_in_the_hours(span, (starts, ends));
    let (days, minutes) = match drag.went {
        Went::Keys(days, minutes) => (days, minutes),
        Went::Finger(finger) => (finger.days(), 0),
        Went::Hand { right, down, lane } => {
            let columns = ground.shares.len().max(1);
            let (day, within) = lane.unwrap_or((starts.day, 0.5));
            let column = match span {
                // its weeks stand under each other, before the first of them too
                Span::Month => (day - first).rem_euclid(WEEK),
                Span::Day | Span::Week | Span::Plan => (day - first).max(0),
            };
            let column = column as usize % columns;
            let days = ground.column(column, within, right) as Day - column as Day;
            let weeks = match span {
                Span::Month => (down / step).round() as Day,
                Span::Day | Span::Week | Span::Plan => 0,
            };
            let quarters = down / step * HOUR as f32 / QUARTER as f32;
            let minutes = match has_hours {
                true => quarters.round() as Minute * QUARTER,
                false => 0,
            };
            (days + weeks * WEEK, minutes)
        }
    };
    if drag.is_end {
        let ends = ends.later(0, minutes);
        let least = starts.later(0, QUARTER);
        return (starts, if ends < least { least } else { ends });
    }
    let Some(minute) = starts.minute.filter(|_| has_hours) else {
        return (starts.later(days, 0), ends.later(days, 0));
    };
    // the day it is over is the one it begins on, however far up or down it was taken
    let minute = (minute + minutes).clamp(0, minute.max(FULL - QUARTER));
    let begins = At::of(starts.day + days, minute);
    let lasts = ends.count() - starts.count();
    (begins, begins.later(0, lasts as Minute))
}

/// Whether something is drawn in the hours of a day: what lasts a day or longer lies over them, where
/// up and down is nowhere.
fn stands_in_the_hours(span: Span, (starts, ends): (At, At)) -> bool {
    let lasts = ends.count() - starts.count();
    matches!(span, Span::Day | Span::Week) & starts.minute.is_some() & (lasts < i64::from(FULL))
}

/// What a person on the keys is told while they take something along.
#[derive(Default)]
pub(crate) struct Along {
    told: design::Told,
    said: Option<design::Said>,
    times: u64,
}

impl Along {
    fn says(&mut self, words: String) {
        self.times += 1;
        self.said = Some(design::Said::polite(words).numbered(self.times));
    }

    pub(crate) fn drawn(&self, cx: &App) -> Stateful<Div> {
        self.told.tells("calendar-along", self.said.clone(), cx)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum What {
    Event {
        event: EventId,
        time: Time,
        repeats: bool,
    },
    /// Of another program, by its address.
    Listed(String),
}

/// A move that is being made.
pub(crate) struct Moving {
    pub(crate) what: What,
    pub(crate) of: Of,
    pub(crate) title: String,
    pub(crate) was: (At, At),
    pub(crate) to: (At, At),
    /// A day of the month that is shown to choose from.
    pub(crate) month: Day,
    pub(crate) clock: TextField,
    /// It isn't moved but proposed, to whoever asked the reader to come.
    pub(crate) proposed_to: Option<AccountNumber>,
    /// It was let go of by hand, and the sheet opens only where there is something to ask.
    pub(crate) is_dropped: bool,
    /// What was sent for it, and it waits for how that ends.
    pub(crate) out: Option<ActId>,
    pub(crate) refused: Option<String>,
}

/// What the program says of a move that is being made.
#[derive(Default)]
pub(crate) struct Answers {
    /// What comes too early, with the move it was asked for.
    shifts: Reread<(Moved, Shifted)>,
    /// The event as its own zone has it, for its rule and for what comes before it.
    pub(crate) whole: Reread<Option<Whole>>,
    /// The zone the reader told the others.
    pub(crate) told: Reread<Option<String>>,
    pub(crate) asks: Option<Task<()>>,
    /// What moves the event to where a link proposes, for whoever may take it.
    pub(crate) takes_it: Reread<Vec<BulkStep>>,
}

fn ends(starts: At, ends: At) -> Option<String> {
    (ends != starts).then(|| ends.written())
}

impl Moving {
    fn of(item: &Thing, title: String, (starts, last): (At, At)) -> Moving {
        let what = match item {
            Thing::Event(shown) => What::Event {
                event: shown.event,
                time: shown.time,
                // a time beside the others is no part of what repeats
                repeats: shown.repeats & (shown.time.rule != OUTSIDE),
            },
            Thing::Listed(listed) => What::Listed(listed.address.clone()),
        };
        Moving {
            what,
            of: Of::item(item),
            title,
            was: (starts, last),
            to: (starts, last),
            month: starts.day,
            clock: TextField::new(starts.minute.map(words::clock).unwrap_or_default()),
            proposed_to: None,
            is_dropped: false,
            out: None,
            refused: None,
        }
    }

    pub(crate) fn has_moved(&self) -> bool {
        self.was != self.to
    }

    pub(crate) fn repeats(&self) -> bool {
        matches!(self.what, What::Event { repeats: true, .. })
    }

    fn begins(&mut self, starts: At) {
        let lasts = self.was.1.count() - self.was.0.count();
        let last = match starts.minute {
            Some(minute) => At::of(starts.day, minute + lasts as Minute),
            None => At::whole(starts.day + (self.was.1.day - self.was.0.day)),
        };
        self.to = (starts, last);
        self.refused = None;
    }

    /// The clock that was typed, where it reads as one.
    pub(crate) fn takes_the_clock(&mut self) {
        if let Some(minute) = typed_clock(&self.clock.text()) {
            let day = self.to.0.day;
            self.begins(At::of(day, minute));
        }
    }

    /// Where a link has it go.
    pub(crate) fn goes_to(&mut self, starts: At) {
        self.month = starts.day;
        self.clock = TextField::new(starts.minute.map(words::clock).unwrap_or_default());
        self.begins(starts);
    }

    pub(crate) fn takes_the_day(&mut self, day: Day) {
        let starts = At { day, ..self.to.0 };
        self.begins(starts);
    }

    /// As the op takes it, on the clock the days are drawn by.
    fn moved(&self, zone: &str, (starts, last): (At, At)) -> Option<Moved> {
        let What::Event { event, time, .. } = self.what else {
            return None;
        };
        Some(Moved {
            event,
            time,
            starts: starts.written(),
            ends: ends(starts, last),
            zone: Some(zone.to_owned()),
        })
    }
}

/// The op of another program that moves a thing of its own, as one step, none where it takes no
/// move.
async fn listed_move(
    host: Host,
    address: String,
    (starts, last): (At, At),
    reader: u64,
) -> Result<Option<BulkStep>, Error> {
    let Some((program, path)) = ducklink::parts(&address) else {
        return Ok(None);
    };
    let asked = dated_trait::ask::Moves {
        path,
        starts: starts.written(),
        ends: ends(starts, last),
        reader,
    };
    let body = host.query_of(&program, asked).await?;
    Ok(body.map(|body| BulkStep {
        target: program,
        body,
        fills: Vec::new(),
    }))
}

impl Calendar {
    pub(crate) fn moving(&self) -> Option<&Moving> {
        match &self.over {
            Some(Over::Move(moving)) => Some(moving),
            _ => None,
        }
    }

    pub(crate) fn moving_mut(&mut self) -> Option<&mut Moving> {
        match &mut self.over {
            Some(Over::Move(moving)) => Some(moving),
            _ => None,
        }
    }

    /// Opens the sheet that asks where something goes.
    pub(crate) fn asks_where_to(&mut self, of: &Of, cx: &mut Context<Self>) {
        let Some(moving) = self.begins_to_move(of) else {
            return;
        };
        self.over = Some(Over::Move(Box::new(moving)));
        self.asks_of_the_move(cx);
        cx.notify();
    }

    /// The event that is open, as a thing of the days.
    pub(crate) fn the_open(&self) -> Option<Thing> {
        let whole = self.open.whole()?;
        Some(Thing::Event(whole.shown.clone()))
    }

    pub(crate) fn begins_to_move(&self, of: &Of) -> Option<Moving> {
        let item = self.held.find(of).cloned().or_else(|| self.the_open())?;
        let drawn = self.drawn(&item)?;
        Some(Moving::of(&item, drawn.title, (drawn.starts, drawn.ends)))
    }

    fn ground(&self) -> &Ground {
        match self.span() {
            Span::Day | Span::Week => &self.hour_grid,
            Span::Month => &self.month_grid,
            Span::Plan => &self.plan_grid,
        }
    }

    /// What was held by hand was let go of where it is now.
    pub(crate) fn rests(&mut self, drag: &Drag, cx: &mut Context<Self>) {
        let drawn = self.held.find(&drag.of).and_then(|item| self.drawn(item));
        let Some(drawn) = drawn else {
            return cx.notify();
        };
        let step = match self.span() {
            Span::Month => week_h(self, cx.rem_size()),
            Span::Day | Span::Week | Span::Plan => self.ground().size.height / 24.,
        };
        let first = self.window().0;
        let was = (drawn.starts, drawn.ends);
        let step = f32::from(step).max(1.);
        let to = dragged(drag, was, self.ground(), (self.span(), first), step);
        self.lets_go(to, &drag.of, cx);
    }

    /// A key pressed on something that may move. Alt with an arrow takes it along, with Shift its
    /// end alone; then the arrows go on, Enter lets it go where it is, which its press does, and any
    /// other key puts it back. Its lower edge is held by its end already.
    pub(crate) fn steps(
        &mut self,
        of: &Of,
        is_its_edge: bool,
        event: &KeyDownEvent,
        cx: &mut Context<Self>,
    ) {
        let modifiers = event.keystroke.modifiers;
        let others = modifiers.control | modifiers.platform | modifiers.function;
        let is_held = self.drag.as_ref().is_some_and(|drag| drag.is_by_keys(of));
        let way: Option<(Day, Minute)> = match event.keystroke.key.as_str() {
            "left" => Some((-1, 0)),
            "right" => Some((1, 0)),
            "up" => Some((0, -1)),
            "down" => Some((0, 1)),
            "enter" | "space" if !is_its_edge => return,
            "enter" | "space" => {
                if let Some(drag) = self.drag.take_if(|drag| drag.is_by_keys(of)) {
                    self.rests(&drag, cx);
                }
                return;
            }
            _ => None,
        };
        let drawn = self.held.find(of).and_then(|item| self.drawn(item));
        let Some(drawn) = drawn.filter(|drawn| drawn.moves) else {
            return;
        };
        let way = way.filter(|_| !others & (is_held | is_its_edge | modifiers.alt));
        let Some((across, down)) = way else {
            if is_held {
                self.drag = None;
                self.held.sight.bring(drawn.starts, Some(of.clone()));
                self.along.says(say!(stays_where_it_is, name = drawn.title));
                cx.notify();
            }
            return;
        };
        let was = (drawn.starts, drawn.ends);
        let (span, window) = (self.span(), self.window());
        let has_hours = stands_in_the_hours(span, was);
        let (days, minutes) = match span {
            Span::Month => (across + down * WEEK, 0),
            _ if has_hours => (across, down * QUARTER),
            _ => (across, 0),
        };
        let stands = self.drag.take_if(|_| is_held).unwrap_or(Drag {
            of: of.clone(),
            is_end: (is_its_edge | modifiers.shift) & has_hours,
            went: Went::Keys(0, 0),
        });
        let Went::Keys(before, past) = stands.went else {
            return;
        };
        let next = Drag {
            went: Went::Keys(before + days, past + minutes),
            ..stands.clone()
        };
        let goes = |drag: &Drag| dragged(drag, was, self.ground(), (span, window.0), 1.);
        let to = goes(&next);
        // it goes over no edge of its day, and to no day that isn't drawn, where those have an end
        let is_drawn = (window.0..=window.1).contains(&to.0.day) | (span == Span::Month);
        let is_there = is_drawn & (to != goes(&stands));
        if is_there {
            let when = words::when(to.0, to.1, self.today);
            self.along.says(match is_held {
                true => when,
                false => say!(taken_along, name = drawn.title, when),
            });
            let ends_there = next.is_end & (to.1.day == to.0.day);
            let mut held = if ends_there { to.1 } else { to.0 };
            held.minute = held.minute.filter(|_| has_hours);
            self.held.sight.bring(held, None);
            if let Some(rows) = self.endless() {
                rows.brings(held.day);
            }
        }
        self.drag = match is_there {
            true => Some(next),
            false => Some(stands).filter(|_| is_held),
        };
        cx.notify();
    }

    /// Something was let go of over the days: it stands there, and moves at once unless there is
    /// something to ask first.
    fn lets_go(&mut self, to: (At, At), of: &Of, cx: &mut Context<Self>) {
        let Some(mut moving) = self.begins_to_move(of).filter(|moving| moving.was != to) else {
            return cx.notify();
        };
        moving.to = to;
        moving.is_dropped = !moving.repeats();
        let gone = Gone {
            of: moving.of.clone(),
            starts: to.0,
            ends: to.1,
        };
        self.held.goes(gone);
        self.over = Some(Over::Move(Box::new(moving)));
        self.asks_of_the_move(cx);
        cx.notify();
    }

    /// The move that is being made was left without being made.
    pub(crate) fn leaves_the_move(&mut self, cx: &mut Context<Self>) {
        self.over = None;
        self.held.comes_back(None);
        cx.notify();
    }

    /// Asks what the move brings with it, whenever it goes somewhere else.
    pub(crate) fn asks_of_the_move(&mut self, cx: &mut Context<Self>) {
        let Some(zone) = self.zone() else {
            return;
        };
        let moving = self.moving();
        let Some(moving) = moving.filter(|moving| moving.proposed_to.is_none()) else {
            return;
        };
        let What::Event {
            event,
            time,
            repeats,
        } = moving.what
        else {
            if moving.is_dropped {
                self.moves(false, cx);
            }
            return;
        };
        let moved = moving.moved(zone, moving.to);
        cx.stand(
            self,
            |view| &mut view.answers.whole,
            ask::Whole {
                event,
                time: Some(time),
                zone: None,
            },
            |whole| whole.and_then(|whole| whole.read()),
            |_, cx| cx.notify(),
        );
        let Some(moved) = moved.filter(|_| !repeats) else {
            return;
        };
        cx.stand(
            self,
            |view| &mut view.answers.shifts,
            ask::Shifts { to: moved.clone() },
            move |shifted| (moved.clone(), shifted),
            Self::knows_what_shifts,
        );
        // a move asked about before is answered already
        self.knows_what_shifts(cx);
    }

    /// What was let go of by hand goes at once where nothing comes too early for it.
    fn knows_what_shifts(&mut self, cx: &mut Context<Self>) {
        let shifts = self.shifts().map(|shifts| shifts.is_empty());
        let is_refused = self.answers.shifts.failed().is_some();
        let waits = |moving: &&mut Moving| moving.is_dropped & moving.out.is_none();
        let Some(moving) = self.moving_mut().filter(waits) else {
            return cx.notify();
        };
        match (shifts, is_refused) {
            (Some(true), _) | (None, true) => self.moves(false, cx),
            (Some(false), _) => moving.is_dropped = false,
            (None, false) => {}
        }
        cx.notify();
    }

    /// What would come too early after this very move; none while that is being asked.
    pub(crate) fn shifts(&self) -> Option<Vec<Shift>> {
        let zone = self.zone()?;
        let moving = self.moving()?;
        let Some(moved) = moving.moved(zone, moving.to) else {
            return Some(Vec::new());
        };
        let is_proposed = moving.proposed_to.is_some();
        if is_proposed | moving.repeats() | !moving.has_moved() {
            return Some(Vec::new());
        }
        let (of, shifted) = self.answers.shifts.ready()?;
        let shifts = shifted.shifts.iter().filter_map(|shift| shift.read());
        (*of == moved).then(|| shifts.collect())
    }

    pub(crate) fn why_no_shifts(&self) -> Option<&Error> {
        self.answers.shifts.failed()
    }

    /// Moves it, and with it what comes after it where that is wanted.
    pub(crate) fn moves(&mut self, with_the_others: bool, cx: &mut Context<Self>) {
        let mut shifts = match with_the_others {
            true => self.shifts().unwrap_or_default(),
            false => Vec::new(),
        };
        shifts.retain(|shift| shift.kept_by.is_none());
        let Some(zone) = self.zone() else {
            return;
        };
        let today = self.today;
        let Some(moving) = self.moving_mut() else {
            return;
        };
        moving.refused = None;
        let (to, was) = (moving.to, moving.was);
        let keeps_its_start = to.0 == was.0;
        let when = match keeps_its_start {
            true => words::when(to.0, to.1, today),
            false => words::at(to.0, today),
        };
        let words = match shifts.is_empty() {
            true => say!(moved_to, name = moving.title.clone(), when),
            false => say!(
                moved_with_others,
                name = moving.title.clone(),
                when,
                others = shifts.len() as u64
            ),
        };
        if let What::Listed(address) = moving.what.clone() {
            return self.moves_listed(address, (to, was), words, cx);
        }
        let mut moves: Vec<Moved> = moving.moved(zone, to).into_iter().collect();
        let mut back: Vec<Moved> = moving.moved(zone, was).into_iter().collect();
        for shift in shifts {
            back.extend(back_again(&shift));
            moves.push(shift.to);
        }
        let back = vec![self.step(&Op::Move { moves: back })];
        let act = self.act(&[Op::Move { moves }], Then::Says { words, back }, cx);
        self.waits_for_the_move(act);
    }

    /// The sheet, and what stands where it was let go of, go by how this act ends.
    pub(crate) fn waits_for_the_move(&mut self, act: ActId) {
        let Some(moving) = self.moving_mut() else {
            return;
        };
        moving.out = Some(act);
        let of = moving.of.clone();
        self.held.is_sent(&of, act);
    }

    /// The program that keeps it says by which op it is moved, there and back.
    fn moves_listed(
        &mut self,
        address: String,
        (to, was): ((At, At), (At, At)),
        words: String,
        cx: &mut Context<Self>,
    ) {
        let Some(reader) = self.account else {
            return;
        };
        let act = self.sends.begins();
        self.waits_for_the_move(act);
        let there = listed_move(cx.host(), address.clone(), to, reader);
        let back = listed_move(cx.host(), address, was, reader);
        let asked = async move { Ok((there.await?, back.await?)) };
        self.answers.asks = Some(cx.land(asked, move |view, steps, cx| match steps {
            Ok((Some(there), back)) => {
                let back = back.into_iter().collect();
                view.sends_as(act, vec![there], Then::Says { words, back }, cx);
            }
            Ok((None, _)) => view.does_not_move(act, say!(it_takes_no_move).to_owned(), cx),
            Err(refused) => view.does_not_move(act, design::sentence(&refused), cx),
        }));
        cx.notify();
    }

    pub(crate) fn does_not_move(&mut self, act: ActId, why: String, cx: &mut Context<Self>) {
        self.over.take_if(|over| over.waits_for(act));
        self.held.comes_back(Some(act));
        self.refuses(why);
        cx.notify();
    }

    /// Moves every time from this one on: the event's own rule, made again for the day it goes to.
    /// Where it is kept in another zone, or by a rule that has no choice here, the form has to say
    /// it.
    pub(crate) fn moves_every_time(&mut self, cx: &mut Context<Self>) {
        let rule = self.every_time();
        let whole = self.answers.whole.ready().and_then(Option::as_ref);
        let was = whole.and_then(|whole| whole.goes_on.clone());
        let today = self.today;
        let Some(moving) = self.moving_mut() else {
            return;
        };
        let What::Event { event, time, .. } = moving.what else {
            return;
        };
        let Some(when) = rule else {
            return self.changes(event, Some(time), cx);
        };
        let words = say!(
            moved_from_then_on,
            name = moving.title.clone(),
            when = words::at(moving.to.0, today)
        );
        let op = Op::SetWhen {
            event,
            from: time,
            when,
        };
        let then = match was {
            Some(was) => Then::SaysOfTheRule { words, event, was },
            None => Then::Says {
                words,
                back: Vec::new(),
            },
        };
        let act = self.act(&[op], then, cx);
        self.waits_for_the_move(act);
    }

    /// The rule by which it takes place once it was moved, where it can be said here.
    fn every_time(&self) -> Option<When> {
        let moving = self.moving()?;
        let whole = self.answers.whole.ready()?.as_ref()?;
        let when = whole.goes_on.clone()?;
        let is_here = when.zone.is_none() | (when.zone.as_deref() == self.zone());
        let began = At::read(&when.starts)?.day;
        let (starts, last) = moving.to;
        let repeats = match Repeats::read(when.repeats.as_deref(), began) {
            Some((repeats, until)) => repeats.rule(starts.day, until),
            None if starts.day == moving.was.0.day => when.repeats.clone(),
            None => return None,
        };
        is_here.then(|| When {
            starts: starts.written(),
            ends: ends(starts, last),
            zone: when.zone.clone(),
            repeats,
        })
    }
}

/// The move that takes a shifted event back to where it is now.
fn back_again(shift: &Shift) -> Option<Moved> {
    let (starts, to) = (At::read(&shift.starts)?, At::read(&shift.to.starts)?);
    let last = shift.to.ends.as_deref().and_then(At::read);
    let last = last.map(|last| {
        let lasts = last.count() - to.count();
        match starts.minute {
            Some(minute) => At::of(starts.day, minute + lasts as Minute),
            None => At::whole(starts.day + (last.day - to.day)),
        }
    });
    Some(Moved {
        starts: starts.written(),
        ends: last.map(At::written),
        ..shift.to.clone()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use view::px;
    use view::wire::gpui::size;

    fn at(text: &str) -> At {
        At::read(text).unwrap()
    }

    fn week() -> Ground {
        Ground {
            shares: vec![1., 1., 1., 1., 1., 0.5, 0.5],
            size: size(px(600.), px(1200.)),
        }
    }

    fn held((right, down): (f32, f32)) -> Drag {
        Drag {
            of: Of::Event(7, Time::default()),
            is_end: false,
            went: Went::Hand {
                right,
                down,
                lane: None,
            },
        }
    }

    fn told((starts, ends): (At, At)) -> (String, String) {
        (starts.written(), ends.written())
    }

    #[test]
    fn a_drag_goes_to_the_day_under_it_and_to_a_quarter_of_an_hour() {
        let first = at("2027-02-01").day;
        let was = (at("2027-02-04 10:00"), at("2027-02-04 11:30"));
        let to = dragged(&held((100., 53.)), was, &week(), (Span::Week, first), 50.);
        assert_eq!(
            told(to),
            ("2027-02-05 11:00".into(), "2027-02-05 12:30".into())
        );
        // past the last day it stays on it, and it goes over no edge of the day
        let to = dragged(&held((900., -900.)), was, &week(), (Span::Week, first), 50.);
        assert_eq!(
            told(to),
            ("2027-02-07 00:00".into(), "2027-02-07 01:30".into())
        );
    }

    #[test]
    fn whole_days_keep_how_many_they_are() {
        let first = at("2027-02-01").day;
        let was = (at("2027-02-01"), at("2027-02-03"));
        let to = dragged(&held((205., 80.)), was, &week(), (Span::Week, first), 50.);
        assert_eq!(told(to), ("2027-02-03".into(), "2027-02-05".into()));
    }

    #[test]
    fn what_lasts_longer_than_a_day_keeps_its_clock() {
        let first = at("2027-02-01").day;
        let was = (at("2027-02-01 09:00"), at("2027-02-03 18:00"));
        let to = dragged(&held((100., 20.)), was, &week(), (Span::Week, first), 50.);
        assert_eq!(
            told(to),
            ("2027-02-02 09:00".into(), "2027-02-04 18:00".into())
        );
    }

    #[test]
    fn its_end_alone_makes_it_last_and_never_less_than_a_quarter() {
        let first = at("2027-02-01").day;
        let was = (at("2027-02-04 10:00"), at("2027-02-04 11:00"));
        let mut held = held((40., 25.));
        held.is_end = true;
        let to = dragged(&held, was, &week(), (Span::Week, first), 50.);
        assert_eq!(
            told(to),
            ("2027-02-04 10:00".into(), "2027-02-04 11:30".into())
        );
        held.went = Went::Hand {
            right: 0.,
            down: -400.,
            lane: None,
        };
        let to = dragged(&held, was, &week(), (Span::Week, first), 50.);
        assert_eq!(
            told(to),
            ("2027-02-04 10:00".into(), "2027-02-04 10:15".into())
        );
    }

    #[test]
    fn a_month_moves_by_days_and_weeks_at_the_same_clock() {
        let first = at("2027-02-01").day;
        let ground = Ground {
            shares: vec![1.; 7],
            size: size(px(700.), px(600.)),
        };
        let was = (at("2027-02-04 10:00"), at("2027-02-04 11:00"));
        // the first week in sight may be one before it or one after it
        for first in [first, first + 3 * WEEK] {
            let held = held((-200., 110.));
            let to = dragged(&held, was, &ground, (Span::Month, first), 100.);
            assert_eq!(
                told(to),
                ("2027-02-09 10:00".into(), "2027-02-09 11:00".into())
            );
        }
    }
}
