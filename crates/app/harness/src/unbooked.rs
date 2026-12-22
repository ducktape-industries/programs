//! A wake or a report the scheduler refused, as it refuses one asked for at the kernel's nesting
//! cap: kept in the frame it was refused in, and booked by the next op harness runs.
use ::program::{Ctx, Error};
use identity_contract::AccountNumber;
use scheduler_contract::Schedule as _;
use store::Set;

use crate::resume::{book_report, booked, wake};

pub(crate) const WAKES: Set<u64> = Set::new("unbooked-wake/");
pub(crate) const REPORTS: Set<AccountNumber> = Set::new("unbooked-report/");

pub(crate) async fn woken(ctx: &Ctx, id: u64) {
    let next = ctx.env().height.saturating_add(1);
    let program = &ctx.env().program;
    if ctx.schedule(next, program, &wake(id)).await.is_err() {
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
    let one = REPORTS.prefix_of(&()).limit(1);
    for manager in REPORTS.scan(ctx, one)? {
        REPORTS.remove(ctx, &manager);
        book_report(ctx, manager).await;
    }
    Ok(())
}
