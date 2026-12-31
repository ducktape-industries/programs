//! Where each thing stands on the days: a row of its own over them for what lasts whole days, and
//! side by side in the hours for what overlaps.
use crate::days::{At, Day, FULL, HOUR, Minute};
use crate::held::Thing;

/// The least a thing takes of an hour's height, so that its name can be read.
const LEAST: Minute = 30;

/// A thing in the hours of one day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct InHours {
    /// Its place among the items.
    pub(crate) at: usize,
    pub(crate) day: Day,
    pub(crate) from: Minute,
    pub(crate) to: Minute,
    /// Which of how many columns of its day it stands in.
    pub(crate) lane: usize,
    pub(crate) lanes: usize,
}

/// A thing over the days.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OverDays {
    pub(crate) at: usize,
    pub(crate) first: Day,
    pub(crate) last: Day,
    pub(crate) row: usize,
}

/// When a thing begins and ends, the end of whole days being the last of them.
pub(crate) fn span(item: &Thing) -> Option<(At, At)> {
    let (starts, ends) = match item {
        Thing::Event(shown) => (&shown.starts, &shown.ends),
        Thing::Listed(listed) => (&listed.starts, &listed.ends),
    };
    let starts = At::read(starts)?;
    Some((starts, At::read(ends).unwrap_or(starts)))
}

/// The days a thing touches. What ends as a day begins isn't on it any more.
pub(crate) fn touches(item: &Thing) -> Option<(Day, Day)> {
    let (starts, ends) = span(item)?;
    let ends_with_the_day_before = (ends.minute == Some(0)) & (ends.day > starts.day);
    Some((starts.day, ends.day - Day::from(ends_with_the_day_before)))
}

fn stands_over(item: &Thing) -> bool {
    span(item).is_some_and(|(starts, ends)| {
        let lasts = ends.count() - starts.count();
        starts.minute.is_none() | (lasts >= i64::from(FULL))
    })
}

/// The same room for a name under the hand and at rest, even in the last minute of a day.
pub(crate) fn in_day(day: Day, starts: At, ends: At) -> (Minute, Minute) {
    let midnight = i64::from(day) * i64::from(FULL);
    let from = (starts.count() - midnight).clamp(0, i64::from(FULL - LEAST)) as Minute;
    let to = (ends.count() - midnight).clamp(i64::from(from + LEAST), i64::from(FULL)) as Minute;
    (from, to)
}

pub(crate) fn in_hours(items: &[Thing], first: Day, last: Day) -> Vec<InHours> {
    let mut all: Vec<InHours> = Vec::new();
    for day in first..=last {
        let mut of_day: Vec<InHours> = Vec::new();
        for (at, item) in items.iter().enumerate() {
            let Some((starts, ends)) = span(item).filter(|_| !stands_over(item)) else {
                continue;
            };
            let is_here = touches(item).is_some_and(|(first, last)| (first..=last).contains(&day));
            if is_here {
                let (from, to) = in_day(day, starts, ends);
                of_day.push(InHours {
                    at,
                    day,
                    from,
                    to,
                    lane: 0,
                    lanes: 1,
                });
            }
        }
        side_by_side(&mut of_day);
        all.extend(of_day);
    }
    all
}

/// Puts what overlaps beside each other: each in the first column that is free by then, and all
/// that hang together as wide as the most of them stand at once.
fn side_by_side(of_day: &mut [InHours]) {
    of_day.sort_by_key(|one| (one.from, -one.to, one.at));
    let mut begins = 0;
    while begins < of_day.len() {
        let mut free: Vec<Minute> = Vec::new();
        let mut until = of_day[begins].to;
        let mut ends = begins;
        while ends < of_day.len() && (ends == begins || of_day[ends].from < until) {
            let one = &mut of_day[ends];
            let lane = free.iter().position(|free| *free <= one.from);
            let lane = lane.unwrap_or_else(|| {
                free.push(0);
                free.len() - 1
            });
            free[lane] = one.to;
            one.lane = lane;
            until = until.max(one.to);
            ends += 1;
        }
        for one in &mut of_day[begins..ends] {
            one.lanes = free.len();
        }
        begins = ends;
    }
}

pub(crate) fn over_days(items: &[Thing], first: Day, last: Day) -> Vec<OverDays> {
    let mut all: Vec<OverDays> = Vec::new();
    let over = items
        .iter()
        .enumerate()
        .filter(|(_, item)| stands_over(item));
    let mut over: Vec<(usize, Day, Day)> = over
        .filter_map(|(at, item)| {
            let (from, to) = touches(item)?;
            (from <= last && to >= first).then_some((at, from.max(first), to.min(last)))
        })
        .collect();
    // what lasts longest first, so that it runs along the top
    over.sort_by_key(|(at, from, to)| (*from, from - to, *at));
    let mut free: Vec<Day> = Vec::new();
    for (at, from, to) in over {
        let row = free.iter().position(|free| *free <= from);
        let row = row.unwrap_or_else(|| {
            free.push(first);
            free.len() - 1
        });
        free[row] = to + 1;
        all.push(OverDays {
            at,
            first: from,
            last: to,
            row,
        });
    }
    all
}

/// What stands on each of some days, in its order: whole days, then by the clock.
pub(crate) fn by_day(items: &[Thing], first: Day, last: Day) -> Vec<(Day, Vec<usize>)> {
    let days = (first..=last).map(|day| (day, Vec::new()));
    let mut days: Vec<(Day, Vec<(i64, usize)>)> = days.collect();
    for (at, item) in items.iter().enumerate() {
        let Some(((starts, _), (from, to))) = span(item).zip(touches(item)) else {
            continue;
        };
        let here = days.iter_mut().filter(|(day, _)| (from..=to).contains(day));
        for (day, here) in here {
            let whole = starts.minute.is_none() | (starts.day < *day);
            here.push((if whole { -1 } else { starts.count() }, at));
        }
    }
    let days = days.into_iter().map(|(day, mut here)| {
        here.sort_unstable();
        (day, here.into_iter().map(|(_, at)| at).collect())
    });
    days.collect()
}

/// The hour the days are opened at: an hour before the first thing that begins in them, and eight where
/// that is later or nothing is there. What goes on from the night before begins nowhere in them.
pub(crate) fn opens_at(items: &[Thing], placed: &[InHours]) -> Minute {
    let begins = |one: &&InHours| span(&items[one.at]).is_some_and(|(at, _)| at.day == one.day);
    let first = placed.iter().filter(begins).map(|one| one.from).min();
    let first = first.map_or(8 * HOUR, |first| first - HOUR);
    first.clamp(0, 8 * HOUR)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::made::{listed, shown};

    fn day(text: &str) -> Day {
        At::read(text).unwrap().day
    }

    #[test]
    fn what_overlaps_stands_side_by_side_and_the_rest_has_the_day_to_itself() {
        let items = [
            shown("Tasting", "2027-02-02 10:00", "2027-02-02 11:30"),
            shown("Call", "2027-02-02 11:00", "2027-02-02 12:00"),
            shown("Lunch", "2027-02-02 11:30", "2027-02-02 12:30"),
            shown("Pay", "2027-02-02 16:00", "2027-02-02 16:30"),
        ];
        let there = day("2027-02-02");
        let placed = in_hours(&items, there, there);
        let lanes: Vec<(usize, usize, usize)> = placed
            .iter()
            .map(|one| (one.at, one.lane, one.lanes))
            .collect();
        assert_eq!(lanes, [(0, 0, 2), (1, 1, 2), (2, 0, 2), (3, 0, 1)]);
    }

    #[test]
    fn what_goes_over_midnight_stands_in_both_days_and_what_takes_no_time_can_be_read() {
        let items = [
            shown("Night shift", "2027-02-02 22:00", "2027-02-03 06:00"),
            shown("Stock", "2027-02-02 23:50", "2027-02-02 23:50"),
            shown("Closing", "2027-02-01 20:00", "2027-02-02 00:00"),
        ];
        let placed = in_hours(&items, day("2027-02-02"), day("2027-02-03"));
        let told: Vec<(usize, Day, Minute, Minute)> = placed
            .iter()
            .map(|one| (one.at, one.day - day("2027-02-02"), one.from, one.to))
            .collect();
        assert_eq!(
            told,
            [(0, 0, 1320, 1440), (1, 0, 1410, 1440), (0, 1, 0, 360)]
        );
        let there = day("2027-02-03");
        assert_eq!(by_day(&items, there, there), [(there, vec![0])]);
    }

    #[test]
    fn whole_days_lie_over_the_days_they_last() {
        let items = [
            listed("Holidays", "Waitangi Day", "2027-02-06"),
            shown("Fair", "2027-02-04", "2027-02-08"),
            listed("Customers", "Corner Loaf", "2027-02-05"),
            shown("Weekly", "2027-02-05 10:00", "2027-02-05 11:00"),
        ];
        let over = over_days(&items, day("2027-02-01"), day("2027-02-07"));
        let told: Vec<(usize, Day, Day, usize)> = over
            .iter()
            .map(|one| {
                (
                    one.at,
                    one.first - day("2027-02-01"),
                    one.last - day("2027-02-01"),
                    one.row,
                )
            })
            .collect();
        assert_eq!(told, [(1, 3, 6, 0), (2, 4, 4, 1), (0, 5, 5, 1)]);
        let there = day("2027-02-05");
        assert_eq!(by_day(&items, there, there), [(there, vec![1, 2, 3])]);
    }

    #[test]
    fn the_hours_open_where_the_first_thing_begins() {
        let items = [
            shown("Night bake", "2027-02-01 22:00", "2027-02-02 02:00"),
            shown("Early", "2027-02-02 06:30", "2027-02-02 07:00"),
        ];
        let there = day("2027-02-02");
        assert_eq!(opens_at(&items, &in_hours(&items, there, there)), 330);
        assert_eq!(
            opens_at(&items[..1], &in_hours(&items[..1], there, there)),
            480
        );
        assert_eq!(opens_at(&[], &[]), 480);
    }
}
