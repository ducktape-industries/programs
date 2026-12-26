//! What was finished in the last day, an hour a column: the counts behind the columns, the hour a hand
//! is over or a press keeps, and the tasks finished then, read ahead so a hand that slides reads none.
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use view::design::{Further, Hand, HandOver};
use view::prelude::*;

use crate::Row;
use crate::list::List;
use crate::read::{read_finished, read_numbered};

const HOURS: usize = 24;
const HOUR: u64 = 3_600_000;
const FEW: usize = 6;
const MORE: usize = 20;
const NEWEST_READ_AHEAD: usize = 100;

fn begins_at(now: u64) -> u64 {
    let hour = now - now % HOUR;
    hour.saturating_sub(HOUR * (HOURS as u64 - 1))
}

/// The tasks as they were read, and which were asked for: one asked for and not among them is not the
/// reader's to read.
#[derive(PartialEq)]
struct Told {
    asked: BTreeSet<u32>,
    rows: HashMap<u32, Rc<Row>>,
}

#[derive(Default)]
pub(crate) struct Finished {
    from: u64,
    times: Reread<Vec<(u32, u64)>>,
    rows: Reread<Told>,
    asked: BTreeSet<u32>,
    over: Option<usize>,
    kept_began: Option<u64>,
    shown: usize,
    pub(crate) hand: HandOver,
}

impl Finished {
    pub(crate) fn failed(&self) -> Option<&Error> {
        self.times.failed().or(self.rows.failed())
    }

    pub(crate) fn is_being_read(&self) -> bool {
        self.times.is_loading() || self.rows.is_loading()
    }

    pub(crate) fn begins(&self, hour: usize) -> u64 {
        self.from + HOUR * hour as u64
    }

    fn hour_of(&self, time: u64) -> usize {
        let hour = time.saturating_sub(self.from) / HOUR;
        usize::try_from(hour).unwrap_or(HOURS).min(HOURS - 1)
    }

    fn times(&self) -> &[(u32, u64)] {
        self.times.ready().map_or(&[], Vec::as_slice)
    }

    pub(crate) fn count(&self) -> Option<usize> {
        self.times.ready().map(Vec::len)
    }

    pub(crate) fn columns(&self) -> [usize; HOURS] {
        let mut columns = [0; HOURS];
        for (_, time) in self.times() {
            columns[self.hour_of(*time)] += 1;
        }
        columns
    }

    pub(crate) fn told(&self) -> Option<usize> {
        let kept = self.kept_began.filter(|began| *began >= self.from);
        self.over.or_else(|| kept.map(|began| self.hour_of(began)))
    }

    fn listed(&self) -> Vec<(u32, u64)> {
        let told = self.told();
        let of_the_hour =
            |(_, time): &&(u32, u64)| told.is_none_or(|hour| self.hour_of(*time) == hour);
        self.times().iter().filter(of_the_hour).copied().collect()
    }

    fn room(&self) -> usize {
        self.shown.max(FEW)
    }

    /// What stands under the rows: more of them, or those that belong there and are being read or did
    /// not come.
    pub(crate) fn further(&self) -> Further<'_> {
        let Some(told) = self.rows.ready() else {
            return Further::Ended;
        };
        let listed = self.listed();
        let lacks_any =
            (listed.iter().take(self.room())).any(|(task, _)| !told.asked.contains(task));
        let refused = self.rows.refused().filter(|_| lacks_any);
        let is_reading = lacks_any && refused.is_none();
        let goes_on = lacks_any || listed.len() > self.room();
        Further::of(goes_on, is_reading, refused)
    }

    pub(crate) fn shown_rows(&self) -> Vec<(Rc<Row>, u64)> {
        let told = self.rows.ready();
        let shown = self.listed().into_iter().take(self.room());
        shown
            .filter_map(|(task, time)| Some((told?.rows.get(&task)?.clone(), time)))
            .collect()
    }

    fn wanted(&self) -> BTreeSet<u32> {
        let ahead = self.times().iter().take(NEWEST_READ_AHEAD).copied();
        let told = self.listed().into_iter().take(self.room());
        ahead.chain(told).map(|(task, _)| task).collect()
    }

    fn hears(&mut self, hand: Hand) {
        let stood = self.told();
        match hand {
            Hand::Over(at) => self.over = at,
            Hand::Settled(at) => {
                self.over = None;
                self.kept_began = Some(self.begins(at));
            }
            Hand::Pressed(at) => {
                let began = self.begins(at);
                self.kept_began = (self.kept_began != Some(began)).then_some(began);
            }
        }
        if self.told() != stood {
            self.shown = FEW;
        }
    }
}

impl List {
    pub(crate) fn reach_the_day(&mut self, cx: &mut Context<Self>) {
        let Some(now) = self.now else {
            return;
        };
        let from = begins_at(now);
        if self.finished.from != from {
            self.finished.from = from;
            self.read_the_day(cx);
            cx.notify();
        }
    }

    fn read_the_day(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |list| &mut list.finished.times,
            |list, reading| read_finished(reading.host(), list.finished.from),
            Self::read_the_day,
        );
    }

    fn read_the_finished(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |list| &mut list.finished.rows,
            |list, reading| {
                let asked = list.finished.asked.clone();
                let read = read_numbered(reading.host(), asked.iter().copied().collect());
                async move {
                    let rows = read.await?;
                    Ok(Told { asked, rows })
                }
            },
            Self::read_the_finished,
        );
    }

    pub(crate) fn read_the_day_again(&mut self, cx: &mut Context<Self>) {
        match self.finished.times.failed() {
            Some(_) => self.read_the_day(cx),
            None => self.read_the_finished(cx),
        }
    }

    pub(crate) fn settle_the_day(&mut self, cx: &mut Context<Self>) {
        let wanted = self.finished.wanted();
        if !wanted.is_subset(&self.finished.asked) {
            self.finished.asked = wanted;
            self.read_the_finished(cx);
        }
    }

    pub(crate) fn hand_on_the_day(&mut self, hand: Hand, cx: &mut Context<Self>) {
        self.finished.hears(hand);
        cx.notify();
    }

    pub(crate) fn more_finished(&mut self, cx: &mut Context<Self>) {
        if let Further::Refused(_) = self.finished.further() {
            return self.read_the_finished(cx);
        }
        self.finished.shown = self.finished.room() + MORE;
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOON: u64 = 1_798_200_000_000 / HOUR * HOUR;

    fn day(times: &[(u32, u64)]) -> Finished {
        Finished {
            from: begins_at(NOON + 60_000),
            times: Loadable::Ready(times.to_vec()).into(),
            ..Finished::default()
        }
    }

    #[test]
    fn the_last_column_is_the_hour_under_way_and_each_task_stands_in_the_hour_it_was_done() {
        let day = day(&[(3, NOON + 30_000), (2, NOON - 1), (1, NOON - 23 * HOUR)]);
        let columns = day.columns();
        assert_eq!((columns[23], columns[22], columns[0]), (1, 1, 1));
        assert_eq!(columns.iter().sum::<usize>(), 3);
        assert_eq!(day.begins(23), NOON);
    }

    #[test]
    fn a_hand_tells_its_hour_and_a_press_keeps_one_until_it_is_pressed_again() {
        let mut day = day(&[(3, NOON), (2, NOON - 1)]);
        assert_eq!(
            day.listed().len(),
            2,
            "the newest of the day before any hour"
        );
        day.hears(Hand::Over(Some(22)));
        assert_eq!(day.listed(), [(2, NOON - 1)]);
        day.hears(Hand::Over(None));
        assert_eq!(day.told(), None);
        day.hears(Hand::Settled(23));
        assert_eq!(day.listed(), [(3, NOON)]);
        day.hears(Hand::Pressed(23));
        assert_eq!(day.told(), None);
    }

    #[test]
    fn an_hour_kept_moves_with_the_day_and_is_let_go_once_it_is_past() {
        let mut day = day(&[]);
        day.hears(Hand::Settled(1));
        day.from += HOUR;
        assert_eq!(day.told(), Some(0));
        day.from += HOUR;
        assert_eq!(day.told(), None);
    }
}
