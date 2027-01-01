//! The form of an event: what it is called, when it takes place, who is in it and what an agent
//! does there, and what it is about. Of one that stands already it sends only what was changed.
use abi::AccountNumber;
use calendar_contract::{
    Address, Does, EventId, Moved, OUTSIDE, Op, PageRequest, Rewritten, Seat, Slot, Time, When,
    Whole, Words, ask, is_link,
};
use identity_role::{Known, Sort};
use view::prelude::*;

use crate::Calendar;
use crate::days::{At, Day, FULL, HOUR, Minute, QUARTER, typed_clock};
use crate::drawn::is_web;
use crate::held::Thing;
use crate::laid::span;
use crate::sends::{ActId, Then};
use crate::words::{self, Last, Repeats};

/// How many free times are looked through for one that is still ahead.
const SLOTS: u64 = 20;

/// Which choices are unfolded under their field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    Starts,
    LastDay,
    Repeats,
    Until,
}

/// What a form says once it is read, to be told from what stands.
#[derive(Clone, Debug, Default, PartialEq)]
struct Says {
    title: String,
    about: String,
    place: String,
    links: Vec<String>,
    when: When,
    is_due: bool,
    with: Option<String>,
    after: Vec<EventId>,
    people: Vec<AccountNumber>,
    work: Vec<Does>,
}

impl Says {
    /// What only the people of a private event read. A thing it is about is told of nowhere else.
    fn words(self) -> Words {
        Words {
            title: self.title,
            about: self.about,
            place: self.place,
            links: self.with.into_iter().chain(self.links).collect(),
        }
    }

    /// What is said of a private event in the open.
    fn unworded(self) -> Says {
        Says {
            title: String::new(),
            about: String::new(),
            place: String::new(),
            links: Vec::new(),
            with: None,
            ..self
        }
    }
}

/// The event a form changes, from which of its times on, and what it says now. None of that is here
/// before it is read.
struct Changes {
    event: EventId,
    time: Option<Time>,
    /// How often its words had been written.
    over: u32,
    was: Option<Says>,
}

pub(crate) struct Form {
    of: Option<Changes>,
    /// Who fills it in.
    me: Option<AccountNumber>,
    pub(crate) title: TextField,
    pub(crate) starts: At,
    /// Of whole days the last.
    pub(crate) ends: At,
    pub(crate) from: TextField,
    pub(crate) until: TextField,
    /// Whose clock that is.
    pub(crate) zone: String,
    pub(crate) repeats: Repeats,
    /// A rule that has none of the choices here stays as it is written until another is chosen.
    pub(crate) rule: Option<String>,
    pub(crate) last: Option<Last>,
    pub(crate) people: Vec<AccountNumber>,
    /// The agents in it, each with what it does.
    pub(crate) work: Vec<(AccountNumber, TextField)>,
    pub(crate) who: TextField,
    pub(crate) place: TextField,
    pub(crate) about: TextField,
    pub(crate) links: Vec<String>,
    /// The events it comes after, by what they are called.
    pub(crate) after: Vec<(EventId, String)>,
    pub(crate) adds: TextField,
    pub(crate) is_due: bool,
    /// Only its people read what it says.
    pub(crate) is_private: bool,
    /// The one of its links that has to be done, or that it is about.
    pub(crate) with: Option<String>,
    pub(crate) opens: Option<Part>,
    /// A day of the month that is shown to choose from.
    pub(crate) month: Day,
    /// The time on the days that was pressed to make it, which is in sight.
    pressed: Option<At>,
    /// It changes a time beside those of the event's rule, which moves alone.
    pub(crate) is_beside: bool,
    /// What was sent of it, and it waits for how that ends.
    pub(crate) out: Option<ActId>,
    pub(crate) refused: Option<String>,
}

/// A field that is still to be filled in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lacks {
    Title,
    /// What this agent is to do.
    Work(AccountNumber),
}

/// The field of what it is called.
pub(crate) const TITLE: &str = "calendar-form-title";

/// The field that says what an agent is to do.
pub(crate) fn work_field(agent: AccountNumber) -> SharedString {
    SharedString::from(format!("calendar-form-work-{agent}"))
}

/// Who has something else at the time the form says, and when all of them are free.
#[derive(Default)]
pub(crate) struct Busy {
    days: Reread<Vec<Thing>>,
    free: Reread<Vec<Slot>>,
}

/// Who has something else at the time the form says, and what, and when all of them are free next.
pub(crate) struct AtThatTime {
    pub(crate) busy: Vec<(AccountNumber, String)>,
    pub(crate) free: Option<At>,
    /// Whom its maker brings.
    pub(crate) others: Vec<AccountNumber>,
}

/// A minute of the moments that programs tell.
const MINUTE: u64 = 60_000;

/// When a meeting begins that lasts so long in one of these times, the first after the one that was
/// chosen, else the first from `now` on. It begins on a quarter of an hour. What of a time is over is
/// told by its moments: its clock is the meeting's, which may be another one than the reader's.
fn next_free(slots: &[Slot], (chosen, now): (At, u64), lasts: Minute) -> Option<At> {
    let quarter = |at: At| {
        let past = at.minute.unwrap_or_default() % QUARTER;
        at.later(0, (QUARTER - past) % QUARTER)
    };
    let left = |slot: &Slot| {
        let (opens, closes) = At::read(&slot.starts).zip(At::read(&slot.ends))?;
        let over = now.saturating_sub(slot.from).div_ceil(MINUTE);
        Some((opens.later(0, over.try_into().ok()?), closes))
    };
    let fits = |least: Option<At>| {
        slots.iter().filter_map(left).find_map(|(opens, closes)| {
            let from = quarter(least.map_or(opens, |least| opens.max(least)));
            let is_long_enough = from.count() + i64::from(lasts) <= closes.count();
            (is_long_enough & (from != chosen)).then_some(from)
        })
    };
    fits(Some(chosen)).or_else(|| fits(None))
}

/// An hour from the next full one, and tomorrow morning where the day is over.
fn next_hour(day: Day, today: Day, minute: Minute) -> At {
    match day == today {
        true => At::of(day, (minute / HOUR + 1) * HOUR),
        false => At::of(day, 10 * HOUR),
    }
}

impl Form {
    pub(crate) fn begins(starts: At, ends: At, zone: String, maker: Option<AccountNumber>) -> Form {
        let clock = |at: At| TextField::new(at.minute.map(words::clock).unwrap_or_default());
        Form {
            of: None,
            me: maker,
            title: TextField::default(),
            from: clock(starts),
            until: clock(ends),
            zone,
            repeats: Repeats::Never,
            rule: None,
            last: None,
            people: maker.into_iter().collect(),
            work: Vec::new(),
            who: TextField::default(),
            place: TextField::default(),
            about: TextField::default(),
            links: Vec::new(),
            after: Vec::new(),
            adds: TextField::default(),
            is_due: false,
            is_private: false,
            with: None,
            opens: None,
            month: starts.day,
            starts,
            ends,
            pressed: None,
            is_beside: false,
            out: None,
            refused: None,
        }
    }

    /// The day it stands on, where it begins at the time that was pressed to make it.
    pub(crate) fn stands_where_it_was_pressed(&self) -> Option<Day> {
        let pressed = self.pressed.filter(|at| *at == self.starts)?;
        Some(pressed.day)
    }

    pub(crate) fn is_new(&self) -> bool {
        self.of.is_none()
    }

    /// Whether the event it changes is still on its way.
    pub(crate) fn is_coming(&self) -> bool {
        self.of.as_ref().is_some_and(|of| of.was.is_none())
    }

    pub(crate) fn changes_a_series(&self) -> bool {
        let was = self.of.as_ref().and_then(|of| of.was.as_ref());
        self.is_beside || was.is_some_and(|was| was.when.repeats.is_some())
    }

    pub(crate) fn is_whole_days(&self) -> bool {
        self.starts.minute.is_none()
    }

    /// Nobody meets: only agents are in it, and what they do takes no time that anybody could name.
    pub(crate) fn is_work(&self) -> bool {
        self.people.is_empty() & !self.work.is_empty()
    }

    /// An agent has nothing to do by a day, and opens nothing encrypted.
    pub(crate) fn takes_agents(&self) -> bool {
        !(self.is_due | self.is_private)
    }

    /// Whether it has an end to say.
    pub(crate) fn has_an_end(&self) -> bool {
        !(self.is_due | self.is_work())
    }

    /// Whether a press on Save is heard: all of it is here and none of it is on its way.
    pub(crate) fn takes_a_save(&self) -> bool {
        !self.is_coming() & self.out.is_none()
    }

    /// What it can't be made without and doesn't say yet.
    fn lacks(&self) -> Option<Lacks> {
        let idle = |(agent, does): &(AccountNumber, TextField)| does.is_blank().then_some(*agent);
        match self.title.is_blank() {
            true => Some(Lacks::Title),
            false => self.work.iter().find_map(idle).map(Lacks::Work),
        }
    }

    fn is_said_again(&mut self) {
        let clock = |at: At| at.minute.map(words::clock).unwrap_or_default();
        self.from.reset(clock(self.starts));
        self.until.reset(clock(self.ends));
        self.refused = None;
    }

    pub(crate) fn takes_the_day(&mut self, day: Day) {
        let by = day - self.starts.day;
        self.starts.day = day;
        self.ends.day += by;
        self.refused = None;
    }

    pub(crate) fn takes_the_last_day(&mut self, day: Day) {
        self.ends.day = day.max(self.starts.day);
    }

    /// A slot that suits everyone: it lasts as long there.
    pub(crate) fn takes_the_time(&mut self, starts: At) {
        let lasts = self.lasts();
        self.starts = starts;
        self.ends = starts.later(0, lasts);
        self.month = starts.day;
        self.is_said_again();
    }

    fn lasts(&self) -> Minute {
        (self.ends.count() - self.starts.count()).max(0) as Minute
    }

    /// The start that was typed, where it reads as a clock; it goes on lasting as long.
    pub(crate) fn takes_the_start(&mut self) {
        let Some(minute) = typed_clock(&self.from.text()).filter(|_| !self.is_whole_days()) else {
            return;
        };
        let lasts = self.lasts();
        self.starts.minute = Some(minute);
        self.ends = self.starts.later(0, lasts);
        self.until
            .reset(self.ends.minute.map(words::clock).unwrap_or_default());
        self.refused = None;
    }

    /// An end before the start is one on the next day.
    pub(crate) fn takes_the_end(&mut self) {
        let Some(minute) = typed_clock(&self.until.text()).filter(|_| !self.is_whole_days()) else {
            return;
        };
        self.ends = At::of(self.starts.day, minute);
        if self.ends < self.starts {
            self.ends.day += 1;
        }
        self.refused = None;
    }

    pub(crate) fn takes_whole_days(&mut self, is_whole: bool) {
        match is_whole {
            true => {
                (self.starts, self.ends) = (At::whole(self.starts.day), At::whole(self.ends.day))
            }
            false => {
                let day = self.starts.day;
                self.starts = At::of(day, 10 * HOUR);
                self.ends = At::of(day, 11 * HOUR);
            }
        }
        self.is_said_again();
    }

    /// Something due has no end, and most often no clock.
    pub(crate) fn takes_due(&mut self, is_due: bool) {
        self.is_due = is_due;
        if is_due & self.is_new() {
            self.takes_whole_days(true);
        }
        if is_due && self.with.is_none() && !self.is_private {
            self.with = self.links.iter().find(|link| is_link(link)).cloned();
        }
        self.ends = if is_due { self.starts } else { self.ends };
        self.is_said_again();
    }

    /// Whoever writes a private event is in it, or their device couldn't write it.
    pub(crate) fn takes_private(&mut self, is_private: bool) {
        self.is_private = is_private;
        if is_private {
            let me = self.me.filter(|me| !self.people.contains(me));
            self.people.splice(0..0, me);
            self.links.splice(0..0, self.with.take());
        }
        self.refused = None;
    }

    /// Whether somebody can be taken out of it here.
    pub(crate) fn may_go(&self, account: AccountNumber) -> bool {
        !(self.is_private & self.is_new() & (Some(account) == self.me))
    }

    pub(crate) fn takes_the_rule(&mut self, repeats: Repeats) {
        self.repeats = repeats;
        self.rule = None;
        if repeats == Repeats::Never {
            self.last = None;
        }
        self.opens = None;
    }

    pub(crate) fn brings(&mut self, known: AccountNumber, is_agent: bool) {
        let is_there =
            self.people.contains(&known) | self.work.iter().any(|(one, _)| *one == known);
        if !is_there {
            match is_agent {
                true => self.work.push((known, TextField::default())),
                false => self.people.push(known),
            }
        }
        self.who = TextField::default();
        self.refused = None;
    }

    pub(crate) fn lets_go(&mut self, account: AccountNumber) {
        self.people.retain(|one| *one != account);
        self.work.retain(|(one, _)| *one != account);
        self.refused = None;
    }

    pub(crate) fn drops(&mut self, link: &str) {
        self.links.retain(|one| one != link);
        self.with.take_if(|with| with == link);
        self.refused = None;
    }

    /// Everything it is about, what has to be done first.
    pub(crate) fn about(&self) -> Vec<String> {
        calendar_contract::in_event(self.with.as_deref(), &self.links, self.place.text().trim())
            .into_iter()
            .map(str::to_owned)
            .collect()
    }

    fn when(&self) -> When {
        let repeats = match self.rule.clone() {
            Some(rule) => Some(rule),
            None => self.repeats.rule(self.starts.day, self.last),
        };
        let ends = self.has_an_end() && self.ends != self.starts;
        When {
            starts: self.starts.written(),
            ends: ends.then(|| self.ends.written()),
            zone: Some(self.zone.clone()),
            repeats,
        }
    }

    fn says(&self) -> Says {
        let with = self.with.clone();
        let links = self
            .links
            .iter()
            .filter(|link| Some(*link) != with.as_ref());
        let does = |(agent, does): &(AccountNumber, TextField)| Does {
            agent: *agent,
            work: does.text().trim().to_owned(),
        };
        Says {
            title: self.title.text().trim().to_owned(),
            about: self.about.text().trim().to_owned(),
            place: self.place.text().trim().to_owned(),
            links: links.cloned().collect(),
            when: self.when(),
            is_due: self.is_due,
            with,
            after: self.after.iter().map(|(event, _)| *event).collect(),
            people: self.people.clone(),
            work: self.work.iter().map(does).collect(),
        }
    }

    /// What it sends: the event it makes, or what was changed of the one that stands.
    fn ops(&self) -> Vec<Op> {
        let now = match self.is_private {
            true => self.says().unworded(),
            false => self.says(),
        };
        let Some(of) = &self.of else {
            let Says {
                title,
                about,
                place,
                links,
                when,
                is_due,
                with,
                after,
                people,
                work,
            } = now;
            return vec![Op::Create {
                title: Some(title).filter(|_| !self.is_private),
                about: Some(about).filter(|about| !about.is_empty()),
                when,
                people,
                work,
                place: Some(place).filter(|place| !place.is_empty()),
                links,
                due: is_due,
                with,
                after,
                private: self.is_private,
                from: None,
            }];
        };
        match &of.was {
            Some(was) => {
                let was = match self.is_private {
                    true => was.clone().unworded(),
                    false => was.clone(),
                };
                changed(of.event, of.time.unwrap_or_default(), &was, &now)
            }
            None => Vec::new(),
        }
    }

    /// What a private event says by now, where that is something else than before.
    fn rewrites(&self) -> Option<Words> {
        let was = self.of.as_ref().and_then(|of| of.was.clone());
        let now = self.says().words();
        let is_new = was.is_none_or(|was| was.words() != now);
        (self.is_private & is_new).then_some(now)
    }

    /// Fills itself with the event it changes, at the time it was opened from: of what repeats, where its
    /// rule has that time, since what it sends of when is for every time from there on.
    fn fills(&mut self, whole: &Whole, said: Words, names: Vec<(EventId, String)>) {
        let shown = &whole.shown;
        let when = whole.goes_on.clone().unwrap_or_default();
        let by_rule = At::read(&when.starts).filter(|_| when.repeats.is_some());
        let (starts, ends) = match by_rule {
            Some(starts) => (
                Some(starts),
                when.ends.as_deref().map_or(Some(starts), At::read),
            ),
            None => (At::read(&shown.starts), At::read(&shown.ends)),
        };
        let Some((starts, ends)) = starts.zip(ends) else {
            return;
        };
        let time = shown.time;
        let (repeats, last) =
            Repeats::read(when.repeats.as_deref(), starts.day).unwrap_or((Repeats::Never, None));
        let stretches = whole.event.stretches.iter().rev();
        let zone = when.zone.or_else(|| {
            let mut zones = stretches.filter_map(|stretch| stretch.read()?.when.zone);
            zones.next()
        });
        let seats: Vec<Seat> = whole
            .event
            .people
            .iter()
            .filter_map(|seat| seat.read())
            .collect();
        let of = self.of.take();
        *self = Form {
            me: self.me,
            title: TextField::new(said.title),
            repeats,
            rule: when.repeats.clone().filter(|_| repeats == Repeats::Never),
            last,
            place: TextField::new(said.place),
            about: TextField::new(said.about),
            links: said.links,
            after: names,
            is_due: whole.event.is_due,
            is_private: whole.shown.is_private,
            with: whole.event.with.clone(),
            is_beside: time.rule == OUTSIDE,
            ..Form::begins(starts, ends, zone.unwrap_or_default(), None)
        };
        for seat in seats {
            match seat.work.and_then(|work| work.read()) {
                Some(work) => self.work.push((seat.account, TextField::new(work.does))),
                None => self.people.push(seat.account),
            }
        }
        let was = self.says();
        self.of = of.map(|of| Changes {
            time: Some(time),
            over: whole.event.revision,
            was: Some(was),
            ..of
        });
    }
}

pub(crate) fn is_agent(known: &Known) -> bool {
    known.kind().as_ref().map(Sort::of) == Some(Sort::Agent)
}

/// Those of `these` that `others` lack.
fn without<T: PartialEq + Clone>(these: &[T], others: &[T]) -> Vec<T> {
    these
        .iter()
        .filter(|one| !others.contains(one))
        .cloned()
        .collect()
}

/// An edit that only puts links into an event, or other events before it.
fn holds_more(event: EventId, link: Vec<String>, after: Vec<EventId>) -> Op {
    Op::Edit {
        event,
        title: None,
        about: None,
        place: None,
        link,
        unlink: Vec::new(),
        due: None,
        with: None,
        after,
        not_after: Vec::new(),
    }
}

fn changed(event: EventId, from: Time, was: &Says, now: &Says) -> Vec<Op> {
    let new = |was: &String, now: &String| (was != now).then(|| now.clone());
    let edit = Op::Edit {
        event,
        title: new(&was.title, &now.title),
        about: (was.about != now.about).then(|| Rewritten {
            text: now.about.clone(),
            over: was.about.clone(),
        }),
        place: new(&was.place, &now.place),
        link: without(&now.links, &was.links),
        unlink: without(&was.links, &now.links),
        due: (was.is_due != now.is_due).then_some(now.is_due),
        with: (was.with != now.with).then(|| now.with.clone().unwrap_or_default()),
        after: without(&now.after, &was.after),
        not_after: without(&was.after, &now.after),
    };
    let nothing = holds_more(event, Vec::new(), Vec::new());
    let edit = (edit != nothing).then_some(edit);
    let when = (was.when != now.when).then(|| match from.rule {
        OUTSIDE => Op::Move {
            moves: vec![Moved {
                event,
                time: from,
                starts: now.when.starts.clone(),
                ends: now.when.ends.clone(),
                zone: now.when.zone.clone(),
            }],
        },
        _ => Op::SetWhen {
            event,
            from,
            when: now.when.clone(),
        },
    });
    let agents =
        |says: &Says| -> Vec<AccountNumber> { says.work.iter().map(|does| does.agent).collect() };
    let left = without(&was.people, &now.people);
    let left = left.into_iter().chain(without(&agents(was), &agents(now)));
    let takes_out = left.map(|account| Op::TakeOut { event, account });
    let come = without(&now.people, &was.people);
    let brings = (!come.is_empty()).then_some(Op::AddPeople {
        event,
        people: come,
    });
    let works = without(&now.work, &was.work);
    let works = works.into_iter().map(|does| Op::SetWork {
        event,
        agent: does.agent,
        work: does.work,
    });
    let mut ops: Vec<Op> = takes_out.collect();
    // what is due has no end and what comes after something doesn't repeat, so whichever of the two
    // lets go of that goes first
    let is_freed_by_when = now.is_due | (was.when.repeats.is_some() & now.when.repeats.is_none());
    match is_freed_by_when {
        true => ops.extend(when.into_iter().chain(edit)),
        false => ops.extend(edit.into_iter().chain(when)),
    }
    ops.extend(brings);
    ops.extend(works);
    ops
}

/// Those of the people in the form who have something else while it takes place.
fn busy_then(form: &Form, items: &[Thing]) -> Vec<(AccountNumber, String)> {
    let (from, to) = (form.starts.count(), form.ends.count());
    let mut busy: Vec<(AccountNumber, String)> = Vec::new();
    for item in items {
        let (Thing::Event(shown), Some((starts, ends))) = (item, span(item)) else {
            continue;
        };
        let is_this = form.of.as_ref().is_some_and(|of| of.event == shown.event);
        let is_then = (starts.count() < to) & (ends.count() > from) & starts.minute.is_some();
        let is_on = shown.stands == calendar_contract::Stands::On;
        if is_this | !is_then | !is_on {
            continue;
        }
        for there in shown.people.iter().filter_map(|there| there.read()) {
            let says_no = there.answer == Some(calendar_contract::Answer::No);
            let is_known = busy.iter().any(|(one, _)| *one == there.account);
            if form.people.contains(&there.account) & !says_no & !is_known {
                busy.push((there.account, shown.title.clone()));
            }
        }
    }
    busy
}

impl Calendar {
    /// Opens the form for a new event: at the time that was pressed, else at the next full hour.
    pub(crate) fn makes(&mut self, at: Option<At>, cx: &mut Context<Self>) {
        let starts = at.unwrap_or_else(|| self.next_hour());
        self.makes_from(starts, starts.later(0, HOUR), at, cx);
    }

    pub(crate) fn makes_from(
        &mut self,
        starts: At,
        ends: At,
        pressed: Option<At>,
        cx: &mut Context<Self>,
    ) {
        if !self.may_write() {
            return;
        }
        let Some(zone) = self.zone().map(str::to_owned) else {
            return;
        };
        self.over = None;
        self.drag = None;
        self.said = None;
        let mut form = Form::begins(starts, ends, zone, self.account);
        form.pressed = pressed;
        self.form = Some(form);
        self.the_form_moved(cx);
    }

    /// The hour an event begins at where nobody chose one.
    pub(crate) fn next_hour(&self) -> At {
        self.next_hour_on(self.day())
    }

    pub(crate) fn next_hour_on(&self, day: Day) -> At {
        next_hour(day, self.today, self.minute)
    }

    /// Opens the form a link asked for, about the thing the link holds. A link is heard before the
    /// reader's clock is read, so this is asked again once it is.
    pub(crate) fn begins_asked(&mut self, cx: &mut Context<Self>) {
        let Some(thing) = self.asked.clone() else {
            return;
        };
        self.makes(None, cx);
        let link = thing.and_then(|thing| self.link_of(&thing));
        if let Some(form) = &mut self.form {
            form.with = link;
            self.asked = None;
            self.asks_of_links(cx);
        }
    }

    /// Opens the form over an event that stands, from one of its times on.
    pub(crate) fn changes(&mut self, event: EventId, time: Option<Time>, cx: &mut Context<Self>) {
        self.over = None;
        self.held.comes_back(None);
        let now = At::of(self.today, self.minute);
        let mut form = Form::begins(now, now, String::new(), None);
        form.of = Some(Changes {
            event,
            time,
            over: 0,
            was: None,
        });
        form.me = self.account;
        self.form = Some(form);
        cx.stand(
            self,
            |view| &mut view.answers.whole,
            ask::Whole {
                event,
                time,
                zone: None,
            },
            |whole| whole.and_then(|whole| whole.read()),
            Self::fills_the_form,
        );
        self.fills_the_form(cx);
    }

    fn fills_the_form(&mut self, cx: &mut Context<Self>) {
        let whole = self.answers.whole.ready().and_then(Option::as_ref);
        let said = whole.and_then(|whole| self.words(&whole.event));
        let names = |step: calendar_contract::Step| {
            let name = self.name_of(step.event, &step.title);
            (step.event, name)
        };
        let names = whole.map(|whole| {
            let steps = whole.before.iter().filter_map(|step| step.read());
            let steps = steps.filter(|step| whole.event.after.contains(&step.event));
            steps.map(names).collect()
        });
        let form = self.form.as_mut().filter(|form| form.is_coming());
        if let (Some(whole), Some(form)) = (whole, form) {
            let is_it = form
                .of
                .as_ref()
                .is_some_and(|of| of.event == whole.shown.event);
            if is_it {
                form.fills(whole, said.unwrap_or_default(), names.unwrap_or_default());
            }
        }
        self.asks_of_links(cx);
        cx.notify();
    }

    /// Something in the form is another by now: who is free then is asked again, and what a link in
    /// it is called.
    pub(crate) fn the_form_moved(&mut self, cx: &mut Context<Self>) {
        self.asks_who_is_free(cx);
        self.asks_of_links(cx);
        cx.notify();
    }

    fn asks_who_is_free(&mut self, cx: &mut Context<Self>) {
        let Some(form) = self.form.as_ref().filter(|form| form.asks_who_is_free()) else {
            return;
        };
        let mut people = form.people.clone();
        people.sort_unstable();
        let (zone, starts, ends) = (form.zone.clone(), form.starts, form.ends);
        let minutes = form.lasts().max(15) as u32;
        let has_others = form.has_others();
        cx.stand(
            self,
            |view| &mut view.busy.days,
            ask::Days {
                from: crate::days::written(starts.day),
                to: crate::days::written(ends.day),
                zone: zone.clone(),
                of: people.clone(),
                lists: Vec::new(),
                page: PageRequest::first(200),
            },
            |days| {
                let items = days.items.iter();
                items.filter_map(|item| Thing::of(item.read()?)).collect()
            },
            |_, cx| cx.notify(),
        );
        if !has_others {
            return;
        }
        cx.stand(
            self,
            |view| &mut view.busy.free,
            ask::Free {
                people,
                minutes,
                from: crate::days::written(starts.day),
                to: crate::days::written(starts.day + 6),
                zone,
                open: crate::days::clock(9 * HOUR),
                close: crate::days::clock(18 * HOUR),
                weekends: false,
                page: PageRequest::first(SLOTS),
            },
            |free| free.items.iter().filter_map(|slot| slot.read()).collect(),
            |_, cx| cx.notify(),
        );
    }

    /// What the people in the form have at the time it says.
    pub(crate) fn who_is_busy(&self) -> Option<AtThatTime> {
        let form = self.form.as_ref().filter(|form| form.asks_who_is_free())?;
        let busy = busy_then(form, self.busy.days.ready()?);
        let free = self.busy.free.ready().filter(|_| form.has_others());
        let chosen = (form.starts, self.now);
        let free = free.and_then(|slots| next_free(slots, chosen, form.lasts()));
        let others = form.people.iter().copied();
        let others = others.filter(|one| Some(*one) != self.account).collect();
        Some(AtThatTime { busy, free, others })
    }

    /// Puts what was typed or pasted into the field in the form: an event of this calendar comes
    /// before it, and any other link is something it is about.
    pub(crate) fn adds_to_the_form(&mut self, cx: &mut Context<Self>) {
        let Some(text) = self
            .form
            .as_ref()
            .map(|form| form.adds.text().trim().to_owned())
        else {
            return;
        };
        if text.is_empty() {
            return;
        }
        let event = self.event_of(&text);
        let title = event.and_then(|event| self.title_of(event));
        let Some(form) = &mut self.form else {
            return;
        };
        match event {
            Some(event) => {
                let is_there = form.after.iter().any(|(one, _)| *one == event);
                if !is_there {
                    let title = title.unwrap_or_else(|| text.clone());
                    form.after.push((event, title));
                }
            }
            None if is_link(&text) | is_web(&text) => {
                if !form.about().contains(&text) {
                    form.links.push(text);
                }
            }
            None => {
                form.refused = Some(say!(paste_a_link).to_owned());
                return cx.notify();
            }
        }
        form.adds = TextField::default();
        form.refused = None;
        self.the_form_moved(cx);
    }

    /// Puts what was pasted under the event that is open into it at once.
    pub(crate) fn adds_to_the_open(&mut self, cx: &mut Context<Self>) {
        let text = self.open.adds.text().trim().to_owned();
        let Some(event) = self.open.whole().map(|whole| whole.shown.event) else {
            return;
        };
        if text.is_empty() {
            return;
        }
        let op = match self.event_of(&text) {
            Some(before) => holds_more(event, Vec::new(), vec![before]),
            None if is_link(&text) | is_web(&text) => holds_more(event, vec![text], Vec::new()),
            None => {
                self.refuses(say!(paste_a_link));
                return cx.notify();
            }
        };
        self.open.adds = TextField::default();
        self.act(&[op], Then::Nothing, cx);
    }

    /// The event a link of this calendar leads to.
    pub(crate) fn event_of(&self, link: &str) -> Option<EventId> {
        let link = ducklink::Link::parse(link).ok()?;
        let is_ours = link.program == self.runs_as;
        Address::read(&link.tail).filter(|_| is_ours)?.event()
    }

    pub(crate) fn title_of(&self, event: EventId) -> Option<String> {
        let open = self.open.whole().map(|whole| &whole.shown);
        let held = self.held.items().iter().filter_map(|item| match item {
            Thing::Event(shown) => Some(shown),
            Thing::Listed(_) => None,
        });
        let found = held.chain(open).find(|shown| shown.event == event);
        found.map(|shown| self.called(shown))
    }

    pub(crate) fn sends_the_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.form.as_ref().filter(|form| form.takes_a_save()) else {
            return;
        };
        let asks = form.lacks().map(|lacks| match lacks {
            Lacks::Title => (TITLE.into(), say!(give_it_a_name).to_owned()),
            Lacks::Work(agent) => (
                work_field(agent),
                say!(say_what_to_do, name = self.named(agent)),
            ),
        });
        let Some(form) = &mut self.form else {
            return;
        };
        if let Some((field, words)) = asks {
            form.refused = Some(words);
            window.focus(field);
            return cx.notify();
        }
        let (ops, words) = (form.ops(), form.rewrites());
        let of = form.of.as_ref().map(|of| (of.event, of.over));
        if ops.is_empty() {
            self.form = None;
            if let (Some((event, over)), Some(words)) = (of, words) {
                self.writes(event, over, words, cx);
            }
            return cx.notify();
        }
        form.refused = None;
        let then = match (of, words) {
            (None, words) => Then::Opens(words),
            (Some((event, over)), Some(words)) => Then::Writes { event, over, words },
            (Some(_), None) => Then::Nothing,
        };
        let act = self.act(&ops, then, cx);
        if let Some(form) = &mut self.form {
            form.out = Some(act);
        }
    }

    /// Whom the text that is being typed means, in the form or on the sheet of whose days these
    /// are.
    pub(crate) fn look_for_whom(&mut self, cx: &mut Context<Self>) {
        let typed = match (&self.over, &self.form) {
            (Some(crate::offers::Over::Whose(typed)), _) => typed.text(),
            (_, Some(form)) => form.who.text(),
            _ => return,
        };
        let typed = typed.trim();
        if !typed.is_empty() {
            view::accounts::Found::look(
                self,
                typed,
                cx,
                |view| &mut view.people,
                |view| &mut view.accounts,
            );
        }
    }

    pub(crate) fn finds<'a>(&'a self, typed: &TextField) -> Vec<&'a Known> {
        let typed = typed.text();
        match typed.trim() {
            "" => Vec::new(),
            typed => self
                .people
                .finds(typed, self.accounts.names())
                .into_iter()
                .filter(|known| known.is_somebody())
                .collect(),
        }
    }
}

impl Form {
    /// Nobody has to be free for whole days, or for what is due or an agent's.
    fn asks_who_is_free(&self) -> bool {
        self.has_an_end() & !self.is_whole_days() & !self.people.is_empty() & (self.lasts() < FULL)
    }

    /// Whoever makes something for themselves beside something else of theirs means it to be then, and
    /// is offered no other time.
    fn has_others(&self) -> bool {
        self.people.len() > 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINA: AccountNumber = 15;
    const JUN: AccountNumber = 18;
    const ADA: AccountNumber = 101;

    fn at(text: &str) -> At {
        At::read(text).unwrap()
    }

    fn moment(text: &str) -> u64 {
        at(text).count() as u64 * MINUTE
    }

    fn slot(starts: &str, ends: &str) -> Slot {
        Slot {
            starts: starts.into(),
            ends: ends.into(),
            from: moment(starts),
            to: moment(ends),
        }
    }

    fn form() -> Form {
        let zone = "Asia/Seoul".to_owned();
        let (starts, ends) = (at("2027-02-05 10:00"), at("2027-02-05 11:00"));
        let mut form = Form::begins(starts, ends, zone, Some(MINA));
        form.title.reset("Review call");
        form
    }

    fn standing(form: &mut Form) {
        form.of = Some(Changes {
            event: 7,
            time: Some(Time { rule: 1, n: 1 }),
            over: 3,
            was: Some(form.says()),
        });
    }

    #[test]
    fn a_typed_start_takes_the_end_along_and_an_early_end_is_the_next_day() {
        let mut form = form();
        form.from.reset("2 pm");
        form.takes_the_start();
        assert_eq!(form.ends.written(), "2027-02-05 15:00");
        assert_eq!(form.until.text(), "3 PM");
        form.until.reset("1:30 am");
        form.takes_the_end();
        assert_eq!(form.ends.written(), "2027-02-06 01:30");
        form.from.reset("soon");
        form.takes_the_start();
        assert_eq!(form.starts.written(), "2027-02-05 14:00");
    }

    #[test]
    fn the_next_time_that_suits_all_is_the_first_long_enough_after_the_one_chosen() {
        let slots = [
            slot("2027-02-05 09:00", "2027-02-05 10:00"),
            slot("2027-02-05 10:50", "2027-02-05 11:30"),
            slot("2027-02-05 14:05", "2027-02-05 18:00"),
        ];
        let now = moment("2027-02-05 08:40");
        let next = |chosen: &str| next_free(&slots, (at(chosen), now), HOUR);
        let then = |text: &str| Some(at(text));
        assert_eq!(next("2027-02-05 10:00"), then("2027-02-05 14:15"));
        assert_eq!(next("2027-02-05 15:20"), then("2027-02-05 15:30"));
        assert_eq!(next("2027-02-05 17:30"), then("2027-02-05 09:00"));
        let nine = at("2027-02-05 09:00");
        assert_eq!(next_free(&slots[..2], (nine, now), HOUR), None);
        let now = moment("2027-02-05 09:05");
        let ten = at("2027-02-05 10:00");
        assert_eq!(next_free(&slots[..1], (ten, now), HOUR), None);
    }

    #[test]
    fn what_is_over_of_a_time_that_suits_all_is_told_by_its_moment_and_not_by_the_readers_clock() {
        let hours = |count: u64| count * 60 * MINUTE;
        // in Seoul the clock is nine hours ahead of the one that moments are counted on
        let mut seoul = slot("2027-02-05 09:00", "2027-02-05 18:00");
        (seoul.from, seoul.to) = (seoul.from - hours(9), seoul.to - hours(9));
        let (slots, chosen) = ([seoul], at("2027-02-05 17:30"));
        let next = |now: u64| next_free(&slots, (chosen, now), HOUR);
        let midnight = moment("2027-02-05 00:00");
        assert_eq!(next(midnight - hours(1)), Some(at("2027-02-05 09:00")));
        assert_eq!(next(midnight + hours(2)), Some(at("2027-02-05 11:00")));
        assert_eq!(next(midnight + hours(9)), None);
    }

    #[test]
    fn what_only_agents_are_in_has_no_end() {
        let mut form = form();
        form.brings(ADA, true);
        assert!(form.has_an_end());
        form.lets_go(MINA);
        assert_eq!(
            (form.is_work(), form.lacks()),
            (true, Some(Lacks::Work(ADA)))
        );
        form.work[0].1.reset("Say what is low");
        let [
            Op::Create {
                when, people, work, ..
            },
        ] = &form.ops()[..]
        else {
            panic!("a new event is made by one op");
        };
        assert_eq!((when.ends.clone(), people.len()), (None, 0));
        assert_eq!(work[0].work, "Say what is low");
    }

    #[test]
    fn something_due_is_a_day_with_the_thing_that_has_to_be_done() {
        let mut form = form();
        form.links
            .push("duck://pond-0a1b2c3d/@acme/board/12".to_owned());
        form.takes_due(true);
        let [
            Op::Create {
                when,
                due,
                with,
                links,
                ..
            },
        ] = &form.ops()[..]
        else {
            panic!("a new event is made by one op");
        };
        assert_eq!(
            (when.starts.as_str(), when.ends.clone()),
            ("2027-02-05", None)
        );
        assert!(*due && links.is_empty());
        assert_eq!(with.as_deref(), Some("duck://pond-0a1b2c3d/@acme/board/12"));
    }

    #[test]
    fn a_form_sends_only_what_was_changed_of_what_stands() {
        let mut form = form();
        form.brings(JUN, false);
        standing(&mut form);
        assert_eq!(form.ops(), []);
        form.title.reset("Review");
        form.lets_go(JUN);
        form.brings(ADA, true);
        form.work[0].1.reset("Take notes");
        let ops = form.ops();
        assert_eq!(ops.len(), 3, "{ops:?}");
        assert!(matches!(ops[0], Op::TakeOut { account: JUN, .. }));
        assert!(
            matches!(&ops[1], Op::Edit { title: Some(title), about: None, .. } if title == "Review")
        );
        assert!(matches!(ops[2], Op::SetWork { agent: ADA, .. }));
    }

    #[test]
    fn what_stands_in_the_way_of_a_change_goes_before_it() {
        let mut meeting = form();
        standing(&mut meeting);
        meeting.takes_due(true);
        let ops = meeting.ops();
        // something due has no end, so the end goes first
        assert!(matches!(ops[0], Op::SetWhen { .. }) && matches!(ops[1], Op::Edit { .. }));
        let mut due = form();
        due.takes_due(true);
        standing(&mut due);
        due.takes_due(false);
        due.takes_whole_days(false);
        let ops = due.ops();
        assert!(matches!(ops[0], Op::Edit { .. }) && matches!(ops[1], Op::SetWhen { .. }));
    }
}
