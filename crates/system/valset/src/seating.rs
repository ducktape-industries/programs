//! What gives a computer a validator's seat beside the votes for it: its own word that it caught up with
//! the network, said once the seat was decided for it, and a limit on the memory of a run, without which
//! two validators can come to different results. The row that asks for the word is one the computer's
//! node reads as it is stored (`abi::protocol::Awaited`).
use ::program::{Error, ExecCtx, QueryCtx, wrong_state};
use valset_contract::candidates::{Candidates, LOSES_TWO_AND_SPARES_ONE};
use valset_contract::protocol::{AWAITED, Awaited};

use crate::rules::{self, MEMBERS, RUNS, VOTES, quorum, validators};
use crate::{Motion, Role, Seating, followed, ready, turns};

/// The computer a motion seats.
pub(crate) fn seats(motion: &Motion) -> Option<&Vec<u8>> {
    match motion {
        Motion::Promote { key } => Some(key),
        _ => None,
    }
}

fn promotion_of(key: &[u8]) -> Motion {
    Motion::Promote { key: key.to_vec() }
}

pub(crate) fn has_its_votes(ctx: &QueryCtx, motion: &Motion) -> Result<bool, Error> {
    let validators = validators(ctx)?;
    let mut voters = VOTES.get(ctx, &abi::encode(motion))?.unwrap_or_default();
    voters.retain(|voter| validators.contains(voter));
    Ok(voters.len() >= quorum(validators.len()))
}

/// Whether a seat is decided for the computer, so that its word alone is waited for.
pub(crate) fn is_decided(ctx: &QueryCtx, key: &[u8]) -> Result<bool, Error> {
    has_its_votes(ctx, &promotion_of(key))
}

/// What a motion waits for that has its votes, so that nobody is asked for one any more.
pub(crate) enum WaitsFor {
    /// The word of the computer it seats.
    ItsComputer,
    /// The block it is done from, the one an epoch opens at unless other votes go before it (`followed`).
    Epoch(u64),
}

pub(crate) fn waits_for(ctx: &QueryCtx, motion: &Motion) -> Result<Option<WaitsFor>, Error> {
    let epoch = followed::PUT_OFF.get(ctx, &abi::encode(motion))?;
    let its_computer = seats(motion).map(|_| WaitsFor::ItsComputer);
    let Some(waits_for) = epoch.map(WaitsFor::Epoch).or(its_computer) else {
        return Ok(None);
    };
    Ok(has_its_votes(ctx, motion)?.then_some(waits_for))
}

fn row(key: &[u8]) -> Option<[u8; 32]> {
    key.try_into().ok()
}

/// Asks the computer's node for its word, said from this block on. Nothing moves that block while a seat
/// is decided for the computer, so nobody can keep its answer from counting.
pub(crate) fn call(ctx: &ExecCtx, key: &[u8]) -> Result<(), Error> {
    if !is_decided(ctx, key)? {
        call_now(ctx, key);
    }
    Ok(())
}

pub(crate) fn call_now(ctx: &ExecCtx, key: &[u8]) {
    let since = ctx.env().height;
    if let Some(row) = row(key) {
        AWAITED.put(ctx, &row, &Awaited { since });
    }
}

/// Calls each computer whose votes are enough only now that fewer than `before` validators are left. The
/// votes of those that are gone still stand in the rows as it does.
pub(crate) fn call_where_votes_suffice_now(ctx: &ExecCtx, before: usize) -> Result<(), Error> {
    for (record, cast) in VOTES.all(ctx)? {
        let motion = rules::motion_of(&record)?;
        let was_decided = cast.len() >= quorum(before);
        if let Some(key) = seats(&motion).filter(|_| !was_decided)
            && is_decided(ctx, key)?
        {
            call_now(ctx, key);
        }
    }
    Ok(())
}

/// Once no vote stands for the motion, it waits no more: neither for its computer's word nor for an epoch.
pub(crate) fn let_go(ctx: &ExecCtx, motion: &Motion) {
    let record = abi::encode(motion);
    if VOTES.has(ctx, &record) {
        return;
    }
    followed::PUT_OFF.remove(ctx, &record);
    if let Some(row) = seats(motion).and_then(|key| row(key)) {
        AWAITED.remove(ctx, &row);
    }
}

fn awaited(ctx: &QueryCtx, key: &[u8]) -> Result<Option<u64>, Error> {
    let awaited = row(key).map_or(Ok(None), |row| AWAITED.get(ctx, &row))?;
    Ok(awaited.map(|awaited| awaited.since))
}

fn caught_up(ctx: &QueryCtx, key: &Vec<u8>) -> Result<Option<u64>, Error> {
    let told = RUNS.get(ctx, key)?.and_then(|told| told.read());
    Ok(told.and_then(|told| told.caught_up.0))
}

/// The motion whose seat the computer takes now that its node has said its word.
pub(crate) fn answered(ctx: &QueryCtx, key: &Vec<u8>) -> Result<Option<Motion>, Error> {
    let Some(since) = awaited(ctx, key)? else {
        return Ok(None);
    };
    let is_its_word = caught_up(ctx, key)?.is_some_and(|block| block >= since);
    let takes_it = is_its_word && is_decided(ctx, key)?;
    Ok(takes_it.then(|| promotion_of(key)))
}

/// Whether a computer can sit beside the validators there are.
pub(crate) fn fits(ctx: &QueryCtx, key: &Vec<u8>) -> Result<(), Error> {
    seats_anyone(ctx)?;
    if caught_up(ctx, key)?.is_none() {
        return Err(wrong_state(
            "this computer hasn't said yet that it follows this network: turn it on with the newest Ducktape first",
        ));
    }
    ready::to_change_a_seat(ctx, key, Some(Role::Validator))
}

fn seats_anyone(ctx: &QueryCtx) -> Result<(), Error> {
    if !turns::told_here(ctx)? {
        return Err(wrong_state(
            "no computer can say here that it follows this network, and a new validator has to: begin the network's newest rules first",
        ));
    }
    let limited = rules::spending(ctx)?.stands().is_some();
    if !limited {
        return Err(wrong_state(
            "no memory limit has been voted for this network, so two validators could come to different results: vote its work limits in Network settings first",
        ));
    }
    Ok(())
}

pub(crate) fn candidates(ctx: &QueryCtx) -> Result<Candidates, Error> {
    let members = rules::memberships(ctx)?.into_iter();
    let (validators, residents): (Vec<_>, Vec<_>) =
        members.partition(|member| member.role == Role::Validator);
    let validators: Vec<Vec<u8>> = validators.into_iter().map(|member| member.key).collect();
    let asked = ready::asks_of_a_newcomer(ctx, &validators)?;
    let mut caught_up = 0;
    for resident in &residents {
        let told = RUNS.get(ctx, &resident.key)?.and_then(|told| told.read());
        let told = told.filter(|told| told.caught_up.0.is_some());
        let could_sit = told.is_some_and(|told| asked.is_none_or(|asked| told.protocol >= asked));
        caught_up += u64::from(could_sit);
    }
    Ok(Candidates {
        enough: LOSES_TWO_AND_SPARES_ONE as u64,
        validators: validators.len() as u64,
        caught_up,
        refused: seats_anyone(ctx).err().map(|refused| refused.message),
    })
}

pub(crate) fn seating(ctx: &QueryCtx, key: &Vec<u8>) -> Result<Option<Seating>, Error> {
    let member = MEMBERS.get(ctx, key)?;
    let is_resident = member.is_some_and(|member| member.role == Role::Resident);
    if !is_resident {
        return Ok(None);
    }
    let refused = rules::fits_here(ctx, &promotion_of(key)).err();
    Ok(Some(Seating {
        refused: refused.map(|refused| refused.message),
        caught_up: caught_up(ctx, key)?,
        awaited: awaited(ctx, key)?,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Few;

    #[test]
    fn a_computer_that_is_on_never_leaves_a_network_short_of_a_signature() {
        for validators in 1..=1024 {
            assert!(quorum(validators + 1) <= quorum(validators) + 1);
        }
    }

    #[test]
    fn people_are_told_until_two_validators_can_be_lost_and_the_rest_go_on_with_one_away() {
        let all_have_to_sign = |validators| quorum(validators) == validators;
        for validators in 2..=1024 {
            let left = validators - 2;
            let is_enough = left > 1 && !all_have_to_sign(left);
            assert_eq!(Few::of(validators).is_none(), is_enough);
        }
        for few in (2..=5).filter_map(Few::of) {
            assert_eq!(few.spare == 0, all_have_to_sign(few.validators));
            assert!(all_have_to_sign(few.left()));
        }
        assert_eq!(Few::of(1), None);
    }

    #[test]
    fn a_node_finds_the_row_that_waits_for_its_word_under_its_key() {
        let mut key = [7; 32];
        key[3] = 0;
        assert_eq!(AWAITED.key(&key), abi::protocol::awaited_key(&key));
    }
}
