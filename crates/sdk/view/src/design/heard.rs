//! What a screen says beside what it draws: a refusal and a count spoken as they come, the result
//! of an act no word on the screen tells, and a key read letter by letter.
use gpui::accesskit::Live;

use super::told::{Said, Told};
use crate::prelude::*;
use crate::{Div, Stateful};

pub fn alerted(line: Stateful<Div>) -> Stateful<Div> {
    line.role(Role::Alert).aria_live(Live::Assertive)
}

pub fn announced(line: Stateful<Div>) -> Stateful<Div> {
    line.role(Role::Status).aria_live(Live::Polite)
}

pub fn read_as(line: Stateful<Div>, words: impl Into<SharedString>) -> Stateful<Div> {
    let words = words.into();
    line.role(Role::Label)
        .aria_label(words.clone())
        .aria_value(words)
}

pub fn spelled(key: &str) -> String {
    let read = |run: &str| {
        let letters: Vec<String> = (run.chars())
            .filter(|letter| letter.is_alphanumeric())
            .map(String::from)
            .collect();
        let fours: Vec<String> = letters.chunks(4).map(|four| four.join(" ")).collect();
        fours.join(", ")
    };
    (key.split('…').map(read))
        .filter(|run| !run.is_empty())
        .reduce(|start, end| say!(start_then_ends_end, start, end))
        .unwrap_or_default()
}

/// The results of a person's acts that no word on the screen tells: a row that went, a picture that
/// changed, a sheet that closed. The view keeps one, says each result as it lands and puts
/// [`Results::told`] in its root in every render; [`Told`] speaks it once, the same words again too.
#[derive(Default)]
pub struct Results {
    times: u64,
    words: SharedString,
    told: Told,
}

impl Results {
    pub fn say(&mut self, words: impl Into<SharedString>) {
        self.times += 1;
        self.words = words.into();
    }

    pub fn told(&self, cx: &App) -> Stateful<Div> {
        self.told_in("results", cx)
    }

    pub fn told_in(&self, place: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
        let said = (self.times > 0).then(|| Said::polite(self.words.clone()).numbered(self.times));
        self.told.tells_wherever(place, said, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_read_in_letters_with_a_rest_after_four() {
        assert_eq!(spelled("4354 C7BD"), "4 3 5 4, C 7 B D");
        assert_eq!(spelled("9f3a1b…c21e"), "9 f 3 a, 1 b, then ends c 2 1 e");
        assert_eq!(spelled("B7K-2Q9"), "B 7 K 2, Q 9");
        assert_eq!(spelled(""), "");
    }
}
