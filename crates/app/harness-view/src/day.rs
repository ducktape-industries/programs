//! An agent's last day: the model calls of each of its hours by what came of the work they were for,
//! the pieces of work that took the most, and the hand that reads one hour of it or keeps it. A hand
//! that goes over it and a call more draw it and the page that holds it, and nothing beside it there.
use std::cmp::Ordering;
use std::collections::BTreeSet;

use view::design::{Arrivals, Hand, HandOver};
use view::prelude::*;

use crate::Agents;
use crate::tokens::HOUR;
use crate::told::tell;
use crate::work::{self, About, DRAWN, Lead, Outcome, Seat, Stands};

pub(crate) const HOURS: usize = 24;

/// How many are of work that is finished by now, of work still open and of work that failed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Parts {
    pub finished: u64,
    pub open: u64,
    pub failed: u64,
}

impl Parts {
    fn add(&mut self, outcome: Outcome, many: u64) {
        let part = match outcome {
            Outcome::Finished => &mut self.finished,
            Outcome::Open => &mut self.open,
            Outcome::Failed => &mut self.failed,
        };
        *part += many;
    }

    pub(crate) fn all(&self) -> u64 {
        self.finished + self.open + self.failed
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Hour {
    pub calls: Parts,
    pub pieces: Parts,
}

/// The day of one agent, and the pieces of work that took the most of it or of the hour kept.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Day {
    pub agent: u64,
    pub from: u64,
    pub hours: [Hour; HOURS],
    pub pieces: Parts,
    /// The most calls one of the day's biggest pieces made in an hour.
    pub deepest: u64,
    pub kept: Option<usize>,
    pub rows: Vec<Row>,
}

impl Day {
    pub(crate) fn begins(&self, hour: usize) -> u64 {
        self.from + hour as u64 * HOUR
    }

    pub(crate) fn calls(&self) -> u64 {
        self.hours.iter().map(|hour| hour.calls.all()).sum()
    }

    /// The piece of work it is all of, where there is one.
    pub(crate) fn alone(&self) -> Option<&Row> {
        self.rows.first().filter(|_| self.pieces.all() == 1)
    }

    pub(crate) fn is_of_many(&self) -> bool {
        self.pieces.all() > 1
    }
}

/// A piece of the day's work and the calls it made in each hour.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Row {
    pub about: About,
    pub lead: Lead,
    pub stands: Stands,
    pub calls: [u64; HOURS],
    failed_in: Option<usize>,
}

impl Row {
    /// What came of it as one hour counts it: it failed in the hour it failed in, and in the others
    /// it is not finished.
    pub(crate) fn outcome_in(&self, hour: usize) -> Outcome {
        match self.stands.outcome() {
            Outcome::Failed if self.failed_in != Some(hour) => Outcome::Open,
            outcome => outcome,
        }
    }

    pub(crate) fn calls_in(&self, read: Option<usize>) -> u64 {
        read.map_or_else(|| self.calls.iter().sum(), |hour| self.calls[hour])
    }

    fn has_failed(&self, read: Option<usize>) -> bool {
        let outcome = read.map_or_else(|| self.stands.outcome(), |hour| self.outcome_in(hour));
        outcome == Outcome::Failed
    }

    fn is_in(&self, read: Option<usize>) -> bool {
        self.calls_in(read) > 0 || self.has_failed(read)
    }

    fn against(&self, other: &Row, read: Option<usize>) -> Ordering {
        let weight = |row: &Row| (row.has_failed(read), row.calls_in(read));
        let heavier_first = weight(other).cmp(&weight(self));
        heavier_first.then_with(|| self.about.cmp(&other.about))
    }
}

fn hour_of(from: u64, time: u64) -> Option<usize> {
    let hour = time.checked_sub(from)? / HOUR;
    usize::try_from(hour).ok().filter(|hour| *hour < HOURS)
}

fn ranked(pieces: &mut [Row], read: Option<usize>) {
    pieces.sort_by(|one, other| one.against(other, read));
}

impl Day {
    fn of(agent: u64, from: u64, kept: Option<u64>, mut pieces: Vec<Row>) -> Day {
        let kept = kept.and_then(|hour| hour_of(from, hour));
        let (mut hours, mut all) = ([Hour::default(); HOURS], Parts::default());
        for piece in &pieces {
            all.add(piece.stands.outcome(), 1);
            for (at, hour) in hours.iter_mut().enumerate() {
                if piece.is_in(Some(at)) {
                    let outcome = piece.outcome_in(at);
                    hour.pieces.add(outcome, 1);
                    hour.calls.add(outcome, piece.calls[at]);
                }
            }
        }
        ranked(&mut pieces, None);
        let biggest = pieces.iter().take(DRAWN).flat_map(|piece| piece.calls);
        let deepest = biggest.max().unwrap_or_default();
        if pieces.len() > 1 {
            pieces.retain(|piece| kept.is_none() || piece.is_in(kept));
            ranked(&mut pieces, kept);
            pieces.truncate(DRAWN);
        }
        Day {
            agent,
            from,
            hours,
            pieces: all,
            deepest,
            kept,
            rows: pieces,
        }
    }
}

impl work::State {
    pub(crate) fn day_of(&self, agent: u64, kept: Option<u64>) -> Option<Day> {
        let (from, _) = self.span()?;
        self.opened.ready()?;
        let its = |seat: &&Seat| seat.agent == agent;
        let abouts: BTreeSet<&About> = self.seats().filter(its).map(|seat| &seat.about).collect();
        let pieces = abouts.into_iter().filter_map(|about| {
            let seats: Vec<&Seat> = self.seats_at(about).filter(its).collect();
            self.piece(about, &seats, from)
        });
        Some(Day::of(agent, from, kept, pieces.collect()))
    }

    fn piece(&self, about: &About, seats: &[&Seat], from: u64) -> Option<Row> {
        let (lead, stands) = self.led(about, seats)?;
        let mut calls = [0; HOURS];
        for (hour, made) in seats.iter().flat_map(|seat| &seat.hours) {
            if let Some(hour) = hour_of(from, *hour) {
                calls[hour] += made;
            }
        }
        let failed_at = seats
            .iter()
            .filter_map(|seat| self.failed_at(seat.conversation));
        let row = Row {
            about: about.clone(),
            lead,
            stands,
            calls,
            failed_in: failed_at.max().and_then(|time| hour_of(from, time)),
        };
        let is_of_the_day = row.calls_in(None) > 0 || row.failed_in.is_some();
        is_of_the_day.then_some(row)
    }
}

/// The day that is drawn, the hour a hand is over and the one it kept, by when that began.
#[derive(Default)]
pub(crate) struct State {
    /// Whose hour is kept.
    agent: Option<u64>,
    pub day: Option<Day>,
    pub hand: HandOver,
    over: Option<usize>,
    kept: Option<u64>,
    pub came: Arrivals<String>,
}

impl State {
    /// The hour that is read: the one under the hand, else the one it kept.
    pub(crate) fn read(&self) -> Option<usize> {
        self.over.or(self.day.as_ref()?.kept)
    }

    pub(crate) fn rows(&self) -> impl Iterator<Item = &Row> {
        self.day.iter().flat_map(|day| &day.rows)
    }

    /// Goes to the page of this agent, or to one that shows no day. The hour stays kept over that one,
    /// so whoever opened a line of it comes back to it, until `forget`.
    pub(crate) fn turn_to(&mut self, agent: Option<u64>, cx: &mut Context<Self>) -> Option<u64> {
        let is_the_same = agent.is_some() && self.agent == agent;
        if is_the_same {
            return self.kept;
        }
        if agent.is_some() {
            (self.agent, self.kept) = (agent, None);
        }
        if self.day.take().is_some() {
            self.let_go(cx);
            cx.notify();
        }
        None
    }

    pub(crate) fn forget(&mut self) {
        self.kept = None;
    }

    pub(crate) fn let_go(&mut self, cx: &mut Context<Self>) {
        self.hand.let_go();
        if self.over.take().is_some() {
            cx.notify();
        }
    }

    pub(crate) fn counted(&mut self, day: Option<Day>, cx: &mut Context<Self>) -> bool {
        if self.day == day {
            return false;
        }
        let before = std::mem::replace(&mut self.day, day);
        cx.notify();
        let before = before.iter().flat_map(|day| &day.rows);
        let stood = before.map(|row| (&row.about, &row.lead, &row.stands));
        !stood.eq(self.rows().map(|row| (&row.about, &row.lead, &row.stands)))
    }

    fn keep(&mut self, hour: Option<usize>) -> bool {
        let Some(day) = &self.day else {
            return false;
        };
        let kept = hour.map(|hour| day.begins(hour));
        std::mem::replace(&mut self.kept, kept) != kept
    }

    fn heard(&mut self, hand: Hand, cx: &mut Context<Self>) -> bool {
        match hand {
            Hand::Over(over) => {
                if self.over != over {
                    self.over = over;
                    cx.notify();
                }
                false
            }
            Hand::Settled(hour) => self.keep(Some(hour)),
            Hand::Pressed(hour) => {
                let kept = self.day.as_ref().and_then(|day| day.kept);
                self.keep(Some(hour).filter(|hour| kept != Some(*hour)))
            }
        }
    }
}

impl Agents {
    pub(crate) fn hand_on_the_day(&mut self, hand: Hand, cx: &mut Context<Self>) {
        if tell(&self.day, cx, |day, cx| day.heard(hand, cx)) {
            tell(self.work_shown(), cx, work::State::recount);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::Range;

    const FROM: u64 = 400 * HOUR;

    fn piece(task: u64, stands: Stands, calls: &[(usize, u64)]) -> Row {
        let about = About::Conversation(task);
        let seat = Seat {
            conversation: task,
            agent: 1,
            place: None,
            link: None,
            about: about.clone(),
            hours: Default::default(),
            open: None,
        };
        let mut row = Row {
            lead: Lead::of(&seat),
            about,
            stands,
            calls: [0; HOURS],
            failed_in: None,
        };
        (calls.iter()).for_each(|(hour, calls)| row.calls[*hour] = *calls);
        row
    }

    fn failed(task: u64, hour: usize, calls: &[(usize, u64)]) -> Row {
        Row {
            failed_in: Some(hour),
            ..piece(task, Stands::Failing("No room".to_owned()), calls)
        }
    }

    fn day(kept: Option<usize>, pieces: Vec<Row>) -> Day {
        let kept = kept.map(|hour| FROM + hour as u64 * HOUR);
        Day::of(1, FROM, kept, pieces)
    }

    fn drawn(day: &Day) -> Vec<About> {
        day.rows.iter().map(|row| row.about.clone()).collect()
    }

    fn parts(finished: u64, open: u64, failed: u64) -> Parts {
        Parts {
            finished,
            open,
            failed,
        }
    }

    #[test]
    fn a_day_has_as_many_hours_as_its_reads_span() {
        assert_eq!(HOURS as u64, Range::Day.hours());
        assert_eq!(hour_of(FROM, FROM), Some(0));
        assert_eq!(hour_of(FROM, FROM + 24 * HOUR - 1), Some(23));
        assert_eq!(hour_of(FROM, FROM + 24 * HOUR), None);
        assert_eq!(hour_of(FROM, FROM - 1), None, "an hour that left the day");
    }

    #[test]
    fn an_hour_is_cut_by_what_came_of_its_work_by_now() {
        let day = day(
            None,
            vec![
                piece(1, Stands::Answered, &[(2, 30), (3, 5)]),
                piece(2, Stands::Working, &[(3, 10)]),
            ],
        );
        assert_eq!(day.hours[2].calls, parts(30, 0, 0));
        assert_eq!(day.hours[3].calls, parts(5, 10, 0));
        assert_eq!(day.hours[3].pieces, parts(1, 1, 0));
        assert_eq!(day.hours[4], Hour::default());
        assert_eq!((day.pieces, day.calls()), (parts(1, 1, 0), 45));
    }

    #[test]
    fn a_piece_that_failed_did_so_in_one_hour_and_is_open_in_the_others() {
        let day = day(None, vec![failed(1, 4, &[(2, 30), (4, 6)])]);
        assert_eq!(day.hours[2].calls, parts(0, 30, 0));
        assert_eq!(day.hours[4].calls, parts(0, 0, 6));
        assert_eq!(day.pieces, parts(0, 0, 1), "the whole day counts it so");
        let no_call_in_it = self::day(None, vec![failed(1, 5, &[(2, 30)])]);
        assert_eq!(no_call_in_it.hours[5].pieces, parts(0, 0, 1));
    }

    #[test]
    fn what_failed_is_listed_first_then_what_took_the_most_and_a_kept_hour_lists_its_own() {
        let pieces = || {
            vec![
                piece(1, Stands::Answered, &[(2, 90)]),
                piece(2, Stands::Answered, &[(2, 1), (6, 40)]),
                failed(3, 6, &[(2, 7), (6, 2)]),
            ]
        };
        let of = |tasks: &[u64]| -> Vec<About> {
            tasks
                .iter()
                .map(|task| About::Conversation(*task))
                .collect()
        };
        assert_eq!(drawn(&day(None, pieces())), of(&[3, 1, 2]));
        assert_eq!(drawn(&day(Some(2), pieces())), of(&[1, 3, 2]));
        assert_eq!(drawn(&day(Some(6), pieces())), of(&[3, 2]));
        assert_eq!(drawn(&day(Some(7), pieces())), of(&[]));
        assert_eq!(day(Some(6), pieces()).deepest, 90, "one hour is kept");
    }

    #[test]
    fn the_one_piece_of_a_day_is_named_in_every_hour_that_is_kept() {
        let alone = |kept| day(kept, vec![piece(1, Stands::Working, &[(2, 3)])]);
        assert!(alone(None).alone().is_some());
        assert!(alone(Some(9)).alone().is_some());
        let two = [1, 2].map(|task| piece(task, Stands::Working, &[(2, 3)]));
        assert!(day(None, two.into()).alone().is_none());
    }
}
