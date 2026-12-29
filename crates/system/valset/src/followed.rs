//! What waits for an epoch. A vote on a seat that would leave nobody outside able to follow the network from
//! this epoch's validators to the next ones (`valset_contract::follows`) is put off, and valset carries it
//! out itself as the next epoch opens (README, "Who can follow a change of validators").
use ::program::{Error, ExecCtx, QueryCtx, wrong_state};
use store::Map;
use valset_contract::{follows, validators_after};

use crate::rules::{self, Stood};
use crate::{Motion, Op, schedule};

/// The motions that have their votes and wait to be carried out, each with the block it is done from: the one
/// an epoch opens at, or the next (`waits_among_others`).
pub(crate) const PUT_OFF: Map<Vec<u8>, u64> = Map::new("put-off/");

/// The block the motion waits for, where the validators changed in this epoch already and could not be
/// followed with this change too. A `Together` never waits: one that takes out more computers than an epoch
/// can lose would wait for ever, so halo's op in it is refused as it is sent (`may_leave`).
pub(crate) fn waits_until(ctx: &QueryCtx, motion: &Motion) -> Result<Option<u64>, Error> {
    if matches!(motion, Motion::Together(_)) {
        return Ok(None);
    }
    let Some(Stood { validators, until }) = rules::stood(ctx)? else {
        return Ok(None);
    };
    let after = seats_after(ctx, motion)?;
    let waits = after.is_some_and(|after| !follows(&validators, &after));
    Ok(waits.then_some(until))
}

/// The block a motion waits for whose votes came to be enough as a validator left, and with it maybe those
/// of others. What goes to halo moves its seat only once halo took it, so each of those is done in a run of
/// its own from the next block on, where what became of the one before it is seen.
pub(crate) fn waits_among_others(ctx: &QueryCtx, motion: &Motion) -> Result<Option<u64>, Error> {
    let is_sent = matches!(motion, Motion::Role { .. });
    let goes_to_halo = is_sent && seats_after(ctx, motion)?.is_some();
    let next_block = goes_to_halo.then(|| ctx.env().height.saturating_add(1));
    Ok(waits_until(ctx, motion)?.or(next_block))
}

/// Who validates once the motion is carried out, where it moves a seat.
fn seats_after(ctx: &QueryCtx, motion: &Motion) -> Result<Option<Vec<Vec<u8>>>, Error> {
    let seated = rules::validators(ctx)?;
    let after = validators_after(&seated, motion);
    Ok((after.len() != seated.len()).then_some(after))
}

/// Refuses a validator that would leave as the op is sent: whoever hears that it is out turns it off, so
/// this is never put off for them.
pub(crate) fn may_leave(ctx: &QueryCtx, key: &[u8]) -> Result<(), Error> {
    let leaves = Motion::Remove { key: key.to_vec() };
    match waits_until(ctx, &leaves)? {
        Some(until) => Err(wrong_state(format!(
            "other validators changed a moment ago, and without this one too no phone and no linked network could follow the network any more: keep this computer on, and send this again from block {until} on"
        ))),
        None => Ok(()),
    }
}

pub(crate) fn put_off(ctx: &ExecCtx, motion: &Motion, until: u64) -> Result<(), Error> {
    let is_booked = PUT_OFF.all(ctx)?.iter().any(|(_, block)| *block == until);
    PUT_OFF.put(ctx, &abi::encode(motion), &until);
    match is_booked {
        true => Ok(()),
        false => schedule::book(ctx, until, &Op::EpochOpened),
    }
}

/// Takes the next motion whose epoch has opened off the list.
pub(crate) fn take_due(ctx: &ExecCtx) -> Result<Option<Motion>, Error> {
    let height = ctx.env().height;
    let mut put_off = PUT_OFF.all(ctx)?.into_iter();
    let Some((record, _)) = put_off.find(|(_, until)| *until <= height) else {
        return Ok(None);
    };
    PUT_OFF.remove(ctx, &record);
    rules::motion_of(&record).map(Some)
}
