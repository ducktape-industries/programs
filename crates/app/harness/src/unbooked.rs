//! A wake or a report the scheduler refused, as it refuses one asked for at the kernel's nesting
//! cap, or a report made while its conversation goes on to a turn: kept in the frame it came up in,
//! and booked by the next op harness runs.
use ::program::{Ctx, Error};
use identity_contract::AccountNumber;
use store::Set;

use crate::OwnRun;
use crate::resume::{book_report, booked};

pub(crate) const WAKES: Set<u64> = Set::new("unbooked-wake/");
pub(crate) const REPORTS: Set<AccountNumber> = Set::new("unbooked-report/");

pub(crate) async fn woken(ctx: &Ctx, id: u64) {
    let wake = OwnRun::Wake { thread: id };
    if crate::own_runs::book_next(ctx, wake).await.is_err() {
        WAKES.insert(ctx, &id);
    }
}

pub(crate) async fn book(ctx: &Ctx) -> Result<(), Error> {
    let one = WAKES.prefix_of(&()).limit(1);
    for id in WAKES.scan(ctx, one)? {
        if booked(ctx, id).await.is_ok() {
            WAKES.remove(ctx, &id);
        }
    }
    crate::cut_off::unbooked(ctx).await?;
    let one = REPORTS.prefix_of(&()).limit(1);
    for manager in REPORTS.scan(ctx, one)? {
        REPORTS.remove(ctx, &manager);
        book_report(ctx, manager).await;
    }
    Ok(())
}
