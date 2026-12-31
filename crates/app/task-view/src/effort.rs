//! How much there is to work out in a task, in words: as it stands, and beside it what was thought at first and the most
//! it ever was, each only where it says more. One that is over has nothing left, so it says what was thought.
use store::sizes::Size;
use task_contract::Sizing;

use crate::Word;

const APART: &str = " \u{b7} ";

pub(crate) fn said(sizing: &Sizing, status: Word) -> String {
    let Sizing {
        first, most, now, ..
    } = *sizing;
    let is_over = matches!(status, Word::Done | Word::Cancelled);
    let left = (!is_over).then(|| match now == first && now == most {
        true => word(now).to_owned(),
        false => say!(size_now, size = word(now)),
    });
    let says_first = is_over || now != first;
    let at_first = says_first.then(|| say!(size_at_first, size = word(first)));
    let is_past = is_over || most > now;
    let says_most = most > first && is_past;
    let at_most = says_most.then(|| say!(size_at_most, size = word(most)));
    let parts: Vec<String> = [left, at_first, at_most].into_iter().flatten().collect();
    parts.join(APART)
}

fn word(size: Size) -> &'static str {
    match size {
        Size::Small => say!(small),
        Size::Middle => say!(middle),
        Size::Large => say!(large),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Size::{Large, Middle, Small};

    fn told(first: Size, most: Size, now: Size, status: Word) -> String {
        let at = task_contract::Stamp {
            by: 21,
            time: 0,
            height: 0,
        };
        said(
            &Sizing {
                first,
                most,
                now,
                at,
            },
            status,
        )
    }

    #[test]
    fn a_size_is_told_with_what_was_thought_only_where_that_says_more() {
        for (sizing, status, says) in [
            ((Middle, Middle, Middle), Word::Active, "Middle"),
            (
                (Middle, Middle, Small),
                Word::Active,
                "Small now \u{b7} Middle at first",
            ),
            (
                (Small, Large, Large),
                Word::Waiting,
                "Large now \u{b7} Small at first",
            ),
            (
                (Middle, Large, Small),
                Word::Active,
                "Small now \u{b7} Middle at first \u{b7} Large at most",
            ),
            (
                (Middle, Large, Middle),
                Word::Active,
                "Middle now \u{b7} Large at most",
            ),
            ((Middle, Middle, Small), Word::Done, "Middle at first"),
            (
                (Small, Large, Small),
                Word::Done,
                "Small at first \u{b7} Large at most",
            ),
        ] {
            let (first, most, now) = sizing;
            assert_eq!(told(first, most, now, status), says);
        }
    }
}
