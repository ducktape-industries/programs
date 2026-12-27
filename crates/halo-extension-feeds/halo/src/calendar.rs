//! An iCalendar file (RFC 5545) as services send it: each event an item, its own words under each
//! property's name, a repeating one at the next date it falls on, and each clock in the zone the
//! file itself describes.
use feeds::{Clock, When};
use serde_json::{Map, Value};

use crate::moments::{self, clock_run_together};
use crate::rules::Rule;

const DAY_MS: i64 = 86_400_000;
/// After so many years every date falls on its weekday again, so a rule that found none finds none.
const A_FULL_ROUND: i64 = 28 * 366;

#[derive(Clone, Debug)]
struct Property {
    name: String,
    params: Vec<(String, String)>,
    said: String,
}

type Properties = Vec<Property>;

/// A stretch of a zone's year: the clock it begins at, by the clock before it, and what is ahead of
/// UTC before and in it, in minutes.
#[derive(Clone, Debug)]
struct Stretch {
    begins: Clock,
    rule: Option<Rule>,
    before: i64,
    ahead: i64,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Calendar {
    events: Vec<Properties>,
    zones: Vec<(String, Vec<Stretch>)>,
}

fn unfolded(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for line in text.lines() {
        match (line.strip_prefix([' ', '\t']), lines.last_mut()) {
            (Some(rest), Some(last)) => last.push_str(rest),
            _ => lines.push(line.to_owned()),
        }
    }
    lines
}

/// The place of the first of these letters outside quotes.
fn outside_quotes(text: &str, letters: &[char]) -> Option<usize> {
    let mut quoted = false;
    let mut letter_there = text.char_indices().filter(|(_, letter)| {
        if *letter == '"' {
            quoted = !quoted;
        }
        !quoted && letters.contains(letter)
    });
    letter_there.next().map(|(at, _)| at)
}

fn property(line: &str) -> Option<Property> {
    let (named, said) = line.split_at_checked(outside_quotes(line, &[':'])?)?;
    let mut left = named;
    let mut parts = Vec::new();
    while let Some(at) = outside_quotes(left, &[';']) {
        parts.push(&left[..at]);
        left = &left[at + 1..];
    }
    parts.push(left);
    let mut parts = parts.into_iter();
    let name = parts.next()?.to_ascii_uppercase();
    let params = parts.filter_map(|param| {
        let (name, said) = param.split_once('=')?;
        Some((name.to_ascii_uppercase(), said.trim_matches('"').to_owned()))
    });
    Some(Property {
        name,
        params: params.collect(),
        said: said[1..].to_owned(),
    })
}

fn unescaped(text: &str) -> String {
    let mut plain = String::new();
    let mut letters = text.chars();
    while let Some(letter) = letters.next() {
        match letter {
            '\\' => match letters.next() {
                Some('n' | 'N') => plain.push('\n'),
                Some(letter) => plain.push(letter),
                None => plain.push('\\'),
            },
            letter => plain.push(letter),
        }
    }
    plain
}

fn held<'a>(properties: &'a Properties, name: &str) -> Option<&'a Property> {
    properties.iter().find(|property| property.name == name)
}

fn param<'a>(property: &'a Property, name: &str) -> Option<&'a str> {
    let mut params = property.params.iter();
    params
        .find(|(held, _)| held == name)
        .map(|(_, said)| said.as_str())
}

pub(crate) fn read(text: &str) -> Result<Calendar, String> {
    let mut calendar = Calendar::default();
    let mut open: Vec<(String, Properties)> = Vec::new();
    let mut stretches = Vec::new();
    for line in unfolded(text) {
        let Some(property) = property(&line) else {
            continue;
        };
        match property.name.as_str() {
            "BEGIN" => open.push((property.said.to_ascii_uppercase(), Vec::new())),
            "END" => match open.pop() {
                Some((kind, event)) if kind == "VEVENT" => calendar.events.push(event),
                Some((kind, zone)) if kind == "VTIMEZONE" => {
                    let stretches = std::mem::take(&mut stretches);
                    if let Some(named) = held(&zone, "TZID") {
                        calendar.zones.push((named.said.clone(), stretches));
                    }
                }
                Some((kind, part)) if kind == "STANDARD" || kind == "DAYLIGHT" => {
                    stretches.extend(stretch(&part));
                }
                Some((kind, _)) if kind == "VCALENDAR" => return Ok(calendar),
                _ => {}
            },
            _ => {
                if let Some((_, properties)) = open.last_mut() {
                    properties.push(property);
                }
            }
        }
    }
    Err("it is no whole calendar".to_owned())
}

fn stretch(part: &Properties) -> Option<Stretch> {
    let ahead = |name| moments::offset(&held(part, name)?.said);
    Some(Stretch {
        begins: clock_run_together(&held(part, "DTSTART")?.said)?.0,
        rule: held(part, RULE).and_then(|rule| Rule::read(&rule.said)),
        before: ahead("TZOFFSETFROM")?,
        ahead: ahead("TZOFFSETTO")?,
    })
}

fn on_day(start: Clock, day: i64) -> Clock {
    let ms = u64::try_from(day * DAY_MS).unwrap_or_default();
    Clock {
        time: start.time,
        ..Clock::at(ms)
    }
}

impl Stretch {
    /// When it last began at or before a clock.
    fn last_began(&self, clock: Clock) -> Option<Clock> {
        let first = (self.begins <= clock).then_some(self.begins)?;
        let Some(rule) = &self.rule else {
            return Some(first);
        };
        let days = (clock.days() - 366..=clock.days()).rev();
        let mut began = days.map(|day| on_day(self.begins, day)).filter(|day| {
            let has_begun = self.begins <= *day && *day <= clock;
            has_begun && rule.falls_on(self.begins, *day) && rule.goes_on(*day, 0)
        });
        began.next().or(Some(first))
    }
}

impl Calendar {
    /// How far ahead of UTC a clock in a zone is, in minutes, where the file describes the zone.
    fn ahead(&self, zone: &str, clock: Clock) -> Option<i64> {
        let mut zones = self.zones.iter();
        let (_, stretches) = zones.find(|(named, _)| named == zone)?;
        let began = stretches
            .iter()
            .filter_map(|stretch| Some((stretch.last_began(clock)?, stretch.ahead)));
        let latest = began.max_by_key(|(began, _)| *began);
        let earliest = || stretches.iter().min_by_key(|stretch| stretch.begins);
        latest
            .map(|(_, ahead)| ahead)
            .or_else(|| earliest().map(|stretch| stretch.before))
    }

    fn moment(&self, said: &str, zone: Option<&str>) -> Option<When> {
        let (clock, rest) = clock_run_together(said)?;
        match (rest, zone, clock.time) {
            ("", Some(zone), Some(_)) => {
                moments::of(clock, zone.to_owned(), self.ahead(zone, clock))
            }
            _ => Some(moments::read(said)),
        }
    }

    /// The moment a value of an event's says, repeating where the event does and this is its start.
    pub(crate) fn when(&self, event: &Value, place: &str, value: &Value) -> Option<When> {
        let said = crate::items::said(value)?;
        let zone = value.get("TZID").and_then(Value::as_str);
        let moment = self
            .moment(&said, zone)
            .unwrap_or_else(|| moments::read(&said));
        Some(When {
            repeats: place == START && repeats(event),
            ..moment
        })
    }

    /// Each event as an item, a repeating one at the next date it falls on from `now`.
    pub(crate) fn items(&self, now: u64) -> Vec<Value> {
        self.events
            .iter()
            .map(|event| self.item(event, now))
            .collect()
    }

    fn item(&self, event: &Properties, now: u64) -> Value {
        let mut item = Map::new();
        let next = self.next(event, now);
        for property in event {
            let said = match (property.name == START, &next) {
                (true, Some(next)) => written(*next, &property.said),
                _ => unescaped(&property.said),
            };
            let value = with_params(property, said);
            match item.get_mut(&property.name) {
                Some(Value::Array(list)) => list.push(value),
                Some(one) => {
                    let first = one.take();
                    *one = Value::Array(vec![first, value]);
                }
                None => {
                    item.insert(property.name.clone(), value);
                }
            }
        }
        if let Some(id) = id_of(event) {
            item.insert(ID.to_owned(), Value::String(id));
        }
        Value::Object(item)
    }

    /// The date a repeating event falls on next, or fell on last where it falls no more.
    fn next(&self, event: &Properties, now: u64) -> Option<Clock> {
        let begins = held(event, START)?;
        let (start, _) = clock_run_together(&begins.said)?;
        let zone = param(begins, "TZID");
        let rule = Rule::read(&held(event, RULE)?.said)?;
        let rule = rule.there(|until| self.ahead(zone?, until));
        let left_out = self.left_out(event);
        let today = i64::try_from(now).unwrap_or_default().div_euclid(DAY_MS);
        let is_ahead = |clock: Clock| {
            let is_near = clock.days() + 1 >= today;
            let moment = || self.moment(&written(clock, &begins.said), zone);
            is_near && moment().is_some_and(|moment| !moment.is_before(now))
        };
        let last_day = today.max(start.days()) + A_FULL_ROUND;
        let (mut fell, mut last) = (0, None);
        for day in start.days()..=last_day {
            let clock = on_day(start, day);
            let falls = day == start.days() || rule.falls_on(start, clock);
            if !falls {
                continue;
            }
            if !rule.goes_on(clock, fell) {
                break;
            }
            fell += 1;
            if left_out.contains(&clock.days()) {
                continue;
            }
            last = Some(clock);
            if is_ahead(clock) {
                break;
            }
        }
        last
    }

    /// The days a repeating event's rule names and it does not fall on: those it leaves out, and
    /// those that stand in the file as events of their own.
    fn left_out(&self, event: &Properties) -> Vec<i64> {
        let day = |said: &str| Some(clock_run_together(said.trim())?.0.days());
        let own = event.iter().filter(|property| property.name == "EXDATE");
        let excepted = own.flat_map(|dates| dates.said.split(','));
        let uid = held(event, "UID").map(|uid| &uid.said);
        let others = self
            .events
            .iter()
            .filter(|other| held(other, "UID").map(|uid| &uid.said) == uid);
        let moved = others
            .filter_map(|other| held(other, OF_THE_DATE))
            .map(|date| date.said.as_str());
        excepted.chain(moved).filter_map(day).collect()
    }
}

const START: &str = "DTSTART";
const RULE: &str = "RRULE";
const DATES: &str = "RDATE";
const OF_THE_DATE: &str = "RECURRENCE-ID";
/// What names an event for good: its own id, and the date it stands for where it is one of many.
const ID: &str = "ID";

fn id_of(event: &Properties) -> Option<String> {
    let uid = held(event, "UID")?;
    Some(match held(event, OF_THE_DATE) {
        Some(date) => format!("{}/{}", uid.said, date.said),
        None => uid.said.clone(),
    })
}

fn repeats(event: &Value) -> bool {
    [RULE, DATES]
        .iter()
        .any(|named| event.get(*named).is_some())
}

/// Whether an event repeats in a way this does not read, so when it falls next is not known.
pub(crate) fn may_fall_again(event: &Value) -> bool {
    let is_read = |rule: String| Rule::read(&rule).is_some();
    let rule = crate::items::part(event, RULE);
    event.get(DATES).is_some() || rule.is_some_and(|rule| !is_read(rule))
}

/// A clock written as `like` is, in UTC where that one is.
fn written(clock: Clock, like: &str) -> String {
    let date = format!("{:04}{:02}{:02}", clock.year, clock.month, clock.day);
    let in_utc = match like.ends_with('Z') {
        true => "Z",
        false => "",
    };
    match clock.time {
        Some((hour, minute)) => format!("{date}T{hour:02}{minute:02}00{in_utc}"),
        None => date,
    }
}

fn with_params(property: &Property, said: String) -> Value {
    let mut params = property
        .params
        .iter()
        .filter(|(name, _)| name != "VALUE")
        .peekable();
    if params.peek().is_none() {
        return Value::String(said);
    }
    let mut value: Map<String, Value> = params
        .map(|(name, said)| (name.clone(), Value::String(said.clone())))
        .collect();
    value.insert(String::new(), Value::String(said));
    Value::Object(value)
}
