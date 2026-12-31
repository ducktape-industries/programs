//! A calendar (iCalendar, RFC 5545): each event an entry, known again by its own id. An event that repeats
//! is one entry, and a date of it that was moved or called off by itself is another.
//!
//! A clock stands as the calendar writes it beside the name of its zone. When it falls in another zone is
//! for whoever shows it, so that no validator goes through the years of a rule a stranger wrote.
use super::{Holds, Read, Said};
use crate::{Stands, When, when};

const OPENS: &str = "BEGIN:VCALENDAR";

pub(super) fn is_one(page: &str) -> bool {
    let opens = page.trim_start().get(..OPENS.len());
    opens.is_some_and(|opens| opens.eq_ignore_ascii_case(OPENS))
}

/// A line of a calendar: `DTSTART;TZID=Pacific/Auckland:20270107T180000`.
struct Line {
    name: String,
    /// The zone its clock is of, or whom it names.
    zone: String,
    called: String,
    said: String,
}

fn whole_lines(page: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for line in page.lines() {
        match (line.strip_prefix([' ', '\t']), lines.last_mut()) {
            (Some(rest), Some(before)) => before.push_str(rest),
            _ => lines.push(line.to_owned()),
        }
    }
    lines
}

/// What stands before the first of these letters that is in no quotes, that letter, and what is after it.
fn parted<'a>(line: &'a str, by: &[char]) -> Option<(&'a str, char, &'a str)> {
    let mut is_quoted = false;
    for (at, letter) in line.char_indices() {
        is_quoted ^= letter == '"';
        if !is_quoted && by.contains(&letter) {
            return Some((&line[..at], letter, &line[at + letter.len_utf8()..]));
        }
    }
    None
}

fn read_line(line: &str) -> Option<Line> {
    let (name, mut parted_by, mut left) = parted(line, &[';', ':'])?;
    let mut read = Line {
        name: name.to_ascii_uppercase(),
        zone: String::new(),
        called: String::new(),
        said: String::new(),
    };
    while parted_by == ';' {
        let (param, by, after) = parted(left, &[';', ':'])?;
        let (named, value) = param.split_once('=').unwrap_or((param, ""));
        let value = value.trim_matches('"').to_owned();
        match named.to_ascii_uppercase().as_str() {
            "TZID" => read.zone = value,
            "CN" => read.called = value,
            _ => {}
        }
        (parted_by, left) = (by, after);
    }
    read.said = left.to_owned();
    Some(read)
}

fn unescaped(said: &str) -> String {
    let mut plain = String::new();
    let mut letters = said.chars();
    while let Some(letter) = letters.next() {
        plain.push(match letter {
            '\\' => match letters.next() {
                Some('n' | 'N') => '\n',
                Some(letter) => letter,
                None => '\\',
            },
            letter => letter,
        });
    }
    plain
}

pub(super) fn read(page: &str) -> Result<Read, String> {
    let mut within: Vec<String> = Vec::new();
    let mut events = Vec::new();
    let mut event = Event::default();
    let mut called = None;
    for line in whole_lines(page) {
        let Some(line) = read_line(&line) else {
            continue;
        };
        match line.name.as_str() {
            "BEGIN" => within.push(line.said.trim().to_ascii_uppercase()),
            "END" => {
                let ends = within.pop();
                if ends.as_deref() == Some("VEVENT") {
                    events.push(std::mem::take(&mut event));
                }
            }
            _ if within.last().is_some_and(|within| within == "VEVENT") => event.takes(line),
            "X-WR-CALNAME" => called = Some(unescaped(line.said.trim())),
            _ => {}
        }
    }
    if !within.is_empty() {
        return Err("a calendar that breaks off before its end".to_owned());
    }
    let mut events: Vec<Said> = events.into_iter().map(Event::said).collect();
    events.sort_by_key(|event| {
        let stands = event.stands.as_ref();
        when::order(stands.and_then(|stands| stands.at.as_ref()))
    });
    Ok(Read {
        items: events.into_iter().filter_map(Said::item).collect(),
        holds: Holds::Everything,
        called: called.filter(|called| !called.is_empty()),
    })
}

#[derive(Default)]
struct Event {
    uid: String,
    /// The date it stands for, where it is one of an event that repeats.
    instead_of: String,
    called_off: bool,
    state: String,
    begins: Option<When>,
    ends: Option<When>,
    /// How long it is, where that is said in place of its end: `PT1H30M`.
    lasts: String,
    repeats: String,
    left_out: Vec<String>,
    place: String,
    about: String,
    said: Said,
}

impl Event {
    fn takes(&mut self, line: Line) {
        let said = line.said.trim();
        match line.name.as_str() {
            "UID" => self.uid = said.to_owned(),
            "RECURRENCE-ID" => self.instead_of = said.to_owned(),
            "SUMMARY" => self.said.title = unescaped(said),
            "LOCATION" => self.place = unescaped(said),
            "DESCRIPTION" => self.about = super::plain(unescaped(said)),
            "URL" => self.said.link = said.to_owned(),
            "ORGANIZER" => self.said.author = line.called,
            "CREATED" => self.said.published = said.to_owned(),
            "STATUS" => {
                self.called_off = said.eq_ignore_ascii_case("CANCELLED");
                let is_as_any_other = said.eq_ignore_ascii_case("CONFIRMED");
                self.state = match is_as_any_other {
                    true => String::new(),
                    false => said.to_ascii_lowercase(),
                };
            }
            "DTSTART" => self.begins = clock(said, &line.zone),
            "DTEND" => self.ends = clock(said, &line.zone),
            "DURATION" => self.lasts = said.to_owned(),
            "RRULE" => self.repeats = said.to_owned(),
            "EXDATE" => {
                let clocks = said.split(',').filter_map(|at| clock(at, &line.zone));
                self.left_out.extend(clocks.map(|at| at.clock));
            }
            _ => {}
        }
    }

    fn said(self) -> Said {
        let id = match self.instead_of.as_str() {
            "" => self.uid,
            date => format!("{}/{date}", self.uid),
        };
        let ends = self.begins.as_ref().and_then(|begins| match &self.ends {
            Some(ends) => when::last_of(begins, ends),
            None => when::after(begins, &self.lasts),
        });
        let at = self.begins.map(|begins| When {
            repeats: self.repeats,
            left_out: self.left_out,
            ..begins
        });
        let says = [self.place, self.about];
        let says = says.into_iter().filter(|said| !said.trim().is_empty());
        Said {
            id,
            content: says.collect::<Vec<_>>().join("\n\n"),
            stands: Some(Stands {
                state: self.state,
                over: self.called_off,
                at,
                moved: None,
            }),
            ends,
            ..self.said
        }
    }
}

/// A clock as it stands there, in the zone it names, or in UTC.
fn clock(said: &str, zone: &str) -> Option<When> {
    match zone {
        "" => when::read(said),
        zone => when::there(said, zone).or_else(|| when::read(said)),
    }
}
