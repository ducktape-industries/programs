//! What phones are woken for, read by the program that wakes them: the rings and the alerts among all that
//! anybody was told, and what took one of them back.
use ::program::{Error, QueryCtx, Range, unauthorized};
use abi::open::Open;
use notifications_trait::{Carried, ToCarry};

use crate::reader::is_the_carrier;
use crate::rules::head;
use crate::state::{CHANGES, ENDS, NOTICES};
use crate::words::WALKED;
use crate::{Change, Kind, Strength};

pub(crate) fn to_carry(ctx: &QueryCtx, after: u64, limit: u64) -> Result<ToCarry, Error> {
    if !is_the_carrier(ctx) {
        return Err(unauthorized(
            "which notices wake phones is read by the program at the push role alone: what an account was told, that account reads by Told",
        ));
    }
    let mut page = ToCarry {
        items: Vec::new(),
        through: after,
        newest: head(ctx)?,
    };
    if limit == 0 {
        return Ok(page);
    }
    let next = Range::prefix(CHANGES.prefix())
        .after(CHANGES.key(&after))
        .limit(limit.min(WALKED));
    for (number, change) in CHANGES.scan(ctx, next)? {
        page.items.extend(carried(ctx, change)?.map(Open::from));
        page.through = number;
    }
    Ok(page)
}

fn carried(ctx: &QueryCtx, change: Change) -> Result<Option<Carried>, Error> {
    let number = change.seq;
    let strength = match NOTICES.get(ctx, &(change.recipient, number))? {
        Some(strength @ (Strength::Ring | Strength::Alert)) => strength,
        Some(Strength::Present | Strength::Quiet) | None => return Ok(None),
    };
    let ends = ENDS.get(ctx, &number)?;
    let takes_back = matches!(change.kind, Kind::Withdrawn | Kind::TransferredOut { .. });
    let ends_nothing = takes_back && ends.is_none();
    Ok((!ends_nothing).then_some(Carried {
        number,
        account: change.recipient,
        strength,
        ends,
        actor: change.actor,
        height: change.height,
    }))
}
