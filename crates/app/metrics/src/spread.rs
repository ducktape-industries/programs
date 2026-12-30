//! How what a mean is made of spreads: how many were how large, by the buckets of `abi::spread`, so that what
//! 95 of 100 stayed under shows beside the mean. Kept as a shelf's totals are: a row holds all there have been
//! until then at each place that tells one, so what came between any two times is one row less the other.
use std::collections::{BTreeMap, BTreeSet};

use ::program::{Error, ExecCtx, QueryCtx, Range};
use abi::spread::most_in;

use crate::packed::{put, take};
use crate::shelf::{EACH, NEWEST, Over, PER_DAY, PER_HOUR, thin};
use crate::state::{SAID_SPREADS, SPREADS, ShelfId, Slot};
use crate::{EVERY, SPREADS_HOURLY_FOR};

const HOURLY: Slot = (SPREADS_HOURLY_FOR / EVERY) as Slot;
const HUNDRED: u128 = 100;

/// Each bucket that holds any, with how many it holds.
pub(crate) type Buckets = BTreeMap<u16, u64>;

/// The buckets at each place of a shelf that has any.
pub(crate) type ByPlace = BTreeMap<usize, Buckets>;

pub(crate) fn held(buckets: &Buckets) -> u64 {
    let held = buckets.values();
    held.fold(0, |all, held| all.saturating_add(*held))
}

fn came(now: &Buckets, before: Option<&Buckets>) -> Buckets {
    let before = |bucket: &u16| before.and_then(|before| before.get(bucket)).copied();
    let came = now.iter().map(|(bucket, held)| {
        let more = held.saturating_sub(before(bucket).unwrap_or(0));
        (*bucket, more)
    });
    came.filter(|(_, more)| *more > 0).collect()
}

pub(crate) fn under(now: &Buckets, before: Option<&Buckets>, percentile: u8) -> Option<Over> {
    let came = came(now, before);
    let of = held(&came);
    let enough = (u128::from(of) * u128::from(percentile)).div_ceil(HUNDRED);
    let mut so_far = 0;
    let reaches = came.iter().find(|(_, more)| {
        so_far += u128::from(**more);
        so_far >= enough
    });
    reaches.map(|(bucket, _)| Over {
        value: most_in(*bucket),
        of,
    })
}

fn runs(buckets: &Buckets) -> Vec<(u16, Vec<u64>)> {
    let mut runs: Vec<(u16, Vec<u64>)> = Vec::new();
    let mut next = None;
    for (bucket, held) in buckets {
        match runs.last_mut() {
            Some((_, run)) if next == Some(*bucket) => run.push(*held),
            _ => runs.push((*bucket, vec![*held])),
        }
        next = bucket.checked_add(1);
    }
    runs
}

fn pack(places: &ByPlace) -> Vec<u8> {
    let mut out = Vec::new();
    for (place, buckets) in places {
        let runs = runs(buckets);
        put(&mut out, *place as u64);
        put(&mut out, runs.len() as u64);
        for (first, held) in runs {
            put(&mut out, u64::from(first));
            put(&mut out, held.len() as u64);
            held.into_iter().for_each(|held| put(&mut out, held));
        }
    }
    out
}

fn next_place(row: &mut &[u8], is_meant: impl Fn(usize) -> bool) -> Option<(usize, Buckets)> {
    let place = usize::try_from(take(row)?).ok()?;
    let is_meant = is_meant(place);
    let mut buckets = Buckets::new();
    for _ in 0..take(row)? {
        let first = u16::try_from(take(row)?).ok()?;
        for at in 0..take(row)? {
            let bucket = first.checked_add(u16::try_from(at).ok()?)?;
            let held = take(row)?;
            if is_meant {
                buckets.insert(bucket, held);
            }
        }
    }
    Some((place, buckets))
}

fn unpack(mut row: &[u8]) -> ByPlace {
    std::iter::from_fn(|| next_place(&mut row, |_| true)).collect()
}

pub(crate) fn at(mut row: &[u8], place: usize) -> Option<Buckets> {
    let mut places = std::iter::from_fn(|| next_place(&mut row, |at| at == place));
    places
        .find(|(at, _)| *at >= place)
        .and_then(|(at, buckets)| (at == place).then_some(buckets))
}

pub(crate) fn until(
    ctx: &QueryCtx,
    id: ShelfId,
    slot: Slot,
) -> Result<Option<(Slot, Vec<u8>)>, Error> {
    let end = SPREADS.key(&(id, slot.saturating_add(1)));
    let last = Range::new(SPREADS.key(&id), Some(end)).reverse().limit(1);
    let row = SPREADS.scan(ctx, last)?.pop();
    Ok(row.map(|((_, slot), row)| (slot, row)))
}

pub(crate) fn said_from_here(ctx: &QueryCtx, seat: &(ShelfId, Vec<u8>)) -> Result<ByPlace, Error> {
    let said = SAID_SPREADS.row_of(ctx, &ctx.env().program, seat)?;
    Ok(said.map(|said| unpack(&said)).unwrap_or_default())
}

/// What is told of a place: the buckets that changed since its teller said them last, and whether that teller had
/// counted none there before, so that all of them came since anything was told. Of a place it had counted some of
/// and never said how large, nobody knows how many of these are from before.
pub(crate) struct Told {
    pub(crate) buckets: Buckets,
    pub(crate) is_first: bool,
}

pub(crate) fn forget_said(ctx: &ExecCtx, seat: &(ShelfId, Vec<u8>)) {
    SAID_SPREADS.remove(ctx, seat);
}

pub(crate) fn keep(
    ctx: &ExecCtx,
    seat: &(ShelfId, Vec<u8>),
    slot: Slot,
    told: BTreeMap<usize, Told>,
    took_over: &BTreeSet<usize>,
) -> Result<(), Error> {
    let id = seat.0;
    let newest = until(ctx, id, NEWEST)?;
    let mut row = newest
        .as_ref()
        .map_or_else(ByPlace::new, |(_, row)| unpack(row));
    let held = row.len();
    row.retain(|place, _| !took_over.contains(place));
    let stands = told.is_empty() & (row.len() == held);
    if stands {
        return Ok(());
    }
    let said = SAID_SPREADS.get(ctx, seat)?;
    let mut said = said.map_or_else(ByPlace::new, |said| unpack(&said));
    said.retain(|place, _| !took_over.contains(place));
    for (place, Told { buckets, is_first }) in told {
        let before = said.remove(&place);
        let is_known = before.is_some() | is_first;
        let mut now = before.clone().unwrap_or_default();
        now.extend(buckets);
        let so_far = row.entry(place).or_default();
        if is_known {
            for (bucket, more) in came(&now, before.as_ref()) {
                let held = so_far.entry(bucket).or_default();
                *held = held.saturating_add(more);
            }
        }
        said.insert(place, now);
    }
    SPREADS.put(ctx, &(id, slot), &pack(&row));
    SAID_SPREADS.put(ctx, seat, &pack(&said));
    if let Some((before, _)) = newest {
        thin(ctx, SPREADS, id, before, slot, EACH, PER_HOUR)?;
        thin(ctx, SPREADS, id, before, slot, HOURLY, PER_DAY)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Buckets, ByPlace, Over, at, pack, under, unpack};

    fn buckets<const N: usize>(held: [(u16, u64); N]) -> Buckets {
        held.into_iter().collect()
    }

    #[test]
    fn a_row_reads_back_with_its_gaps() {
        let places: ByPlace = [
            (0, buckets([(80, 3), (81, 200), (82, 1), (184, 1)])),
            (3, Buckets::new()),
            (7, buckets([(0, 1), (512, u64::MAX)])),
        ]
        .into_iter()
        .collect();
        assert_eq!(unpack(&pack(&places)), places);
        assert_eq!(unpack(&[]), ByPlace::new());
        for place in 0..9 {
            assert_eq!(at(&pack(&places), place).as_ref(), places.get(&place));
        }
    }

    #[test]
    fn a_few_slow_ones_show_past_the_share_that_was_quick() {
        let before = buckets([(80, 1_000), (184, 40)]);
        let now = buckets([(80, 1_094), (88, 1), (184, 45)]);
        let past = |percentile| under(&now, Some(&before), percentile);
        let quick = Some(Over {
            value: 1_024,
            of: 100,
        });
        assert_eq!((past(50), past(94)), (quick, quick));
        assert_eq!(past(95).map(|under| under.value), Some(2_048));
        assert_eq!(past(96).map(|under| under.value), Some(8_388_608));
        assert_eq!(under(&now, Some(&now), 95), None);
        assert_eq!(under(&Buckets::new(), None, 95), None);
        let one = buckets([(80, 1)]);
        assert_eq!(under(&one, None, 1), under(&one, None, 99));
    }
}
