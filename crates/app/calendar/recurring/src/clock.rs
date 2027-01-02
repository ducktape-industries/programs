//! A clock as it is written: `2027-02-04 15:00`, or `2027-02-04` for the whole day.
use std::fmt::{self, Display, Formatter};

use jiff::civil::{Date, DateTime};

use crate::Unread;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clock {
    Day(Date),
    At(DateTime),
}

impl Clock {
    /// Takes the short way calendars write too, `20270204T150000`. Refuses a clock that names a zone or how
    /// far it is from UTC, which would say something else than the zone beside it.
    pub fn read(said: &str) -> Result<Clock, Unread> {
        let said = said.trim();
        let has_a_time = said.contains([':', 'T', 't']);
        let read = match has_a_time {
            true => said.parse().ok().map(Clock::At),
            false => said.parse().ok().map(Clock::Day),
        };
        read.ok_or_else(|| Unread::Clock(said.to_owned()))
    }

    pub fn day(self) -> Date {
        match self {
            Clock::Day(day) => day,
            Clock::At(at) => at.date(),
        }
    }

    /// The day's first moment, where no time is said.
    pub fn from(self) -> DateTime {
        match self {
            Clock::Day(day) => day.at(0, 0, 0, 0),
            Clock::At(at) => at,
        }
    }
}

impl Display for Clock {
    fn fmt(&self, out: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Clock::Day(day) => write!(out, "{day}"),
            Clock::At(at) => write!(out, "{}", at.strftime("%Y-%m-%d %H:%M")),
        }
    }
}
