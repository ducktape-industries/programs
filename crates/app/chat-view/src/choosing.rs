//! A choice of what to hear, from its press on: shown over what was read of it until a read that
//! began after it landed has answered, and gone at once if it was refused.
use std::collections::BTreeMap;

use crate::choices::Choice;

/// Whose hearing a press sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Whose {
    Reader,
    Agent(u64),
}

/// The choices one read answers, of the room it asks of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ReadOf {
    ReaderIn(String),
    AgentsIn(String),
}

impl ReadOf {
    fn holds(&self, (room, whose): &(String, Whose)) -> bool {
        match (self, whose) {
            (ReadOf::ReaderIn(of), Whose::Reader) | (ReadOf::AgentsIn(of), Whose::Agent(_)) => {
                of == room
            }
            (ReadOf::ReaderIn(_), Whose::Agent(_)) | (ReadOf::AgentsIn(_), Whose::Reader) => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Sent,
    Landed,
    Reading,
}

#[derive(Debug)]
struct Press {
    number: u64,
    choice: Choice,
    step: Step,
}

#[derive(Debug, Default)]
pub(crate) struct Choosing {
    newest: u64,
    presses: BTreeMap<(String, Whose), Press>,
}

impl Choosing {
    pub(crate) fn of(&self, room: &str, whose: Whose) -> Option<Choice> {
        let press = self.presses.get(&(room.to_owned(), whose))?;
        Some(press.choice)
    }

    /// The number the press is answered under, since a newer one may stand in its place by then.
    pub(crate) fn sends(&mut self, room: &str, whose: &[Whose], choice: Choice) -> u64 {
        self.newest += 1;
        for &whose in whose {
            let press = Press {
                number: self.newest,
                choice,
                step: Step::Sent,
            };
            self.presses.insert((room.to_owned(), whose), press);
        }
        self.newest
    }

    pub(crate) fn answered(&mut self, number: u64, landed: bool) {
        if !landed {
            self.presses.retain(|_, press| press.number != number);
            return;
        }
        let sent = self.presses.values_mut();
        for press in sent.filter(|press| press.number == number) {
            press.step = Step::Landed;
        }
    }

    pub(crate) fn awaits_a_read(&self, read: &ReadOf) -> bool {
        let mut presses = self.presses.iter();
        presses.any(|(of, press)| read.holds(of) & (press.step == Step::Landed))
    }

    pub(crate) fn begins_a_read(&mut self, read: &ReadOf) {
        for (of, press) in &mut self.presses {
            let is_shown_by_it = read.holds(of) & (press.step == Step::Landed);
            if is_shown_by_it {
                press.step = Step::Reading;
            }
        }
    }

    pub(crate) fn is_read(&mut self, read: &ReadOf) {
        self.presses
            .retain(|of, press| !read.holds(of) | (press.step != Step::Reading));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: &str = "general";

    fn mine(room: &str) -> ReadOf {
        ReadOf::ReaderIn(room.to_owned())
    }

    fn shown(choosing: &Choosing) -> Option<Choice> {
        choosing.of(ROOM, Whose::Reader)
    }

    #[test]
    fn a_choice_stays_until_a_read_that_began_after_it_landed_has_answered() {
        let mut choosing = Choosing::default();
        let press = choosing.sends(ROOM, &[Whose::Reader], Choice::Off);
        choosing.begins_a_read(&mine(ROOM));
        choosing.is_read(&mine(ROOM));
        assert_eq!(shown(&choosing), Some(Choice::Off), "not landed yet");
        choosing.begins_a_read(&mine(ROOM));
        choosing.answered(press, true);
        assert!(choosing.awaits_a_read(&mine(ROOM)));
        choosing.is_read(&mine(ROOM));
        assert_eq!(shown(&choosing), Some(Choice::Off), "read from before");
        choosing.begins_a_read(&mine(ROOM));
        assert!(!choosing.awaits_a_read(&mine(ROOM)));
        for of_another in [ReadOf::AgentsIn(ROOM.to_owned()), mine("design")] {
            choosing.is_read(&of_another);
        }
        assert_eq!(shown(&choosing), Some(Choice::Off), "another read");
        choosing.is_read(&mine(ROOM));
        assert_eq!(shown(&choosing), None);
    }

    #[test]
    fn an_older_presses_answer_leaves_a_newer_one_as_it_is() {
        for landed in [false, true] {
            let mut choosing = Choosing::default();
            let older = choosing.sends(ROOM, &[Whose::Agent(8), Whose::Reader], Choice::All);
            choosing.sends(ROOM, &[Whose::Reader], Choice::Off);
            choosing.answered(older, landed);
            assert_eq!(shown(&choosing), Some(Choice::Off));
            assert!(!choosing.awaits_a_read(&mine(ROOM)));
            let of_the_agent = choosing.of(ROOM, Whose::Agent(8));
            assert_eq!(of_the_agent, landed.then_some(Choice::All));
        }
    }
}
