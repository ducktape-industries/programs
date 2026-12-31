//! The zones by name, and which clock each keeps.
use jiff::Timestamp;
use jiff::civil::DateTime;
use jiff::tz::TimeZone;

use crate::Unread;

const TABLE: &str = include_str!("../tables/zones.txt");
/// What stands between the names of places and those that name none, such as `EST`.
const BAR: &str = "|";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Zone {
    name: &'static str,
    clock: TimeZone,
}

/// Each rule with its names.
fn rules() -> impl Iterator<Item = (&'static str, impl Iterator<Item = &'static str>)> {
    let lines = TABLE.lines().filter(|line| !line.starts_with('#'));
    lines.filter_map(|line| {
        let (rule, names) = line.split_once(' ')?;
        Some((rule, names.split(' ')))
    })
}

/// Which release of the world's zones the table was written from, such as `2026f`.
pub fn release() -> &'static str {
    let said = TABLE.split([' ', ':']);
    said.skip_while(|word| *word != "tzdata")
        .nth(1)
        .unwrap_or_default()
}

fn places(names: impl Iterator<Item = &'static str>) -> impl Iterator<Item = &'static str> {
    names.take_while(|name| *name != BAR)
}

/// The moment (Unix ms) as jiff has it, held to the years a calendar can write.
fn moment(at: i64) -> Timestamp {
    let furthest = match at < 0 {
        true => Timestamp::MIN,
        false => Timestamp::MAX,
    };
    Timestamp::from_millisecond(at).unwrap_or(furthest)
}

impl Zone {
    pub fn named(name: &str) -> Result<Zone, Unread> {
        let wanted = |said: &&'static str| *said == name && name != BAR;
        let found = rules().find_map(|(rule, mut names)| Some((rule, names.find(wanted)?)));
        let read = found.and_then(|(rule, name)| {
            let clock = TimeZone::posix(rule).ok()?;
            Some(Zone { name, clock })
        });
        read.ok_or_else(|| Unread::Zone(name.to_owned()))
    }

    pub fn utc() -> Zone {
        Zone {
            name: "UTC",
            clock: TimeZone::UTC,
        }
    }

    pub fn name(&self) -> &'static str {
        self.name
    }

    /// The moment (Unix ms) this zone's clock shows `at`. Of a clock that is shown twice as summer time
    /// ends, the first; one that is skipped as it begins is as much later as the clock is put forward.
    pub fn moment(&self, at: DateTime) -> i64 {
        match self.clock.to_timestamp(at) {
            Ok(at) => at.as_millisecond(),
            Err(_) if at < DateTime::constant(1970, 1, 1, 0, 0, 0, 0) => i64::MIN,
            Err(_) => i64::MAX,
        }
    }

    /// What this zone's clock shows at a moment (Unix ms).
    pub fn clock(&self, at: i64) -> DateTime {
        self.clock.to_datetime(moment(at))
    }

    /// How far this zone's clock is ahead of UTC at a moment, in minutes.
    pub fn ahead(&self, at: i64) -> i32 {
        self.clock.to_offset(moment(at)).seconds() / 60
    }
}

/// The places whose clock is so many minutes ahead of UTC at a moment (Unix ms), the likeliest first.
pub fn alike(ahead: i32, at: i64) -> Vec<&'static str> {
    let at = moment(at);
    let shows_it = |clock: TimeZone| clock.to_offset(at).seconds() / 60 == ahead;
    let mut likeliest = Vec::new();
    let mut others = Vec::new();
    for (rule, names) in rules() {
        if !TimeZone::posix(rule).is_ok_and(shows_it) {
            continue;
        }
        let mut names = places(names);
        likeliest.extend(names.next());
        others.extend(names);
    }
    likeliest.extend(others);
    likeliest
}

/// The places among the zones, each named as people name it, for whoever looks for one: `Ho Chi Minh`
/// of `Asia/Ho_Chi_Minh`.
pub fn all() -> impl Iterator<Item = &'static str> {
    rules().flat_map(|(_, names)| places(names))
}

pub fn place(name: &str) -> String {
    let last = name.rsplit('/').next().unwrap_or(name);
    last.replace('_', " ")
}
