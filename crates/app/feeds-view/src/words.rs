//! What the feeds view says, and how it says a moment: an instant by the reader's own clock, and a
//! service's own clock as it stands on the wall there.
use feeds_contract::recipe::{ADDRESS, Recipe};
use feeds_contract::{Address, Clock, Feed, Held, Move, Part, Source, State, Thing, When, Why};
use view::design;

pub(crate) const ADDRESS_LIKE: &str = "meetup.com/hackland-makerspace";

/// How a feed stands, and how it is drawn.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Stands {
    pub(crate) said: String,
    pub(crate) tone: Tone,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Tone {
    #[default]
    Quiet,
    Good,
    Late,
    Bad,
}

pub(crate) fn account(number: u64, name: Option<&str>) -> String {
    name.map_or_else(|| say!(account_number, number), str::to_owned)
}

pub(crate) fn unread(what: &str, why: &str) -> String {
    format!("{what}: {}.", design::clause(why))
}

pub(crate) fn refused_of(what: &str, why: &str) -> String {
    format!("{what}: {why}")
}

pub(crate) fn not_told(room: &str, why: &str) -> String {
    say!(it_is_followed_but_room, room, why = design::clause(why))
}

pub(crate) fn brought_by(who: &str) -> String {
    say!(brought_by_who, who)
}

pub(crate) fn tells(rooms: &[String]) -> String {
    let rooms: Vec<String> = rooms.iter().map(|room| format!("#{room}")).collect();
    say!(tells_rooms, rooms = rooms.join(", "))
}

pub(crate) fn stop_telling(room: &str) -> String {
    say!(stop_telling_room, room)
}

pub(crate) fn open_on(host: &str) -> String {
    say!(open_on_host, host)
}

pub(crate) fn is_reading(host: &str) -> String {
    say!(computer_of_this_network_is, host)
}

pub(crate) fn known_as(recipe: &str) -> String {
    say!(known_here_as_recipe, recipe)
}

/// The first of ten.
pub(crate) fn place(shown: usize, came: u32) -> String {
    match (shown, came) {
        (_, 0 | 1) => say!(one_that_came).to_owned(),
        (0, came) => say!(first_of_came_that_came, came),
        (1, came) => say!(second_of_came_that_came, came),
        (_, came) => say!(third_of_came_that_came, came),
    }
}

/// How often: `Every 15 minutes`, `Every day`.
pub(crate) fn every(minutes: u32) -> String {
    match minutes {
        minutes if minutes % 1_440 == 0 => say!(every_days, days = minutes / 1_440),
        minutes if minutes % 60 == 0 => say!(every_hours, hours = minutes / 60),
        minutes => say!(every_minutes, minutes),
    }
}

fn ago(now: u64, then: u64) -> String {
    let minutes = now.saturating_sub(then) / 60_000;
    match minutes {
        0 => say!(just_now).to_owned(),
        1..60 => say!(minutes_ago, minutes),
        60..1_440 => say!(hours_ago, hours = minutes / 60),
        _ => say!(days_ago, days = minutes / 1_440),
    }
}

fn here(ms: u64) -> Clock {
    Clock::at(design::local(ms))
}

/// The year it is for the reader.
pub(crate) fn year(now: u64) -> u16 {
    here(now).year
}

/// An instant by the reader's clock, and any other moment as its service says it.
fn at_home(when: &When) -> When {
    match when.ms.filter(|_| when.is_an_instant()) {
        Some(ms) => When {
            clock: Some(here(ms)),
            zone: String::new(),
            ..when.clone()
        },
        None => when.clone(),
    }
}

fn weekday(clock: &Clock) -> &'static str {
    let days = feeds_contract::when::days_to(clock.year, clock.month, clock.day);
    match (days + 3).rem_euclid(7) {
        0 => say!(mon),
        1 => say!(tue),
        2 => say!(wed),
        3 => say!(thu),
        4 => say!(fri),
        5 => say!(sat),
        _ => say!(sun),
    }
}

fn month_and_day(month: u8, day: u8) -> String {
    match month {
        1 => say!(january_day, day),
        2 => say!(february_day, day),
        3 => say!(march_day, day),
        4 => say!(april_day, day),
        5 => say!(may_day, day),
        6 => say!(june_day, day),
        7 => say!(july_day, day),
        8 => say!(august_day, day),
        9 => say!(september_day, day),
        10 => say!(october_day, day),
        11 => say!(november_day, day),
        _ => say!(december_day, day),
    }
}

/// A day, its year only where it is not this one.
fn date(clock: &Clock, this_year: u16) -> String {
    let date = match clock.year == this_year {
        true => month_and_day(clock.month, clock.day),
        false => design::day_of(clock.year.into(), clock.month.into(), clock.day.into()),
    };
    say!(date_with_weekday, date, weekday = weekday(clock))
}

fn hour(when: &When) -> Option<String> {
    let (hour, minute) = when.clock?.time?;
    let hour = format!("{hour:02}:{minute:02}");
    Some(match when.is_an_instant() {
        true => format!("{hour} {}", when.zone),
        false => hour,
    })
}

fn said(when: &When, this_year: u16) -> String {
    let Some(clock) = &when.clock else {
        return when.written.clone();
    };
    let date = date(clock, this_year);
    match (hour(when), when.repeats) {
        (Some(hour), true) => say!(date_hour_repeats, date, hour),
        (Some(hour), false) => format!("{date}, {hour}"),
        (None, true) => say!(date_repeats, date),
        (None, false) => date,
    }
}

pub(crate) fn moment(when: &When, year: u16) -> String {
    said(&at_home(when), year)
}

/// A time of this network's own: `today, 14:20`, or the day where it is another.
fn time(ms: u64, now: u64) -> String {
    let (at, now) = (here(ms), here(now));
    let when = When {
        clock: Some(at),
        ..When::default()
    };
    match hour(&when).filter(|_| is_one_day(&at, &now)) {
        Some(hour) => say!(today_hour, hour),
        None => said(&when, now.year),
    }
}

fn is_one_day(one: &Clock, other: &Clock) -> bool {
    (one.year, one.month, one.day) == (other.year, other.month, other.day)
}

fn day(ms: u64, now: u64) -> String {
    date(&here(ms), here(now).year)
}

fn hour_or_day(ms: u64, now: u64) -> String {
    let at = here(ms);
    let when = When {
        clock: Some(at),
        ..When::default()
    };
    let hour = hour(&when).filter(|_| is_one_day(&at, &here(now)));
    hour.unwrap_or_else(|| said(&when, here(now).year))
}

/// How a feed stands in the list, in a few words.
pub(crate) fn stands(feed: &Feed, now: u64) -> Stands {
    let (said, tone) = match (&feed.source, &feed.state) {
        (Source::Brought, _) => (say!(brought_by_who_opened_it).to_owned(), Tone::Quiet),
        (_, State::Reading) => (say!(reading).to_owned(), Tone::Quiet),
        (_, State::Asked) => (say!(waits_for_yes_to_its).to_owned(), Tone::Late),
        (_, State::Unread(Why::Unknown { .. })) => {
            (say!(not_known_here_yet).to_owned(), Tone::Quiet)
        }
        (_, State::Unread(_)) => (say!(not_followed).to_owned(), Tone::Bad),
        (Source::Read(address), State::Following { .. }) => {
            let read = address
                .read
                .map(|read| say!(read_read, read = ago(now, read)));
            (
                read.unwrap_or_else(|| say!(reading).to_owned()),
                Tone::Quiet,
            )
        }
        (_, State::Failing(kept)) => match &kept.why {
            Why::AskedToWait { until, .. } => {
                let again = say!(reads_again_at_now, now = hour_or_day(*until, now));
                (again, Tone::Quiet)
            }
            _ => {
                let since = say!(not_read_since_now, now = hour_or_day(kept.since, now));
                (since, Tone::Late)
            }
        },
        (_, State::Stopped(kept)) => (say!(stopped_now, now = day(kept.since, now)), Tone::Bad),
    };
    Stands { said, tone }
}

/// How a feed stands on its own page: with how often it is read, and the hour it stopped at.
pub(crate) fn stands_whole(feed: &Feed, now: u64) -> Stands {
    let short = stands(feed, now);
    match (&feed.source, &feed.state) {
        (Source::Read(address), State::Following { .. }) if address.read.is_some() => {
            let every = every(address.every);
            Stands {
                said: say!(read_and_how_often, read = short.said, every),
                tone: Tone::Good,
            }
        }
        (_, State::Stopped(kept)) => Stands {
            said: say!(stopped_now, now = time(kept.since, now)),
            ..short
        },
        _ => short,
    }
}

/// Why a feed is not read as it should be, to whoever has its page open.
pub(crate) fn why(state: &State) -> Option<&Why> {
    match state {
        State::Unread(why) => Some(why),
        State::Failing(kept) | State::Stopped(kept) => Some(&kept.why),
        State::Following { trouble } => trouble.as_ref(),
        State::Reading | State::Asked => None,
    }
}

fn holes(address: &Address) -> String {
    let holes = address.holes.iter().filter(|(name, _)| name != ADDRESS);
    let holes: Vec<&str> = holes.map(|(_, said)| said.as_str()).collect();
    holes.join("/")
}

/// What an address is: `GitHub issues, outline/outline`.
pub(crate) fn what_it_is(address: &Address) -> String {
    let named = address.recipe.as_ref().map(|recipe: &Recipe| &recipe.name);
    let which = match holes(address) {
        none if none.is_empty() => feeds_contract::host_of(&address.address),
        holes => holes,
    };
    match named {
        Some(name) => format!("{name}, {which}"),
        None => which,
    }
}

/// What a feed is called until somebody says otherwise.
pub(crate) fn named_after(address: &Address) -> String {
    match holes(address) {
        none if none.is_empty() => feeds_contract::host_of(&address.address),
        holes => holes,
    }
}

pub(crate) fn part(thing: &Thing, part: Part, year: u16) -> String {
    let said = |when: &Option<When>| {
        let said = when.as_ref().map(|when| moment(when, year));
        said.unwrap_or_default()
    };
    match part {
        Part::Id => thing.id.clone(),
        Part::Title => thing.title.clone(),
        Part::Words => thing.words.clone(),
        Part::Who => thing.who.clone(),
        Part::At => said(&thing.at),
        Part::Created => said(&thing.created),
        Part::Changed => said(&thing.changed),
        Part::State => thing.state_said(),
        Part::Link => thing.link.clone(),
    }
}

pub(crate) fn field(field: &feeds_contract::Field, year: u16) -> String {
    let when = field.when.as_ref().map(|when| moment(when, year));
    when.unwrap_or_else(|| field.said.clone())
}

/// A thing in a line under its title: what became of it where it moved, else when it is, how it
/// stands and who made it.
pub(crate) fn about(held: &Held, year: u16) -> String {
    let as_seen_here = |thing: &Thing| Thing {
        at: thing.at.as_ref().map(at_home),
        ..thing.clone()
    };
    if !matches!(held.came_to(), Move::Came | Move::Found) {
        let seen = Held {
            thing: as_seen_here(&held.thing),
            was: held.was.as_ref().map(as_seen_here),
            ..held.clone()
        };
        return became(&seen, year);
    }
    let thing = &held.thing;
    let parts = [Part::At, Part::State, Part::Who];
    let said = parts.map(|one| part(thing, one, year));
    let said: Vec<String> = said.into_iter().filter(|said| !said.is_empty()).collect();
    said.join(", ")
}

/// What became of a thing, in words that name the day once where only the hour moved.
fn became(held: &Held, year: u16) -> String {
    match held.came_to() {
        Move::Reopened => say!(open_again).to_owned(),
        Move::Changed => changes(held, year).join(" "),
        Move::Ended | Move::Came | Move::Found => match held.thing.state_said().as_str() {
            "" => say!(over).to_owned(),
            state => format!("{state}."),
        },
    }
}

fn changes(held: &Held, year: u16) -> Vec<String> {
    let Some(was) = &held.was else {
        return Vec::new();
    };
    let changed = |moved: Part| {
        let (now, before) = (part(&held.thing, moved, year), part(was, moved, year));
        match (moved, &held.thing.at, &was.at) {
            (Part::At, Some(at), Some(was_at)) => moved_to(at, was_at, year),
            _ => match (now.as_str(), before.as_str()) {
                ("", _) => say!(part_is_no_longer_said, part = part_name(moved)),
                (now, "") => format!("{}: {now}.", part_name(moved)),
                (now, before) => say!(part_now_it_was, part = part_name(moved), now, before),
            },
        }
    };
    let moved = held.thing.parts_moved_from(was, held.time);
    moved.into_iter().map(changed).collect()
}

fn moved_to(now: &When, before: &When, year: u16) -> String {
    let same_day = now.clock.zip(before.clock);
    let same_day = same_day.filter(|(now, before)| is_one_day(now, before));
    match (same_day, hour(now), hour(before)) {
        (Some((clock, _)), Some(now), Some(before)) => {
            say!(date_now_hour_it_was, date = date(&clock, year), now, before)
        }
        _ => say!(
            now_it_was,
            now = said(now, year),
            before = said(before, year)
        ),
    }
}

pub(crate) fn part_name(part: Part) -> &'static str {
    match part {
        Part::Id => say!(number),
        Part::Title => say!(title),
        Part::Words => say!(text),
        Part::Who => say!(who),
        Part::At => say!(date),
        Part::Created => say!(created),
        Part::Changed => say!(changed),
        Part::State => say!(state),
        Part::Link => say!(link),
    }
}

pub(crate) fn why_said(why: &Why) -> String {
    match why {
        Why::Gone { host, .. } => say!(host_says_there_is_nothing, host),
        Why::SignIn { host, .. } => say!(host_opens_this_only_to, host),
        Why::PartGone { host, part } => {
            say!(host_no_longer_sends_part, host, part = part_name(*part))
        }
        Why::Unreadable { host, said } => say!(what_host_sends_does_not_read, host, said),
        Why::NoAnswer { host, said } => say!(host_does_not_answer, host, said),
        Why::AskedToWait { host, .. } => say!(host_asks_not_to_be_read, host),
        Why::ComputerSilent { .. } => say!(computer_has_not_answered).to_owned(),
        Why::NoComputer => say!(no_computer_reads_this_yet).to_owned(),
        Why::Unknown { host } => say!(nobody_has_shown_how_to_read, host),
        Why::Empty { host } => say!(host_lists_nothing_here_yet, host),
        Why::BrokeOff { said, .. } => say!(computer_broke_off, said),
    }
}

/// What an agent is asked, with all it needs to begin.
pub(crate) fn asks_an_agent(address: &str, feed: u64, link: &str, program: &str) -> String {
    say!(please_show_this_network_how, address, link, program, feed)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOON: u64 = 1_798_200_000_000;
    const HOUR: u64 = 3_600_000;

    #[test]
    fn how_often_is_said_in_the_largest_whole_measure() {
        let said = [1, 5, 60, 90, 360, 1_440].map(every);
        assert_eq!(
            said,
            [
                "Every minute",
                "Every 5 minutes",
                "Every hour",
                "Every 90 minutes",
                "Every 6 hours",
                "Every day"
            ]
        );
    }

    #[test]
    fn a_time_of_today_is_said_by_its_hour() {
        assert_eq!(time(NOON, NOON + HOUR), "today, 12:00");
        assert_eq!(time(NOON, NOON + 24 * HOUR), "Fri 25 Dec, 12:00");
        assert_eq!(hour_or_day(NOON, NOON), "12:00");
        assert_eq!(day(NOON, NOON), "Fri 25 Dec");
    }

    #[test]
    fn an_instant_is_said_by_the_readers_clock_and_a_wall_clock_as_it_stands() {
        let instant = When::at(NOON);
        assert_eq!(moment(&instant, 2026), "Fri 25 Dec, 12:00");
        let on_the_wall = When {
            zone: "Pacific/Auckland".into(),
            ..When::at(NOON)
        };
        assert_eq!(moment(&on_the_wall, 2026), "Fri 25 Dec, 12:00");
    }
}
