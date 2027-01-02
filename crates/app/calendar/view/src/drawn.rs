//! What each thing on the calendar shows of itself, whichever way the days are drawn: its name, the
//! line under it, what leads it, whose it is and its colour.
use abi::AccountNumber;
use calendar_contract::{Due, Event, Far, Listed, Shown, Stands, Step, There};
use store::standings::Stage;

use crate::Calendar;
use crate::days::At;
use crate::held::{Of, Thing, came, there};
use crate::laid::span;

/// What stands before a name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Lead {
    Nothing,
    /// Whose work it is.
    Face(AccountNumber),
    Icon(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tone {
    Plain,
    /// An agent does it, and hasn't yet.
    Works,
    /// An unfinished predecessor ends after this starts.
    Early,
    /// Nothing came of it, or its day is past and it isn't done.
    Late,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Drawn {
    pub(crate) of: Of,
    pub(crate) title: String,
    /// What there is to tell of it beside when it is.
    pub(crate) line: Option<String>,
    pub(crate) lead: Lead,
    /// The people in it, where more than the lead says who.
    pub(crate) who: Vec<AccountNumber>,
    pub(crate) tone: Tone,
    pub(crate) starts: At,
    pub(crate) ends: At,
    pub(crate) is_due: bool,
    /// It is past, or done, or called off: nothing is to be done about it any more.
    pub(crate) is_over: bool,
    pub(crate) is_off: bool,
    pub(crate) moves: bool,
}

/// How far a thing that is due is: over with its program's word, or not.
pub(crate) fn over(stage: &Stage) -> Option<&str> {
    match stage {
        Stage::Over { word, .. } => Some(word),
        _ => None,
    }
}

/// Whether only agents are in it, so that it is their work and nobody meets.
fn is_work(shown: &Shown, people: &[There]) -> bool {
    let is_everyone_here = shown.in_it as usize == people.len();
    is_everyone_here & !people.is_empty() & people.iter().all(|there| there.does.is_some())
}

pub(crate) fn is_web(text: &str) -> bool {
    text.starts_with("https://") || text.starts_with("http://")
}

/// A web address by its host.
pub(crate) fn host_of(address: &str) -> &str {
    let rest = address.split_once("://").map_or(address, |(_, rest)| rest);
    let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    host.strip_prefix("www.").unwrap_or(host)
}

impl Calendar {
    /// The links of what an event is about: what has to be done first, then those it holds, then its
    /// place. None of a private one that this device didn't open.
    pub(crate) fn links_of(&self, event: &Event) -> Vec<String> {
        let words = self.words(event).unwrap_or_default();
        calendar_contract::in_event(event.with.as_deref(), &words.links, &words.place)
            .into_iter()
            .map(str::to_owned)
            .collect()
    }

    pub(crate) fn drawn(&self, item: &Thing) -> Option<Drawn> {
        let (starts, ends) = span(item)?;
        Some(match item {
            Thing::Event(shown) => self.drawn_event(shown, starts, ends),
            Thing::Listed(listed) => self.drawn_listed(listed, starts, ends),
        })
    }

    fn drawn_event(&self, shown: &Shown, starts: At, ends: At) -> Drawn {
        let people = there(&shown.people);
        let due = shown.due.as_ref().and_then(|due| due.read());
        let is_work = is_work(shown, &people);
        let is_off = shown.stands != Stands::On;
        let is_past = shown.to <= self.now;
        let (tone, line) = match (&due, is_work) {
            (Some(due), _) => self.of_due(shown, due),
            (None, true) => self.of_work(&people, is_past),
            (None, false) => (Tone::Plain, None),
        };
        let is_done = due.as_ref().map(|due| {
            let stands = due.stands.read();
            stands.as_ref().is_some_and(|stands| over(stands).is_some())
        });
        let tone = match shown.is_early & !is_past & !is_done.unwrap_or(false) {
            true => Tone::Early,
            false => tone,
        };
        let line = match is_off {
            true => Some(say!(called_off).to_owned()),
            false => line.or_else(|| self.joined_line(shown)),
        };
        let lead = match (shown.is_private, &due, people.first()) {
            (true, ..) => Lead::Icon("lock".to_owned()),
            (_, Some(_), _) => Lead::Icon("flag".to_owned()),
            (_, None, Some(first)) if is_work => Lead::Face(first.account),
            _ => Lead::Nothing,
        };
        let is_theirs = !shown.is_private | self.is_in(shown);
        Drawn {
            of: Of::Event(shown.event, shown.time),
            title: self.called(shown),
            line,
            who: match is_work {
                true => people.iter().skip(1).map(|there| there.account).collect(),
                false => people.iter().map(|there| there.account).collect(),
            },
            lead,
            tone: if is_off { Tone::Plain } else { tone },
            starts,
            ends,
            is_due: due.is_some(),
            is_over: is_off | is_done.unwrap_or(is_past),
            is_off,
            moves: self.may_write() & !is_off & is_theirs,
        }
    }

    pub(crate) fn of_due(&self, shown: &Shown, due: &Due) -> (Tone, Option<String>) {
        let stands = due.stands.read();
        let word = stands.as_ref().and_then(over).map(str::to_owned);
        let told = due.with.as_ref().and_then(|with| self.told_of(with));
        let marked = due
            .marked
            .filter(|_| !due.by_the_thing)
            .map(|_| say!(done).to_owned());
        let tone = match word.is_none() & (shown.to <= self.now) & (shown.stands == Stands::On) {
            true => Tone::Late,
            false => Tone::Plain,
        };
        (
            tone,
            marked.or(told).or(word.filter(|word| !word.is_empty())),
        )
    }

    /// What came of the first agent's work that says something.
    fn of_work(&self, people: &[There], is_past: bool) -> (Tone, Option<String>) {
        let came = people.iter().find_map(came);
        let Some(came) = came else {
            let tone = if is_past { Tone::Plain } else { Tone::Works };
            return (tone, None);
        };
        match came.far {
            Far::Said => (Tone::Plain, came.said),
            Far::NotDone => {
                let why = came.why.filter(|why| !why.is_empty());
                (
                    Tone::Late,
                    Some(why.unwrap_or_else(|| say!(not_done).to_owned())),
                )
            }
            Far::Waits => {
                let until = came.booked_for.0.and_then(|at| {
                    let (day, minute) = self.clock_at(at)?;
                    Some(crate::words::waits_until(
                        day,
                        minute,
                        at / 1_000 % 60,
                        self.today,
                    ))
                });
                (
                    Tone::Works,
                    until.or(came.why).or_else(|| Some(say!(waits).to_owned())),
                )
            }
            _ => (Tone::Works, Some(say!(working).to_owned())),
        }
    }

    /// `After Landing page done`, or `For Landing page done` before it, where that other one is
    /// among what was read of these days and those beside them; else how much it holds.
    fn joined_line(&self, shown: &Shown) -> Option<String> {
        if shown.is_early {
            return Some(say!(it_comes_too_early).to_owned());
        }
        let events = || {
            self.held.items().iter().filter_map(|item| match item {
                Thing::Event(shown) => Some(shown),
                _ => None,
            })
        };
        if let Some(before) = events().find(|other| shown.after.contains(&other.event)) {
            return Some(say!(comes_after, name = self.called(before)));
        }
        if let Some(later) = events().find(|other| other.after.contains(&shown.event)) {
            return Some(say!(comes_before, name = self.called(later)));
        }
        (shown.holds > 0).then(|| say!(things_in_it, things = u64::from(shown.holds)))
    }

    fn drawn_listed(&self, listed: &Listed, starts: At, ends: At) -> Drawn {
        let stage = listed.due.as_ref().and_then(|due| due.read());
        let word = stage.as_ref().and_then(over).map(str::to_owned);
        let is_past = listed.to <= self.now;
        let agents = listed.whose.iter().all(|one| self.everybody.is_agent(*one));
        let is_work = agents & !listed.whose.is_empty();
        let tone = match (&stage, &word) {
            (Some(_), None) if is_past => Tone::Late,
            (None, _) if is_work & !is_past => Tone::Works,
            _ => Tone::Plain,
        };
        let lead = match listed.whose.first() {
            Some(one) => Lead::Face(*one),
            None => Lead::Icon(self.icon_of(&listed.list)),
        };
        let line = listed
            .unread
            .is_some()
            .then(|| say!(repeats_unread).to_owned());
        Drawn {
            of: Of::Listed(listed.address.clone(), listed.starts.clone()),
            title: listed.title.clone(),
            line: line
                .or(word.clone())
                .or_else(|| self.list_name(&listed.list)),
            lead,
            who: Vec::new(),
            tone,
            starts,
            ends,
            is_due: stage.is_some(),
            is_over: word.is_some() | is_past,
            is_off: false,
            moves: listed.moves & self.may_write(),
        }
    }

    pub(crate) fn list_name(&self, address: &str) -> Option<String> {
        let list = self.lists().iter().find(|list| list.address == address)?;
        Some(list.name.clone()).filter(|name| !name.is_empty())
    }

    /// The icon of the app that opens an address.
    pub(crate) fn icon_of(&self, address: &str) -> String {
        let link = self.link_of(address);
        let icon = link.as_ref().and_then(|link| self.labels.icon(link));
        named_icon(icon)
    }

    /// The icon and the name of a link, wherever it leads.
    pub(crate) fn shows_link(&self, link: &str) -> (String, String) {
        match is_web(link) {
            true => ("link".to_owned(), host_of(link).to_owned()),
            false => (named_icon(self.labels.icon(link)), self.labels.shown(link)),
        }
    }

    /// What its own program tells of a thing in a few words: who has it and how far it is.
    pub(crate) fn told_of(&self, link: &str) -> Option<String> {
        let words = &self.glances.answer(link)?.words;
        (!words.is_empty()).then(|| words.clone())
    }
}

/// An app's icon, `icons/table.svg`, by the name it is drawn by.
fn named_icon(icon: Option<&str>) -> String {
    let name = icon.map(|icon| icon.trim_start_matches("icons/").trim_end_matches(".svg"));
    name.unwrap_or("link").to_owned()
}

/// How an event beside the open one stands, as its row says it.
pub(crate) fn is_done(step: &Step) -> bool {
    let due = step.due.as_ref().and_then(|due| due.read());
    let stands = due.and_then(|due| due.stands.read());
    stands.as_ref().is_some_and(|stands| over(stands).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_web_address_is_called_by_its_host() {
        for (address, host) in [
            ("https://www.figma.com/file/7?x=1", "figma.com"),
            ("http://example.org", "example.org"),
            ("https://example.org#a", "example.org"),
        ] {
            assert_eq!(host_of(address), host);
        }
        assert!(is_web("https://example.org") && !is_web("duck://example/a"));
    }

    #[test]
    fn an_apps_icon_is_drawn_by_its_name() {
        assert_eq!(named_icon(Some("icons/table.svg")), "table");
        assert_eq!(named_icon(None), "link");
    }
}
