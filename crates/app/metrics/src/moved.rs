//! What moved on each day: once a day is over, its values are laid beside the day before and the same day
//! a week before, one shelf in each run, over all shelves first to add up how much there was of each
//! figure and then again to keep what moved.
use ::program::{Error, ExecCtx, QueryCtx, invalid};
use abi::open::Open;
use store::{PageRequest, PageResponse};

use crate::shelf::{self, Over, PER_DAY, SWEPT_AT_ONCE, Shelves};
use crate::state::{
    ALONE, COMPARED, COMPARING, Comparing, Day, Keeps, MADE, MOVES, Place, ShelfId, Slot,
};
use crate::{
    Compared, DAY, MILLION, Moved, SLOWEST, Series, Work, at_percentile, figure_and_percentile,
    words, work,
};

const KEPT_FOR: Day = 8;
const WEEK: Day = 7;
const LEAST: u64 = MILLION / 100;

pub(crate) fn begin(ctx: &ExecCtx, now: Slot) -> Result<(), Error> {
    let first_of_the_day = now / PER_DAY * PER_DAY;
    let over = (now / PER_DAY).checked_sub(1);
    let Some(day) = over.filter(|_| now > first_of_the_day) else {
        return Ok(());
    };
    let is_done = COMPARED.get(ctx)?.is_some_and(|last| last >= day);
    let is_on = COMPARING.get(ctx)?.is_some_and(|on| on.day >= day);
    if is_done | is_on {
        return Ok(());
    }
    let comparing = Comparing {
        day,
        is_weighed: false,
        last: 0,
        wholes: Default::default(),
    };
    COMPARING.put(ctx, &comparing);
    work::go_on(ctx, Work::Compare);
    Ok(())
}

/// A day of one place beside the nearer of the days it is laid beside.
struct Beside {
    value: Over,
    day_before: Option<Over>,
    week_before: Option<Over>,
    nearer: Over,
}

impl Beside {
    fn of(
        shelves: &Shelves,
        shelf: ShelfId,
        place: usize,
        percentile: Option<u8>,
        day: Day,
    ) -> Result<Option<Beside>, Error> {
        let on = |back: Day| match day.checked_sub(back) {
            Some(day) => {
                let from = day * PER_DAY;
                let to = from + PER_DAY;
                match percentile {
                    None => shelves.over(shelf, place, from, to),
                    Some(percentile) => shelves.under(shelf, place, percentile, from, to),
                }
            }
            None => Ok(None),
        };
        let (day_before, week_before) = (on(1)?, on(WEEK)?);
        let Some(value) = on(0)? else {
            return Ok(None);
        };
        let far = |other: &Over| other.value.abs_diff(value.value);
        let nearer = [day_before, week_before]
            .into_iter()
            .flatten()
            .min_by_key(far);
        Ok(nearer.map(|nearer| Beside {
            value,
            day_before,
            week_before,
            nearer,
        }))
    }

    fn weight(&self, place: &Place) -> u128 {
        match place.keeps {
            Keeps::Mean => u128::from(self.value.of.min(self.nearer.of)),
            Keeps::Standing | Keeps::Growing => 1,
        }
    }

    fn whole(&self, place: &Place) -> u128 {
        u128::from(self.value.value.max(self.nearer.value)) * self.weight(place)
    }

    fn change(&self, place: &Place, whole: u128) -> u64 {
        let far = u128::from(self.value.value.abs_diff(self.nearer.value)) * self.weight(place);
        let part = far.saturating_mul(u128::from(MILLION)) / whole.max(1);
        u64::try_from(part).unwrap_or(u64::MAX)
    }
}

fn lay(ctx: &ExecCtx, comparing: &mut Comparing, shelf: ShelfId) -> Result<(), Error> {
    let Comparing {
        day,
        is_weighed,
        wholes,
        ..
    } = comparing;
    let shelves = Shelves::new(ctx);
    let places = shelves.places(shelf)?;
    let taken = places.iter().enumerate();
    let taken = taken.flat_map(|(at, place)| [(at, place, None), (at, place, Some(SLOWEST))]);
    for (number, (at, place, percentile)) in (0..).zip(taken) {
        let Some(beside) = Beside::of(&shelves, shelf, at, percentile, *day)? else {
            continue;
        };
        let figure = match percentile {
            None => place.figure.clone(),
            Some(percentile) => at_percentile(&place.figure, percentile),
        };
        if !*is_weighed {
            *wholes.entry(figure).or_default() += beside.whole(place);
            continue;
        }
        let whole = wholes.get(&figure).copied().unwrap_or(0);
        let change = beside.change(place, whole);
        if change < LEAST {
            continue;
        }
        let value = |over: Option<Over>| over.map(|over| over.value);
        let moved = Moved {
            series: Series {
                figure,
                thing: place.thing.clone(),
            },
            day: u64::from(*day) * DAY,
            value: beside.value.value,
            day_before: value(beside.day_before),
            week_before: value(beside.week_before),
            change,
        };
        let largest_first = u64::MAX - change;
        MOVES.put(ctx, &(*day, largest_first, shelf, number), &moved);
    }
    Ok(())
}

fn drop_the_old(ctx: &ExecCtx, day: Day) -> Result<bool, Error> {
    let oldest = (day + 1).saturating_sub(KEPT_FOR);
    let old = MOVES.below(&oldest).limit(SWEPT_AT_ONCE);
    let old = MOVES.scan(ctx, old)?;
    for (key, _) in &old {
        MOVES.remove(ctx, key);
    }
    Ok(old.len() as u64 == SWEPT_AT_ONCE)
}

pub(crate) fn compare(ctx: &ExecCtx) -> Result<(), Error> {
    let Some(mut comparing) = COMPARING.get(ctx)? else {
        return Ok(());
    };
    if drop_the_old(ctx, comparing.day)? {
        work::go_on(ctx, Work::Compare);
        return Ok(());
    }
    if let Some(shelf) = shelf::after(ctx, comparing.last)? {
        lay(ctx, &mut comparing, shelf)?;
    }
    step(ctx, comparing)
}

pub(crate) fn skip(ctx: &ExecCtx) -> Result<(), Error> {
    match COMPARING.get(ctx)? {
        Some(comparing) => step(ctx, comparing),
        None => Ok(()),
    }
}

fn step(ctx: &ExecCtx, comparing: Comparing) -> Result<(), Error> {
    let next = match shelf::after(ctx, comparing.last)? {
        Some(last) => Comparing { last, ..comparing },
        None if comparing.is_weighed => {
            if comparing.wholes.is_empty() {
                ALONE.put(ctx, &comparing.day);
            }
            COMPARED.put(ctx, &comparing.day);
            COMPARING.remove(ctx);
            return Ok(());
        }
        None => Comparing {
            is_weighed: true,
            last: 0,
            ..comparing
        },
    };
    COMPARING.put(ctx, &next);
    work::go_on(ctx, Work::Compare);
    Ok(())
}

pub(crate) fn compared(ctx: &QueryCtx) -> Result<Option<Compared>, Error> {
    let Some(day) = COMPARED.get(ctx)? else {
        return Ok(None);
    };
    Ok(Some(Compared {
        day: u64::from(day) * DAY,
        had_others: ALONE.get(ctx)? != Some(day),
    }))
}

fn is_there(ctx: &QueryCtx, moved: &Moved) -> bool {
    let (figure, _) = figure_and_percentile(&moved.series.figure);
    words::comes_by_itself(figure) | MADE.has(ctx, &figure.to_owned())
}

pub(crate) fn on(
    ctx: &QueryCtx,
    day: Option<u64>,
    page: &PageRequest,
) -> Result<PageResponse<Open<Moved>>, Error> {
    let last = COMPARED.get(ctx)?;
    let asked = day.map(|day| Day::try_from(day / DAY).unwrap_or(Day::MAX));
    if let (Some(asked), Some(last)) = (asked, last) {
        let is_kept = (asked <= last) & (asked.saturating_add(KEPT_FOR) > last);
        if !is_kept {
            return Err(invalid(format!(
                "what moved is kept for {KEPT_FOR} days of UTC, the last of them the one that began at {}",
                u64::from(last) * DAY
            )));
        }
    }
    let day = asked.or(last).unwrap_or(0);
    let moved = MOVES.range_of(ctx, &day, page)?;
    let moved = moved.filter_map(|(_, moved)| is_there(ctx, &moved).then_some(moved));
    Ok(moved.map(Open::from))
}
