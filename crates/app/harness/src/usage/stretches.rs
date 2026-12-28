//! Hours told a stretch of `step` at a time, as `UsageStats` with a step and `UsageStretches` answer
//! them: a page holds whole stretches, as many as its limit says or as it can pay for.
use program::{Error, invalid};
use store::{Budget, Listing, PageResponse};

use super::stats::HOUR;

const FUEL_OF_A_STRETCH: u64 = 400_000;

pub(super) fn whole_hours(from: u64, to: u64) -> (u64, u64) {
    (from / HOUR * HOUR, to.div_ceil(HOUR).saturating_mul(HOUR))
}

pub(super) fn paged<T>(
    listing: &Listing,
    (first, end): (u64, u64),
    step: u64,
    mut rows_of: impl FnMut((u64, u64), &mut Budget) -> Result<Vec<T>, Error>,
) -> Result<PageResponse<T>, Error> {
    let is_whole_hours = step >= HOUR && step.is_multiple_of(HOUR);
    if !is_whole_hours {
        return Err(invalid("a step is a whole number of hours"));
    }
    let stretches = (end - first).div_ceil(step);
    let start = listing.offset()? as u64;
    if start > stretches {
        return Err(invalid("cursor past the end of this listing"));
    }
    let asked_to = start.saturating_add(listing.limit()).min(stretches);
    let mut stop = start;
    let mut budget = Budget::of_a_page();
    let mut rows = Vec::new();
    for stretch in start..asked_to {
        if budget.is_spent() {
            break;
        }
        budget.spend(FUEL_OF_A_STRETCH);
        stop = stretch + 1;
        let from = first.saturating_add(stretch.saturating_mul(step));
        let to = from.saturating_add(step).min(end);
        rows.extend(rows_of((from, to), &mut budget)?);
    }
    let next = (stop < stretches).then(|| stop.to_be_bytes().to_vec());
    Ok(listing.page(rows, next))
}
