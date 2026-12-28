//! One thing a service has (an issue, an event, a post), in the one shape every service is read
//! into, and what became of it as it moved.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::recipe::Part;
use crate::when::When;

/// `words` is how its text begins, and the rest is at `link`. `at` is when it takes place or is
/// due, `created` and `changed` when it was made and last changed at its service, `over` that
/// nothing more comes of it.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Thing {
    pub id: String,
    pub title: String,
    pub words: String,
    pub who: String,
    pub at: Option<When>,
    pub created: Option<When>,
    pub changed: Option<When>,
    pub state: String,
    pub over: bool,
    pub link: String,
}

const ID: usize = 300;
const TITLE: usize = 200;
const WORDS: usize = 400;
const WHO: usize = 100;
const STATE: usize = 60;
const LINK: usize = 1_000;

/// What a thing that is no longer at its service says of its state.
pub const REMOVED: &str = "removed";

fn begins(text: &str, letters: usize) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    let text = words.join(" ");
    match text.char_indices().nth(letters) {
        Some((end, _)) => format!("{}…", text[..end].trim_end()),
        None => text,
    }
}

/// Only an address of the web is kept as a link: any other kind would open something on whoever
/// presses it.
fn opens_in_a_browser(link: &str) -> String {
    let link = link.trim();
    let is_of_the_web = link.starts_with("https://") || link.starts_with("http://");
    let is_kept = is_of_the_web && link.chars().count() <= LINK;
    match is_kept {
        true => link.to_owned(),
        false => String::new(),
    }
}

impl Thing {
    /// The thing as it is kept: each part on one line, no longer than a reader needs to know it by.
    pub fn kept(self) -> Thing {
        Thing {
            id: self.id.chars().take(ID).collect(),
            title: begins(&self.title, TITLE),
            words: begins(&self.words, WORDS),
            who: begins(&self.who, WHO),
            state: begins(&self.state, STATE),
            link: opens_in_a_browser(&self.link),
            ..self
        }
    }

    pub fn called(&self) -> &str {
        let named = [&self.title, &self.words, &self.id];
        let mut said = named.into_iter().filter(|text| !text.is_empty());
        said.next().map_or("", String::as_str)
    }

    /// Its state as a sentence begins, whichever way its service writes the word.
    pub fn state_said(&self) -> String {
        let lower = self.state.to_lowercase();
        let mut letters = lower.chars();
        match letters.next() {
            Some(first) => first.to_uppercase().chain(letters).collect(),
            None => String::new(),
        }
    }

    fn part(&self, part: Part, this_year: u16) -> String {
        let when = |when: &Option<When>| {
            let when = when.as_ref();
            when.map(|when| when.said(this_year)).unwrap_or_default()
        };
        match part {
            Part::Id => self.id.clone(),
            Part::Title => self.title.clone(),
            Part::Words => self.words.clone(),
            Part::Who => self.who.clone(),
            Part::At => when(&self.at),
            Part::Created => when(&self.created),
            Part::Changed => when(&self.changed),
            Part::State => self.state_said(),
            Part::Link => self.link.clone(),
        }
    }
}

/// A thing as its feed keeps it: its number there, the step it last moved at, when that was, and
/// how it was before, none for one that has not moved since it came. One that `was_there` before the
/// feed read that far is no news for having come.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Held {
    pub n: u64,
    pub step: u64,
    pub time: u64,
    pub thing: Thing,
    pub was: Option<Thing>,
    pub was_there: bool,
}

/// What the newest move of a thing came to, for whoever hears of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Move {
    Came = 0,
    Changed = 1,
    Ended = 2,
    Reopened = 3,
    /// It was there before the feed read that far, which is told to nobody.
    Found = 4,
}

impl Move {
    pub fn word(self) -> &'static str {
        match self {
            Move::Came => "came",
            Move::Changed => "changed",
            Move::Ended => "ended",
            Move::Reopened => "reopened",
            Move::Found => "found",
        }
    }
}

impl Thing {
    /// Whether this is worth telling of one that was `was` at `now`: another title, date or state,
    /// or over. A repeating one that comes to its next date has not moved.
    pub fn moved_from(&self, was: &Thing, now: u64) -> bool {
        self.over != was.over || !self.parts_moved_from(was, now).is_empty()
    }

    pub fn parts_moved_from(&self, was: &Thing, now: u64) -> Vec<Part> {
        let mut parts = Vec::new();
        if self.title != was.title {
            parts.push(Part::Title);
        }
        let came_to_its_next_date = match (&self.at, &was.at) {
            (Some(next), Some(last)) => next.repeats && last.repeats && last.is_before(now),
            _ => false,
        };
        let at_another_date = self.at != was.at && !came_to_its_next_date;
        if at_another_date {
            parts.push(Part::At);
        }
        if self.state != was.state {
            parts.push(Part::State);
        }
        parts
    }
}

impl Held {
    pub fn came_to(&self) -> Move {
        let Some(was) = &self.was else {
            return match self.was_there {
                true => Move::Found,
                false => Move::Came,
            };
        };
        match (was.over, self.thing.over) {
            (false, true) => Move::Ended,
            (true, false) => Move::Reopened,
            _ => Move::Changed,
        }
    }

    /// The move in words, without the title: whoever is told sees that beside them.
    pub fn told(&self, this_year: u16) -> String {
        let when = self.thing.at.as_ref().map(|at| at.said(this_year));
        let by = (!self.thing.who.is_empty()).then(|| format!("by {}", self.thing.who));
        match self.came_to() {
            Move::Came | Move::Found => {
                let known: Vec<String> = when.into_iter().chain(by).collect();
                let new = match known.is_empty() {
                    true => "New.".to_owned(),
                    false => format!("New: {}.", known.join(", ")),
                };
                match self.thing.over {
                    true => format!("{new} {}", self.ended()),
                    false => new,
                }
            }
            Move::Ended => self.ended(),
            Move::Reopened => "Open again.".to_owned(),
            Move::Changed => self.changes(this_year).join(" "),
        }
    }

    fn ended(&self) -> String {
        match self.thing.state_said().as_str() {
            "" => "Over.".to_owned(),
            state => format!("{state}."),
        }
    }

    fn changes(&self, this_year: u16) -> Vec<String> {
        let Some(was) = &self.was else {
            return Vec::new();
        };
        let changed = |part: Part| {
            let (now, before) = (self.thing.part(part, this_year), was.part(part, this_year));
            match (part, &self.thing.at, &was.at) {
                (Part::At, Some(now), Some(before)) => now.moved_from(before, this_year),
                _ => match (now.as_str(), before.as_str()) {
                    ("", _) => format!("{} is no longer said.", part.said()),
                    (now, "") => format!("{}: {now}.", part.said()),
                    (now, before) => format!("{}: {now}. It was {before}.", part.said()),
                },
            }
        };
        let moved = self.thing.parts_moved_from(was, self.time);
        moved.into_iter().map(changed).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::when::Clock;

    fn event(hour: u8, state: &str, over: bool) -> Thing {
        let clock = Clock {
            year: 2027,
            month: 1,
            day: 14,
            time: Some((hour, 0)),
        };
        Thing {
            id: "event_317870358@meetup.com".into(),
            title: "Open Day - Makers Night".into(),
            at: Some(When {
                clock: Some(clock),
                zone: "Pacific/Auckland".into(),
                ..When::default()
            }),
            state: state.into(),
            over,
            ..Thing::default()
        }
    }

    const NEW_YEAR: u64 = 1_798_761_600_000;
    const MID_JANUARY: u64 = 1_800_000_000_000;

    fn moved(was: Option<Thing>, thing: Thing) -> Held {
        Held {
            n: 1,
            step: 2,
            time: NEW_YEAR,
            thing,
            was,
            was_there: false,
        }
    }

    #[test]
    fn a_move_is_told_by_what_became_of_the_thing() {
        let was = event(18, "CONFIRMED", false);
        let came = moved(None, was.clone());
        assert_eq!(came.told(2027), "New: Thu 14 Jan, 18:00.");
        let over_as_it_came = moved(None, event(18, "CANCELLED", true));
        let told = over_as_it_came.told(2027);
        assert_eq!(told, "New: Thu 14 Jan, 18:00. Cancelled.");
        let later = moved(Some(was.clone()), event(19, "CONFIRMED", false));
        assert_eq!(later.came_to(), Move::Changed);
        assert_eq!(later.told(2027), "Thu 14 Jan, now 19:00. It was 18:00.");
        let cancelled = moved(Some(was.clone()), event(18, "CANCELLED", true));
        assert_eq!(cancelled.came_to(), Move::Ended);
        assert_eq!(cancelled.told(2027), "Cancelled.");
        let again = moved(Some(event(18, "CANCELLED", true)), was);
        assert_eq!(again.told(2027), "Open again.");
    }

    #[test]
    fn only_another_title_date_or_state_is_worth_telling() {
        let was = event(18, "", false);
        let touched = Thing {
            changed: Some(When::at(1_799_298_000_000)),
            words: "Bring a friend".into(),
            who: "Ada".into(),
            ..was.clone()
        };
        assert!(!touched.moved_from(&was, NEW_YEAR));
        assert!(event(19, "", false).moved_from(&was, NEW_YEAR));
        assert!(event(18, "", true).moved_from(&was, NEW_YEAR));
    }

    #[test]
    fn a_repeating_thing_moves_only_where_a_date_still_ahead_does() {
        let repeating = |hour| {
            let mut thing = event(hour, "", false);
            if let Some(at) = &mut thing.at {
                at.repeats = true;
            }
            thing
        };
        let (was, next) = (repeating(18), repeating(19));
        assert!(next.moved_from(&was, NEW_YEAR));
        assert!(!next.moved_from(&was, MID_JANUARY));
    }

    #[test]
    fn a_thing_is_kept_on_one_line_and_no_longer_than_it_needs() {
        let kept = Thing {
            title: format!("a\n  b {}", "x".repeat(300)),
            words: "one\ttwo".into(),
            ..Thing::default()
        }
        .kept();
        assert!(kept.title.starts_with("a b xxx"));
        assert_eq!(kept.title.chars().count(), 201);
        assert_eq!(kept.words, "one two");
        assert_eq!(kept.clone().kept(), kept);
    }

    #[test]
    fn a_link_that_no_browser_opens_is_left_out() {
        let linked = |link: &str| {
            let thing = Thing {
                link: link.into(),
                ..Thing::default()
            };
            thing.kept().link
        };
        assert_eq!(linked(" https://example.org/a "), "https://example.org/a");
        assert_eq!(linked("duck://example-1/@a/b/1"), "");
        assert_eq!(linked("javascript:alert(1)"), "");
    }
}
