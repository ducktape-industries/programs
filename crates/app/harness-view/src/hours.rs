//! The hours a page's conversations ran, a column each: how many steps they took in it and who asked
//! something then. A hand that goes over them reads the page as it stood at the end of one.
use view::design::{Hand, HandOver};

use crate::spoken::Spoken;
use crate::steps::{BY_NOW, Steps};
use crate::tokens::HOUR;

pub(crate) const UNDER_HAND: &str = "conversation-hours-under-hand";
const FEW: usize = 6;
const MOST: u64 = 24;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Hours {
    pub from: u64,
    pub steps: Vec<u64>,
    pub asked_by: Vec<Option<u64>>,
    pub goes_on: bool,
}

pub(crate) fn hour_of(time: u64) -> u64 {
    time / HOUR * HOUR
}

fn begins(last: u64) -> impl Iterator<Item = u64> {
    (0..MOST)
        .rev()
        .map(move |ago| last.saturating_sub(ago * HOUR))
}

pub(crate) fn marks(last: u64) -> impl Iterator<Item = u64> {
    begins(last).map(|hour| hour.saturating_sub(1))
}

impl Hours {
    pub(crate) fn of<'a>(
        last: u64,
        goes_on: bool,
        steps: &[&Steps],
        asked: impl Iterator<Item = &'a Spoken> + Clone,
        people: impl Fn(u64) -> bool,
    ) -> Option<Hours> {
        let came_to = |time: u64| -> Option<u64> {
            let each = steps.iter().map(|steps| Some(steps.at(time)?.steps));
            each.sum()
        };
        let by: Option<Vec<u64>> = marks(last).chain([BY_NOW]).map(came_to).collect();
        let took: Vec<u64> = by?
            .windows(2)
            .map(|by| by[1].saturating_sub(by[0]))
            .collect();
        let first = took.iter().position(|steps| *steps > 0)?;
        let steps = took[first..].to_vec();
        if steps.len() <= FEW {
            return None;
        }
        let asked_by = begins(last).skip(first).map(|hour| {
            let mut then = asked.clone().filter(|said| hour_of(said.time()) == hour);
            then.find_map(|said| match said {
                Spoken::Asked(ask) => ask.by.filter(|by| people(*by)),
                Spoken::Posted(_) => None,
            })
        });
        Some(Hours {
            from: begins(last).nth(first)?,
            asked_by: asked_by.collect(),
            steps,
            goes_on,
        })
    }

    pub(crate) fn begins(&self, column: usize) -> u64 {
        self.from + column as u64 * HOUR
    }

    pub(crate) fn last(&self) -> usize {
        self.steps.len() - 1
    }

    fn column(&self, hour: u64) -> Option<usize> {
        let column = hour.checked_sub(self.from)? / HOUR;
        usize::try_from(column)
            .ok()
            .filter(|column| *column <= self.last())
    }
}

/// The hour a hand is over and the one it kept, by when that began.
#[derive(Default)]
pub(crate) struct Rewound {
    pub hand: HandOver,
    over: Option<usize>,
    kept: Option<u64>,
}

impl Rewound {
    pub(crate) fn read(&self, hours: &Hours) -> Option<usize> {
        let kept = self.kept.and_then(|hour| hours.column(hour));
        self.over.or(kept).filter(|column| *column < hours.last())
    }

    pub(crate) fn heard(&mut self, hand: Hand, hours: &Hours) -> bool {
        let before = self.read(hours);
        match hand {
            Hand::Over(over) => self.over = over,
            Hand::Settled(column) => self.kept = Some(hours.begins(column)),
            Hand::Pressed(column) => {
                let pressed = hours.begins(column);
                self.kept = (self.kept != Some(pressed)).then_some(pressed);
            }
        }
        self.read(hours) != before
    }

    pub(crate) fn let_go(&mut self) {
        self.hand.let_go();
        (self.over, self.kept) = (None, None);
    }
}

#[cfg(test)]
mod tests {
    use harness_contract::StepsBy;

    use super::*;

    const LAST: u64 = 400 * HOUR;

    fn ran(hours: &[(u64, u64)]) -> Steps {
        let mut steps = Steps::default();
        let by = |time: u64| {
            let past = hours.iter().filter(|(ago, _)| LAST - ago * HOUR < time);
            StepsBy {
                steps: past.map(|(_, taken)| taken).sum(),
                frame: 0,
            }
        };
        let marks: Vec<u64> = marks(LAST).collect();
        let past = marks.iter().map(|time| by(*time)).collect();
        steps.land(&marks, Ok(Some(past)));
        steps.now = Some(by(u64::MAX));
        steps
    }

    fn hours(ran: &[&Steps]) -> Option<Hours> {
        Hours::of(LAST, true, ran, [].iter(), |_| true)
    }

    #[test]
    fn hours_begin_where_the_work_did_and_stand_once_there_are_enough_of_them() {
        assert_eq!(hours(&[&ran(&[(5, 3), (0, 4)])]), None);
        let long = hours(&[&ran(&[(7, 3), (6, 2), (0, 4)])]).expect("hours");
        assert_eq!(long.from, LAST - 7 * HOUR);
        assert_eq!(long.steps, [3, 2, 0, 0, 0, 0, 0, 4]);
        let both = hours(&[&ran(&[(7, 3)]), &ran(&[(30, 9), (7, 1), (0, 2)])]);
        assert_eq!(both.expect("hours").steps, [4, 0, 0, 0, 0, 0, 0, 2]);
        assert_eq!(hours(&[&ran(&[(30, 9)])]), None, "before the day");
    }

    #[test]
    fn a_hand_reads_an_hour_and_the_last_one_is_the_page_as_it_stands() {
        let hours = hours(&[&ran(&[(7, 3)])]).expect("hours");
        let mut rewound = Rewound::default();
        assert!(rewound.heard(Hand::Over(Some(2)), &hours));
        assert!(rewound.heard(Hand::Over(None), &hours));
        assert!(rewound.heard(Hand::Settled(3), &hours));
        assert_eq!(rewound.read(&hours), Some(3));
        assert!(rewound.heard(Hand::Pressed(3), &hours));
        assert_eq!(rewound.read(&hours), None);
        assert!(!rewound.heard(Hand::Settled(7), &hours));
        assert_eq!(rewound.read(&hours), None);
    }
}
