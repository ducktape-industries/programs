//! The paths of calendar's links: an event, one time of it, and one day of the calendar. What people say
//! about a time stands at the resource of the same name, whose id holds no slash: `7-1-12`.
use crate::{EventId, Time};

/// The kind of the resource a time of an event is.
pub const TIME: &str = "time";
pub const DAY: &str = "day";
const NEW: &str = "new";

/// The kind of the thing whose key opens a private event, and the name of its words in it.
pub const EVENT: &str = "event";
pub const WORDS: &str = "words";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Address {
    Event(EventId),
    Time {
        event: EventId,
        time: Time,
    },
    /// `2027-02-04`.
    Day(String),
    /// The form that makes an event, with a thing in it by the thing's own address, whose steps follow.
    New(Option<String>),
}

impl Address {
    pub fn read(path: &[String]) -> Option<Address> {
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        match path.as_slice() {
            [NEW, thing @ ..] => Some(Address::New((!thing.is_empty()).then(|| thing.join("/")))),
            [event] => Some(Address::Event(event.parse().ok()?)),
            [DAY, day] => Some(Address::Day((*day).to_owned())),
            [event, rule, n] => Some(Address::Time {
                event: event.parse().ok()?,
                time: Time {
                    rule: rule.parse().ok()?,
                    n: n.parse().ok()?,
                },
            }),
            _ => None,
        }
    }

    pub fn event(&self) -> Option<EventId> {
        match self {
            Address::Event(event) | Address::Time { event, .. } => Some(*event),
            Address::Day(_) | Address::New(_) => None,
        }
    }

    pub fn path(&self) -> Vec<String> {
        match self {
            Address::Event(event) => vec![event.to_string()],
            Address::Time { event, time } => {
                vec![event.to_string(), time.rule.to_string(), time.n.to_string()]
            }
            Address::Day(day) => vec![DAY.to_owned(), day.clone()],
            Address::New(thing) => {
                let steps = thing.iter().flat_map(|thing| thing.split('/'));
                let steps = std::iter::once(NEW).chain(steps);
                steps.map(str::to_owned).collect()
            }
        }
    }
}

/// The id of the resource that a time of an event is.
pub fn id_of(event: EventId, time: Time) -> String {
    format!("{event}-{}-{}", time.rule, time.n)
}

pub fn of_id(id: &str) -> Option<(EventId, Time)> {
    let mut parts = id.split('-');
    let event = parts.next()?.parse().ok()?;
    let time = Time {
        rule: parts.next()?.parse().ok()?,
        n: parts.next()?.parse().ok()?,
    };
    parts.next().is_none().then_some((event, time))
}

/// What calendar announces of an event at its address, and of one time at that time's, by its kind.
pub mod announced {
    pub const MADE: &str = "made";
    /// What it says, or who is in it.
    pub const CHANGED: &str = "changed";
    /// It takes place at another time by now, was called off, or is on again.
    pub const MOVED: &str = "moved";
    pub const CALLED_OFF: &str = "called-off";
    pub const ON_AGAIN: &str = "on-again";
    pub const ANSWERED: &str = "answered";
    /// What was due is done, or isn't after all.
    pub const DONE: &str = "done";
    pub const NOT_DONE: &str = "not-done";
    /// A time came to its end, or was to come and doesn't any more. Said only where somebody listens at it
    /// or, of the first, at its event.
    pub const OVER: &str = "over";
}

#[test]
fn a_path_and_an_id_read_back_as_what_they_were_written_from() {
    let time = Time { rule: 1, n: 12 };
    for address in [
        Address::Event(7),
        Address::Time { event: 7, time },
        Address::Day("2027-02-04".to_owned()),
        Address::New(Some("@ducktape-industries/task/3186".to_owned())),
        Address::New(None),
    ] {
        let path = address.path();
        let holds_a_slash = |step: &String| step.contains('/');
        assert!(!path.iter().any(holds_a_slash), "no link has {path:?}");
        assert_eq!(Address::read(&path), Some(address));
    }
    for path in [&["seven"][..], &["7", "1"], &["7", "1", "12", "1"], &[]] {
        let path: Vec<String> = path.iter().map(|part| (*part).to_owned()).collect();
        assert_eq!(Address::read(&path), None);
    }
    assert_eq!(id_of(7, time), "7-1-12");
    assert_eq!(of_id("7-1-12"), Some((7, time)));
    assert_eq!(of_id("7-1"), None);
    assert_eq!(of_id("7-1-12-1"), None);
}
