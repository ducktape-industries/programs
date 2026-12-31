//! Calendar's words for whoever reads them outside its own screen: what an event is called, and when one
//! time of it is.
use recurring::{Clock, Date, DateTime, Zone};

use crate::times::{Occasion, Timed};

const PRIVATE: &str = "A private event";

pub(crate) fn title(event: &Timed) -> String {
    match event.row.is_private() {
        true => PRIVATE.to_owned(),
        false => event.row.title(),
    }
}

fn date(day: Date) -> String {
    day.strftime("%a %-d %b").to_string()
}

fn clock(at: DateTime) -> String {
    at.strftime("%H:%M").to_string()
}

fn day_of(one: &Occasion) -> String {
    date(one.span.starts.day())
}

/// What an event is called, with the day of one time of it where it has others.
pub(crate) fn called(event: &Timed, one: Option<&Occasion>) -> String {
    let title = title(event);
    let one = one.filter(|_| !event.is_single());
    match one {
        Some(one) => format!("{title} · {}", day_of(one)),
        None => title,
    }
}

/// What a proposal to move one time is called: by the day it would go to, and by the hour too while that would
/// move it within its day. How long it takes there is for whoever knows the reader's clock.
pub(crate) fn proposed(event: &Timed, one: &Occasion, goes: &Occasion) -> String {
    let leaves = Some(one).filter(|one| one.span.from != goes.span.from);
    let zone = goes.zone.as_deref().filter(|_| leaves.is_some());
    let zone = zone.map(Zone::named);
    let to = match (goes.span.starts, zone) {
        (Clock::At(at), Some(Ok(zone))) if zone.clock(one.span.from).date() == at.date() => {
            format!("{}, {} ({})", date(at.date()), clock(at), zone.name())
        }
        _ => day_of(goes),
    };
    format!("{} → {to}", called(event, leaves))
}

fn between(starts: Clock, ends: Clock) -> String {
    match (starts, ends) {
        (Clock::At(starts), Clock::At(ends)) if starts == ends => {
            format!("{}, {}", date(starts.date()), clock(starts))
        }
        (Clock::At(starts), Clock::At(ends)) if starts.date() == ends.date() => {
            format!("{}, {}–{}", date(starts.date()), clock(starts), clock(ends))
        }
        (Clock::At(starts), Clock::At(ends)) => format!(
            "{}, {} – {}, {}",
            date(starts.date()),
            clock(starts),
            date(ends.date()),
            clock(ends)
        ),
        (starts, ends) if starts.day() == ends.day() => date(starts.day()),
        (starts, ends) => format!("{} – {}", date(starts.day()), date(ends.day())),
    }
}

/// When it is, on its own clock, whose zone is said since no reader's is known.
pub(crate) fn when(one: &Occasion) -> String {
    let when = between(one.span.starts, one.span.ends);
    match one.zone.as_deref().filter(|_| !one.is_whole_days()) {
        Some(zone) => format!("{when} ({zone})"),
        None => when,
    }
}

/// When it is on the clock of a zone somebody goes by, else on its own.
pub(crate) fn when_for(one: &Occasion, zone: Option<&Zone>) -> String {
    let Some(zone) = zone.filter(|_| !one.is_whole_days()) else {
        return when(one);
    };
    let at = |moment: i64| Clock::At(zone.clock(moment));
    between(at(one.span.from), at(one.span.to))
}
