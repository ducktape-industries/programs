//! An agent's last day under a hand the reader drags: the hours it moved in, and the work it had
//! moved by the time the hand stands at, newest first.
use std::collections::{BTreeMap, BTreeSet};

use view::TouchPhase;
use view::prelude::*;

use crate::Agents;
use crate::tokens::HOUR;
use crate::told::tell;
use crate::work::{self, About, DRAWN, Lead, MORE, Seat};

/// How far across the window what holds the hand is, while it holds it: past the track's ends too.
pub(crate) type Across = Pixels;

/// The time the reader holds the hand at on one agent's day. None stands at now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Hand {
    agent: u64,
    at: u64,
    rows: usize,
}

/// The hours of the last day the agent worked in, and the time that day begins.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Worked {
    from: u64,
    hours: BTreeSet<u64>,
}

/// The day on the track, which ends at now.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Day {
    worked: Worked,
    pub now: u64,
}

/// A part of a day, as shares of the whole.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Part {
    pub from: f32,
    pub to: f32,
}

/// One piece of work as the hand finds it: the conversation that moved it last and when.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Past {
    pub about: About,
    pub lead: Lead,
    pub moved: u64,
}

pub(crate) fn hour_before(time: u64) -> u64 {
    time.saturating_sub(1) / HOUR * HOUR
}

pub(crate) fn hour_after(time: u64) -> u64 {
    time / HOUR * HOUR + HOUR
}

impl Day {
    pub(crate) fn begins(&self) -> u64 {
        self.worked.from
    }

    fn within(&self, time: u64) -> u64 {
        time.min(self.now).max(self.begins())
    }

    fn long(&self) -> f64 {
        self.now.saturating_sub(self.begins()).max(1) as f64
    }

    pub(crate) fn share(&self, time: u64) -> f32 {
        ((self.within(time) - self.begins()) as f64 / self.long()) as f32
    }

    fn time_at(&self, share: f64) -> u64 {
        let into = share.clamp(0., 1.) * self.long();
        self.within(self.begins() + into.round() as u64)
    }

    pub(crate) fn parts(&self) -> Vec<Part> {
        let mut runs: Vec<(u64, u64)> = Vec::new();
        for hour in &self.worked.hours {
            match runs.last_mut().filter(|(_, ends)| ends == hour) {
                Some((_, ends)) => *ends = hour + HOUR,
                None => runs.push((*hour, hour + HOUR)),
            }
        }
        let part = |(from, to): (u64, u64)| Part {
            from: self.share(from),
            to: self.share(to),
        };
        let drawn = |part: &Part| part.to > part.from;
        runs.into_iter().map(part).filter(drawn).collect()
    }
}

fn past_of<'a>(seats: impl Iterator<Item = &'a Seat>, by: u64) -> Vec<Past> {
    let mut past: BTreeMap<About, Past> = BTreeMap::new();
    for seat in seats {
        let Some(moved) = seat.moved_by(by) else {
            continue;
        };
        let newer = past
            .get(&seat.about)
            .is_none_or(|held| (held.moved, held.lead.conversation) < (moved, seat.conversation));
        if newer {
            let (about, lead) = (seat.about.clone(), Lead::of(seat));
            past.insert(about.clone(), Past { about, lead, moved });
        }
    }
    let mut past: Vec<Past> = past.into_values().collect();
    past.sort_by_key(|past| std::cmp::Reverse((past.moved, past.lead.conversation)));
    past
}

impl work::State {
    fn seats_of_the_agent(&self) -> impl Iterator<Item = &Seat> {
        let agent = self.agent();
        let opened = self.opened.ready().into_iter();
        let seats = opened.flat_map(move |()| self.seats());
        seats.filter(move |seat| Some(seat.agent) == agent)
    }

    pub(crate) fn worked(&self) -> Option<Worked> {
        let (from, to) = self.span()?;
        let hours = self.seats_of_the_agent().flat_map(|seat| &seat.hours);
        let hours: BTreeSet<u64> = hours
            .copied()
            .filter(|at| (from..to).contains(at))
            .collect();
        (!hours.is_empty()).then_some(Worked { from, hours })
    }

    pub(crate) fn day(&self) -> Option<Day> {
        let (worked, now) = (self.shows.worked.clone()?, self.now);
        Some(Day { worked, now })
    }

    fn hand(&self) -> Option<Hand> {
        let agent = self.agent();
        self.hand.filter(|hand| Some(hand.agent) == agent)
    }

    pub(crate) fn hand_on(&self, day: &Day) -> u64 {
        day.within(self.held_at().unwrap_or(day.now))
    }

    pub(crate) fn held_at(&self) -> Option<u64> {
        Some(self.hand()?.at)
    }

    pub(crate) fn past(&self) -> Option<(Vec<Past>, bool)> {
        let hand = self.hand()?;
        let mut past = past_of(self.seats_of_the_agent(), hand.at);
        let more = past.len() > hand.rows;
        past.truncate(hand.rows);
        Some((past, more))
    }

    fn past_more(&mut self, cx: &mut Context<Self>) {
        if let Some(hand) = self.hand.as_mut() {
            hand.rows += MORE;
            self.asked_otherwise(cx);
        }
    }

    fn hand_stands(&self) -> Option<Across> {
        let (track, day) = (self.track?, self.day()?);
        Some(track.origin.x + track.size.width * day.share(self.hand_on(&day)))
    }

    fn hand_dragged(&mut self, by: Pixels, cx: &mut Context<Self>) {
        let Some(from) = self.dragged.or_else(|| self.hand_stands()) else {
            return;
        };
        self.dragged = Some(from + by);
        self.hand_put(from + by, cx);
    }

    /// A finger that pans over the day, wherever on it: sideways it takes the hand along, and one
    /// that goes up or down scrolls the page.
    fn finger_panned(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        let by = event.delta.pixel_delta(px(1.));
        let at = match event.touch_phase {
            TouchPhase::Started => Some(event.position.x + by.x),
            TouchPhase::Moved | TouchPhase::Ended => self.panned.map(|at| at + by.x),
            TouchPhase::Cancelled => None,
        };
        let at = at.filter(|_| by.y == px(0.));
        let goes_on = matches!(event.touch_phase, TouchPhase::Started | TouchPhase::Moved);
        self.panned = at.filter(|_| goes_on);
        if let Some(at) = at.filter(|_| by.x != px(0.)) {
            self.hand_put(at, cx);
        }
    }

    fn hand_put(&mut self, across: Across, cx: &mut Context<Self>) {
        let Some(track) = self.track else {
            return;
        };
        let into = f32::from(across - track.origin.x) / f32::from(track.size.width);
        self.move_hand(|day, _| day.time_at(into.into()), cx);
    }

    fn hand_stepped(&mut self, to: fn(u64) -> u64, cx: &mut Context<Self>) {
        self.move_hand(|day, at| day.within(to(at)), cx);
    }

    fn move_hand(&mut self, to: impl FnOnce(&Day, u64) -> u64, cx: &mut Context<Self>) {
        let (Some(agent), Some(day)) = (self.agent(), self.day()) else {
            return;
        };
        let at = to(&day, self.hand_on(&day));
        let rows = self.hand().map_or(DRAWN, |hand| hand.rows);
        self.hand = (at < day.now).then_some(Hand { agent, at, rows });
        self.asked_otherwise(cx);
    }
}

impl Agents {
    pub(crate) fn past_more(&mut self, cx: &mut Context<Self>) {
        tell(&self.work, cx, work::State::past_more);
    }

    pub(crate) fn hand_dragged(&mut self, by: Pixels, cx: &mut Context<Self>) {
        tell(&self.work, cx, |work, cx| work.hand_dragged(by, cx));
    }

    pub(crate) fn hand_let_go(&mut self, cx: &mut Context<Self>) {
        tell(&self.work, cx, |work, _| work.dragged = None);
    }

    pub(crate) fn finger_panned(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        tell(&self.work, cx, |work, cx| work.finger_panned(event, cx));
    }

    pub(crate) fn hand_put(&mut self, across: Across, cx: &mut Context<Self>) {
        tell(&self.work, cx, |work, cx| work.hand_put(across, cx));
    }

    pub(crate) fn hand_stepped(&mut self, to: fn(u64) -> u64, cx: &mut Context<Self>) {
        tell(&self.work, cx, |work, cx| work.hand_stepped(to, cx));
    }

    pub(crate) fn track_at(&mut self, bounds: Bounds<Pixels>, cx: &mut Context<Self>) {
        tell(&self.work, cx, |work, _| work.track = Some(bounds));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seat(conversation: u64, hours: &[u64]) -> Seat {
        Seat {
            conversation,
            agent: 1,
            place: None,
            about: About::Conversation(conversation),
            hours: hours.iter().map(|hour| hour * HOUR).collect(),
            open: None,
        }
    }

    #[test]
    fn work_stands_by_the_last_hour_it_moved_in_before_the_hand() {
        let seats = [seat(1, &[1, 5]), seat(2, &[3]), seat(3, &[6])];
        let by = |hour: u64| {
            let past = past_of(seats.iter(), hour * HOUR);
            let row = |past: &Past| (past.lead.conversation, past.moved / HOUR);
            past.iter().map(row).collect::<Vec<_>>()
        };
        assert_eq!(by(0), []);
        assert_eq!(by(4), [(2, 3), (1, 1)]);
        assert_eq!(by(5), [(1, 5), (2, 3)]);
    }

    #[test]
    fn hours_that_follow_one_another_are_one_part_of_the_day() {
        let day = day(&[1, 2, 3, 7, 9], 10 * HOUR);
        let part = |from, to| Part { from, to };
        let parts = [part(0.1, 0.4), part(0.7, 0.8), part(0.9, 1.)];
        assert_eq!(day.parts(), parts);
    }

    fn day(hours: &[u64], now: u64) -> Day {
        let hours = hours.iter().map(|hour| hour * HOUR).collect();
        let worked = Worked { from: 0, hours };
        Day { worked, now }
    }

    #[test]
    fn a_day_ends_at_now_and_so_does_the_hour_under_way() {
        let now = 9 * HOUR + HOUR / 12;
        let day = day(&[9], now);
        assert_eq!(day.parts()[0].to, 1.);
        assert_eq!(day.time_at(1.), now);
        assert_eq!(day.time_at(2.), now);
        assert!(day.time_at(0.999) < now);
        assert_eq!(day.time_at(-1.), 0);
    }

    #[test]
    fn a_step_from_now_lands_on_the_hour_and_each_one_after_it_on_the_next() {
        let now = 1_760_000_303_000;
        let mut at = now;
        for back in 0..24 {
            at = hour_before(at);
            assert_eq!(at, (now / HOUR - back) * HOUR);
        }
        assert_eq!(hour_after(at), at + HOUR);
        assert_eq!(hour_after(at + 1), at + HOUR);
    }
}
