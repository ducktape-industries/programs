//! How much of each limit of an account or a plan is used, in the words and the meters that every view which
//! shows them shares, so one limit reads the same wherever it stands. The view reads the limits, says what
//! each is called and when it was read. Whose they are, this crate does not know.

#[macro_use(say)]
extern crate view as _;

#[cfg(test)]
mod tests;

use view::Div;
use view::design::{Ladder, space, width};
use view::prelude::*;

/// All of a limit, in the millionths its use is counted in.
pub const FULL: u64 = 1_000_000;

const HOUR: u64 = 60;
const DAY: u64 = 24 * HOUR;

/// Beyond it a day and its month alone could be another year's, in ms.
const NAMES_ITS_DAY_ALONE: u64 = 300 * DAY * 60_000;

/// One limit as its view read it.
#[derive(Clone, Debug, PartialEq)]
pub struct Limit {
    /// Its own among those it stands with.
    pub id: String,
    pub called: String,
    /// In millionths, and more than all of it where whoever keeps the limit says so.
    pub used: u64,
    /// When it is full again, in ms. None: nobody said.
    pub resets: Option<u64>,
}

impl Limit {
    /// It is full again since it was read, so what it says is used is used no more.
    fn is_past(&self, now: u64) -> bool {
        self.resets.is_some_and(|at| at <= now)
    }
}

/// What happened to the limits after they were read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Since {
    Nothing,
    Used,
    PerhapsUsed,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bar {
    pub id: String,
    pub label: String,
    pub reading: String,
    pub share: f32,
    pub note: Option<String>,
}

/// The limits of one account or plan as the reader is told them at one time.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Said {
    pub bars: Vec<Bar>,
    /// Each limit that is full again since it was read, a line of its own: what is used of it by now
    /// nobody knows.
    pub past: Vec<String>,
    pub read_at: Option<String>,
}

impl Said {
    /// `read` is when the limits were read, in ms, and what happened to them since.
    pub fn of(limits: &[Limit], read: Option<(u64, Since)>, now: u64) -> Said {
        let (past, stand): (Vec<&Limit>, Vec<&Limit>) =
            limits.iter().partition(|limit| limit.is_past(now));
        Said {
            bars: stand.into_iter().map(|limit| bar(limit, now)).collect(),
            past: past.into_iter().map(|limit| was(limit, now)).collect(),
            read_at: read.map(|(at, since)| read_at(at, since, now)),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.bars.is_empty() && self.past.is_empty()
    }
}

fn bar(limit: &Limit, now: u64) -> Bar {
    let note = match limit.resets {
        Some(at) => Some(say!(resets_at, at = moment(at, now))),
        None => (limit.used > 0).then(|| say!(reset_time_not_told).to_owned()),
    };
    Bar {
        id: limit.id.clone(),
        label: limit.called.clone(),
        reading: percent(limit.used),
        share: limit.used.min(FULL) as f32 / FULL as f32,
        note,
    }
}

fn was(limit: &Limit, now: u64) -> String {
    say!(
        limit_was_used_and_reset,
        limit = limit.called,
        used = percent(limit.used),
        at = moment(limit.resets.unwrap_or_default(), now)
    )
}

fn read_at(at: u64, since: Since, now: u64) -> String {
    let at = moment(at, now);
    match since {
        Since::Nothing => say!(as_of, at),
        Since::Used => say!(as_of_used_since, at),
        Since::PerhapsUsed => say!(as_of_perhaps_used_since, at),
    }
}

fn percent(used: u64) -> String {
    say!(percent_used, percent = used / (FULL / 100))
}

/// `at` as the reader's day and clock time, its year only where the day alone could be another's.
pub fn moment(at: u64, now: u64) -> String {
    let is_today = design::day(at) == design::day(now);
    match is_today || at.abs_diff(now) > NAMES_ITS_DAY_ALONE {
        true => design::moment(at, now),
        false => format!("{} {}", design::day_and_month(at), design::clock(at)),
    }
}

/// How long a limit runs that is full again after so many minutes.
pub fn lasting(minutes: u64) -> String {
    match minutes {
        minutes if minutes.is_multiple_of(DAY) => say!(days, days = minutes / DAY),
        minutes if minutes.is_multiple_of(HOUR) => say!(hours, hours = minutes / HOUR),
        minutes => say!(minutes, minutes),
    }
}

pub fn lasting_months(months: u32) -> String {
    say!(months, months)
}

/// A limit that holds for one part of the account or plan alone.
pub fn of_a_part(limit: String, part: String) -> String {
    say!(limit_of_part, limit, part)
}

/// How the meters stand where they are drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Drawn {
    /// Nothing is taken of the limits now, so their meters step back.
    pub rests: bool,
    /// What the limits are called takes a whole line under a finger, where two short ones would share it.
    pub a_line_each: bool,
}

/// A meter for each limit, one under the other, then what is said in words alone. `under` begins the id of
/// each meter.
pub fn meters(said: &Said, under: &str, drawn: Drawn, ladder: &Ladder, theme: &Theme) -> Div {
    let shares_a_line = ladder.touch && !drawn.a_line_each;
    let last = said.bars.len().checked_sub(1);
    let says_when = last.filter(|last| !shares_a_line | (*last == 0));
    let bars = said.bars.iter().enumerate().map(|(at, bar)| {
        let id = SharedString::from(format!("{under}-{}", bar.id));
        let (label, reading) = (bar.label.clone(), bar.reading.clone());
        let meter = design::meter(id, label, reading, bar.share, ladder, theme).rests(drawn.rests);
        let meter = match &bar.note {
            Some(note) => meter.note(note.clone()),
            None => meter,
        };
        let meter = match said.read_at.clone().filter(|_| says_when == Some(at)) {
            Some(read_at) => meter.beside_the_note(read_at),
            None => meter,
        };
        match (ladder.touch, shares_a_line) {
            (true, true) => div()
                .flex_1()
                .flex_basis(design::rem(width::LABEL))
                .min_w_0()
                .child(meter)
                .into_any_element(),
            (true, false) => meter.into_any_element(),
            (false, _) => meter.in_a_line().into_any_element(),
        }
    });
    let bars = match (ladder.touch, shares_a_line) {
        (true, true) => div().flex().flex_wrap().gap(space::LG).children(bars),
        (true, false) => div().flex().flex_col().gap(space::MD).children(bars),
        (false, _) => div().flex().flex_col().gap(space::XXS).children(bars),
    };
    let read_at = said.read_at.iter().filter(|_| says_when.is_none());
    let lines = said.past.iter().chain(read_at);
    div()
        .flex()
        .flex_col()
        .gap(space::XS)
        .min_w_0()
        .children((!said.bars.is_empty()).then_some(bars))
        .children(lines.map(|line| {
            div()
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(line.clone())
        }))
}

view::sentences!();
