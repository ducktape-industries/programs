//! A moment as services write it: with dashes (RFC 3339), as mail does (RFC 2822), run together as
//! calendars do, or as a count of seconds or milliseconds since 1970.
use feeds::when::{MONTHS, UTC};
use feeds::{Clock, When};

/// What a text says of when, or the text itself where it reads as no moment.
pub(crate) fn read(said: &str) -> When {
    let text = said.trim();
    let read = by_dashes(text)
        .or_else(|| run_together(text))
        .or_else(|| as_in_mail(text))
        .or_else(|| counted(text));
    read.unwrap_or_else(|| When {
        written: text.to_owned(),
        ..When::default()
    })
}

/// A clock in a zone called `zone`, which is `offset` minutes ahead of UTC where that is known.
pub(crate) fn of(clock: Clock, zone: String, offset: Option<i64>) -> Option<When> {
    let instant = |offset: i64| u64::try_from(clock.as_utc() - offset * 60_000).ok();
    clock.is_real().then(|| When {
        clock: Some(clock),
        zone,
        ms: offset.and_then(instant),
        ..When::default()
    })
}

type Zone = (String, Option<i64>);

const NO_ZONE: Zone = (String::new(), None);

fn number(text: &str, digits: usize) -> Option<(u16, &str)> {
    let (number, rest) = text.split_at_checked(digits)?;
    let is_a_number = number.bytes().all(|digit| digit.is_ascii_digit());
    let number = number.parse().ok().filter(|_| is_a_number)?;
    Some((number, rest))
}

fn small(text: &str) -> Option<(u8, &str)> {
    let (number, rest) = number(text, 2)?;
    Some((u8::try_from(number).ok()?, rest))
}

/// Past the seconds a clock says and any part of one.
fn past_the_seconds(text: &str) -> &str {
    let after = text.strip_prefix(':').unwrap_or(text);
    let Some((_, rest)) = small(after) else {
        return text;
    };
    match rest.strip_prefix(['.', ',']) {
        Some(part) => part.trim_start_matches(|digit: char| digit.is_ascii_digit()),
        None => rest,
    }
}

fn zone(text: &str) -> Option<Zone> {
    let text = text.trim();
    let named = |hours: i64| (offset_said(hours * 60), Some(hours * 60));
    match text.to_ascii_uppercase().as_str() {
        "" => return Some(NO_ZONE),
        "Z" | "UT" | "UTC" | "GMT" => return Some(named(0)),
        "EDT" => return Some(named(-4)),
        "EST" | "CDT" => return Some(named(-5)),
        "CST" | "MDT" => return Some(named(-6)),
        "MST" | "PDT" => return Some(named(-7)),
        "PST" => return Some(named(-8)),
        _ => {}
    }
    let minutes = offset(text)?;
    Some((offset_said(minutes), Some(minutes)))
}

/// The minutes ahead of UTC that `+1300`, `+13:00` or `+13` says.
pub(crate) fn offset(text: &str) -> Option<i64> {
    let (ahead, rest) = match text.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, text.strip_prefix('+')?),
    };
    let (hours, rest) = small(rest)?;
    let rest = rest.strip_prefix(':').unwrap_or(rest);
    let minutes = match rest {
        "" => 0,
        rest => small(rest)?.0,
    };
    Some(ahead * (i64::from(hours) * 60 + i64::from(minutes)))
}

fn offset_said(minutes: i64) -> String {
    if minutes == 0 {
        return UTC.to_owned();
    }
    let sign = match minutes < 0 {
        true => '-',
        false => '+',
    };
    let minutes = minutes.abs();
    format!("{sign}{:02}:{:02}", minutes / 60, minutes % 60)
}

/// `2027-01-07`, `2027-01-07T18:00:00+13:00` or `2027-01-07 18:00`.
fn by_dashes(text: &str) -> Option<When> {
    let (year, rest) = number(text, 4)?;
    let (month, rest) = small(rest.strip_prefix('-')?)?;
    let (day, rest) = small(rest.strip_prefix('-')?)?;
    let clock = |time| Clock {
        year,
        month,
        day,
        time,
    };
    if rest.is_empty() {
        return of(clock(None), String::new(), None);
    }
    let (hour, rest) = small(rest.strip_prefix(['T', 't', ' '])?)?;
    let (minute, rest) = small(rest.strip_prefix(':')?)?;
    let (zone, offset) = zone(past_the_seconds(rest))?;
    of(clock(Some((hour, minute))), zone, offset)
}

/// The clock a calendar writes run together, `20270107` or `20270107T180000`, and what is after it.
pub(crate) fn clock_run_together(text: &str) -> Option<(Clock, &str)> {
    let (year, rest) = number(text, 4)?;
    let (month, rest) = small(rest)?;
    let (day, rest) = small(rest)?;
    let clock = |time| Clock {
        year,
        month,
        day,
        time,
    };
    let Some(time) = rest.strip_prefix('T') else {
        return Some((clock(None), rest));
    };
    let (hour, rest) = small(time)?;
    let (minute, rest) = small(rest)?;
    Some((clock(Some((hour, minute))), past_the_seconds(rest)))
}

fn run_together(text: &str) -> Option<When> {
    let (clock, rest) = clock_run_together(text)?;
    let (zone, offset) = zone(rest)?;
    of(clock, zone, offset)
}

fn month(name: &str) -> Option<u8> {
    let three = name.get(..3)?;
    let mut months = MONTHS.iter();
    let place = months.position(|month| month.eq_ignore_ascii_case(three))?;
    u8::try_from(place + 1).ok()
}

/// `Thu, 07 Jan 2027 18:00:00 +1300`, its weekday, time and zone left out or not.
fn as_in_mail(text: &str) -> Option<When> {
    let after_the_weekday = text.split_once(',').map_or(text, |(_, rest)| rest);
    let mut words = after_the_weekday.split_whitespace();
    let day = words.next()?.parse().ok()?;
    let month = month(words.next()?)?;
    let year = match words.next()?.parse().ok()? {
        short @ 0..50 => 2000 + short,
        short @ 50..100 => 1900 + short,
        whole => whole,
    };
    let clock = |time| Clock {
        year,
        month,
        day,
        time,
    };
    let Some(time) = words.next() else {
        return of(clock(None), String::new(), None);
    };
    let mut time = time.split(':').map(|part| part.parse::<u8>().ok());
    let (hour, minute) = (time.next()??, time.next()??);
    let (zone, offset) = zone(words.next().unwrap_or_default())?;
    of(clock(Some((hour, minute))), zone, offset)
}

/// Seconds or milliseconds since 1970, by how many there are.
fn counted(text: &str) -> Option<When> {
    let whole = text.split('.').next().unwrap_or_default();
    let count: u64 = whole.parse().ok()?;
    let ms = match whole.len() {
        10 => count * 1_000,
        13 => count,
        _ => return None,
    };
    Some(When::at(ms))
}
