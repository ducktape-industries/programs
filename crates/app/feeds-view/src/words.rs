//! What the feeds view says, and how it says a moment: an instant by the reader's own clock, and a
//! service's own clock as it stands on the wall there.
use feeds_contract::recipe::{ADDRESS, Recipe};
use feeds_contract::{Address, Clock, Feed, Held, Move, Part, Source, State, Thing, When, Why};
use view::design;

pub(crate) const NAME: &str = "Feeds";
pub(crate) const NEW: &str = "New feed";
pub(crate) const READING: &str = "Reading";
pub(crate) const UNREAD: &str = "Feeds did not read";
pub(crate) const FEED_UNREAD: &str = "This feed did not read";
pub(crate) const THING_UNREAD: &str = "This did not read";
pub(crate) const NONE_YET: &str = "Nothing is followed yet";
pub(crate) const NONE_YET_HINT: &str =
    "Paste the address of a calendar, a list or a sheet, and what is new there comes here.";
pub(crate) const PICK: &str = "Pick a feed";
pub(crate) const PICK_HINT: &str = "What came of it shows here.";
pub(crate) const PASTE: &str =
    "Paste the address of a calendar, a list or a sheet you already look at.";
pub(crate) const ADDRESS_NAMED: &str = "Address";
pub(crate) const ADDRESS_LIKE: &str = "meetup.com/hackland-makerspace";
pub(crate) const READ_IT: &str = "Read it";
pub(crate) const WHAT_IT_MAY: &str = "Only what anyone can open without signing in. What it brings here, everyone on this network can \
     read.";
pub(crate) const SIGNED_OUT: &str = "Sign in to follow something";
pub(crate) const SIGNED_OUT_HINT: &str = "What is followed here says who asked for it.";
pub(crate) const NO_FEED: &str = "No feed is here";
pub(crate) const NO_FEED_HINT: &str = "It is followed no more, or never was.";
pub(crate) const NO_THING: &str = "Nothing is here";
pub(crate) const NO_THING_HINT: &str = "It is no longer kept, or never came.";
pub(crate) const NOTHING_CAME: &str = "Nothing is listed there yet.";
pub(crate) const IS_IT_RIGHT: &str = "Is each part right?";
pub(crate) const FOLLOWED_AGAIN: &str =
    "It is read again once someone says that each part is right.";
pub(crate) const IT_HAS_NONE: &str = "It has none";
pub(crate) const NOT_IN_THIS_ONE: &str = "Not in this one";
pub(crate) const SEARCH: &str = "Search";
pub(crate) const BEFORE: &str = "The one before";
pub(crate) const AFTER: &str = "The next one";
pub(crate) const CALLED: &str = "Name";
pub(crate) const READS: &str = "Reads";
pub(crate) const TELLS: &str = "Tells";
pub(crate) const NO_ROOM: &str = "No room";
pub(crate) const SEARCH_ROOMS: &str = "Search rooms";
pub(crate) const FOLLOW: &str = "Follow";
pub(crate) const CANCEL: &str = "Cancel";
pub(crate) const SETTINGS: &str = "Settings";
pub(crate) const CHANGE_ADDRESS: &str = "Change address";
pub(crate) const READ_NOW: &str = "Read now";
pub(crate) const CHECK_PARTS: &str = "Check the parts";
pub(crate) const ASK_AGENT: &str = "Ask an agent";
pub(crate) const SEARCH_AGENTS: &str = "Search agents";
pub(crate) const ASKED_IT: &str =
    "The agent was asked. It goes on here once the agent has shown how.";
pub(crate) const ASKING_IT: &str = "Asking the agent";
pub(crate) const SEE_THE_ANSWER: &str = "Open the conversation";
pub(crate) const STILL_HERE: &str = "What came before is still here.";
pub(crate) const SAVE: &str = "Save";
pub(crate) const TELL_A_ROOM: &str = "Tell a room";
pub(crate) const STOP_TELLING: &str = "Stop";
pub(crate) const STOP: &str = "Stop following";
pub(crate) const STOP_TAKES: &str = "What came of it goes with it, for everyone here.";
pub(crate) const KEEP: &str = "Keep following";
pub(crate) const BROUGHT_BY_ITS_OPENER: &str = "Brought by who opened it";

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
    name.map_or_else(|| format!("account {number}"), str::to_owned)
}

pub(crate) fn unread(what: &str, why: &str) -> String {
    format!("{what}: {}.", design::clause(why))
}

pub(crate) fn refused_of(what: &str, why: &str) -> String {
    format!("{what}: {why}")
}

pub(crate) fn not_told(room: &str, why: &str) -> String {
    format!(
        "It is followed, but #{room} is not told of it: {}.",
        design::clause(why)
    )
}

pub(crate) fn brought_by(who: &str) -> String {
    format!("Brought by {who}")
}

pub(crate) fn tells(rooms: &[String]) -> String {
    let rooms: Vec<String> = rooms.iter().map(|room| format!("#{room}")).collect();
    format!("Tells {}", rooms.join(", "))
}

pub(crate) fn stop_telling(room: &str) -> String {
    format!("Stop telling #{room}")
}

pub(crate) fn open_on(host: &str) -> String {
    format!("Open on {host}")
}

pub(crate) fn is_reading(host: &str) -> String {
    format!("A computer of this network is reading {host}")
}

pub(crate) fn known_as(recipe: &str) -> String {
    format!("Known here as: {recipe}")
}

/// The first of ten.
pub(crate) fn place(shown: usize, came: u32) -> String {
    let nth = match shown {
        0 => "first",
        1 => "second",
        _ => "third",
    };
    match came {
        0 | 1 => "The one that came".to_owned(),
        came => format!("The {nth} of {came} that came"),
    }
}

/// How often: `Every 15 minutes`, `Every day`.
pub(crate) fn every(minutes: u32) -> String {
    let (count, one, many) = match minutes {
        minutes if minutes % 1_440 == 0 => (minutes / 1_440, "day", "days"),
        minutes if minutes % 60 == 0 => (minutes / 60, "hour", "hours"),
        minutes => (minutes, "minute", "minutes"),
    };
    match count {
        1 => format!("Every {one}"),
        count => format!("Every {count} {many}"),
    }
}

fn ago(now: u64, then: u64) -> String {
    let minutes = now.saturating_sub(then) / 60_000;
    let said = match minutes {
        0 => return "just now".to_owned(),
        1..60 => format!("{minutes} min"),
        60..1_440 => design::plural(minutes / 60, "hour", "hours"),
        _ => design::plural(minutes / 1_440, "day", "days"),
    };
    format!("{said} ago")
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

pub(crate) fn moment(when: &When, year: u16) -> String {
    at_home(when).said(year)
}

/// A time of this network's own: `today, 14:20`, or the day where it is another.
fn time(ms: u64, now: u64) -> String {
    let (at, now) = (here(ms), here(now));
    let day = |clock: Clock| (clock.year, clock.month, clock.day);
    let when = When {
        clock: Some(at),
        ..When::default()
    };
    match (at.time, day(at) == day(now)) {
        (Some((hour, minute)), true) => format!("today, {hour:02}:{minute:02}"),
        _ => when.said(now.year),
    }
}

fn day(ms: u64, now: u64) -> String {
    let whole_day = Clock {
        time: None,
        ..here(ms)
    };
    let when = When {
        clock: Some(whole_day),
        ..When::default()
    };
    when.said(here(now).year)
}

fn hour_or_day(ms: u64, now: u64) -> String {
    let said = time(ms, now);
    said.strip_prefix("today, ").unwrap_or(&said).to_owned()
}

/// How a feed stands in the list, in a few words.
pub(crate) fn stands(feed: &Feed, now: u64) -> Stands {
    let (said, tone) = match (&feed.source, &feed.state) {
        (Source::Brought, _) => (BROUGHT_BY_ITS_OPENER.to_owned(), Tone::Quiet),
        (_, State::Reading) => (READING.to_owned(), Tone::Quiet),
        (_, State::Asked) => ("Waits for a yes to its parts".to_owned(), Tone::Late),
        (_, State::Unread(Why::Unknown { .. })) => ("Not known here yet".to_owned(), Tone::Quiet),
        (_, State::Unread(_)) => ("Not followed".to_owned(), Tone::Bad),
        (Source::Read(address), State::Following { .. }) => {
            let read = address.read.map(|read| format!("Read {}", ago(now, read)));
            (read.unwrap_or_else(|| READING.to_owned()), Tone::Quiet)
        }
        (_, State::Failing(kept)) => match &kept.why {
            Why::AskedToWait { until, .. } => {
                let again = format!("Reads again at {}", hour_or_day(*until, now));
                (again, Tone::Quiet)
            }
            _ => {
                let since = format!("Not read since {}", hour_or_day(kept.since, now));
                (since, Tone::Late)
            }
        },
        (_, State::Stopped(kept)) => (format!("Stopped {}", day(kept.since, now)), Tone::Bad),
    };
    Stands { said, tone }
}

/// How a feed stands on its own page: with how often it is read, and the hour it stopped at.
pub(crate) fn stands_whole(feed: &Feed, now: u64) -> Stands {
    let short = stands(feed, now);
    match (&feed.source, &feed.state) {
        (Source::Read(address), State::Following { .. }) if address.read.is_some() => {
            let every = every(address.every).to_lowercase();
            Stands {
                said: format!("{}, {every}", short.said),
                tone: Tone::Good,
            }
        }
        (_, State::Stopped(kept)) => Stands {
            said: format!("Stopped {}", time(kept.since, now)),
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
        return seen.told(year);
    }
    let thing = &held.thing;
    let parts = [Part::At, Part::State, Part::Who];
    let said = parts.map(|one| part(thing, one, year));
    let said: Vec<String> = said.into_iter().filter(|said| !said.is_empty()).collect();
    said.join(", ")
}

/// What an agent is asked, with all it needs to begin.
pub(crate) fn asks_an_agent(address: &str, feed: u64, link: &str, program: &str) -> String {
    format!(
        "Please show this network how to read {address}, so that {link} can be followed.\n\n\
         Open the address and see what it answers and what its terms allow. A recipe is how \
         {program} reads a service: ask it Common to see what one looks like, add one for this \
         service with Teach, then send Again with feed {feed}, no address and the recipe's name. I'll \
         say on that page whether each part is right. If it can only be read with a key or a \
         sign-in, teach nothing and tell me so."
    )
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
