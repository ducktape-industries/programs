//! How often one program rings one account: as often as people call each other, and no more, so that a
//! program that rings on and on, by a mistake or on purpose, wakes nobody's phone all day.
use ::program::{Error, ExecCtx};

use crate::state::RANG;
use crate::{AccountNumber, ProgramId, Strength};

/// A ring every three minutes, which nobody calling somebody comes to.
pub(crate) const RINGS: usize = 20;
pub(crate) const WITHIN: u64 = 60 * 60 * 1000;

/// The strength a notice joins the account's at: the one it was told with, but `Quiet` for a ring past
/// the last [`RINGS`] of that program [`WITHIN`] one stretch.
pub(crate) fn told(
    ctx: &ExecCtx,
    program: &ProgramId,
    account: AccountNumber,
    strength: Strength,
) -> Result<Strength, Error> {
    if strength != Strength::Ring {
        return Ok(strength);
    }
    let key = (account, program.clone());
    let now = ctx.env().time;
    let mut rang = RANG.get(ctx, &key)?.unwrap_or_default();
    rang.retain(|rang| now.saturating_sub(*rang) < WITHIN);
    if rang.len() >= RINGS {
        return Ok(Strength::Quiet);
    }
    rang.push(now);
    RANG.put(ctx, &key, &rang);
    Ok(strength)
}
