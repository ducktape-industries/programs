//! The protocol rules a release's code needs and this network does not run yet: such a release waits for
//! them, and valset asks the validators' people to begin them (README, "Newer rules").
use ::program::schema::judge;
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, Reply as Wanted};
use release_protocol::What;
use validators_role::{Begin, Motion, PageRequest, VoteStands, WhichVotes, ask, in_force};

use crate::codes::Codes;
use crate::rules::own_account;
use crate::state::{ARRIVALS, ASKED_TO_BEGIN_FOR};
use crate::{Arrival, State};

/// Why `what` runs only once the validators begin newer rules.
pub(crate) fn waits_for_rules(
    codes: &Codes<'_>,
    what: &What,
) -> Result<Option<judge::Reason>, Error> {
    let What::Program { code, .. } = what else {
        return Ok(None);
    };
    let runs = codes.rules_in_force()?;
    Ok(match codes.since(code.blob) {
        Ok(since) => since.filter(|since| *since > runs).map(|since| {
            judge::Reason::says(format!(
                "This update needs protocol {since}. The workspace runs protocol {runs} and will check the update again when the servers start using the new rules."
            ))
        }),
        Err(why) => Some(judge::Reason::unchecked(why)),
    })
}

/// The newest rules that code which waits needs, and the arrival and the name it came as.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Needed {
    version: u64,
    arrival: u64,
    name: String,
}

pub(crate) fn newest_needed(codes: &Codes<'_>, waiting: &[&Arrival]) -> Option<Needed> {
    let needs = waiting.iter().filter_map(|arrived| {
        let What::Program { name, code, .. } = &arrived.released.what else {
            return None;
        };
        Some(Needed {
            version: codes.since(code.blob).ok()??,
            arrival: arrived.n,
            name: name.clone(),
        })
    });
    needs.max()
}

/// Has valset ask for the rules `needed`, unless people are asked for those or newer ones already. valset
/// keeps the ask until enough validators execute them, and only then reaches their people.
pub(crate) fn ask_to_begin(ctx: &ExecCtx, needed: Option<Needed>) -> Result<(), Error> {
    let Some(Needed {
        version,
        arrival,
        name,
    }) = needed
    else {
        return Ok(());
    };
    let decided = in_force(ctx, u64::MAX)?;
    let Some(previous) = decided.filter(|decided| decided.version < version) else {
        return Ok(());
    };
    if let Some((asked_for, by)) = asked_for(ctx)? {
        let is_releases_own = by == own_account(ctx)?;
        if is_releases_own && asked_for == version {
            ASKED_TO_BEGIN_FOR.put(ctx, &arrival);
        }
        let gave_way = is_releases_own && asked_for > version && !is_still_needed(ctx)?;
        if asked_for >= version && !gave_way {
            return Ok(());
        }
    }
    ASKED_TO_BEGIN_FOR.put(ctx, &arrival);
    let ask = validators_role::Op::Propose {
        motion: Motion::Begin(Begin { previous, version }),
        note: format!(
            "A new version of the program {name} came here and needs these rules. It waits until they begin, and so does each later update that needs them."
        ),
        from: None,
    };
    let valset = ctx.env().role(abi::role::VALIDATORS)?.clone();
    ctx.emit(valset, &ask, Wanted::Wanted);
    Ok(())
}

/// The newest rules people are asked for, by their version, and who asked.
fn asked_for(ctx: &QueryCtx) -> Result<Option<(u64, AccountNumber)>, Error> {
    let (_, open) = ctx.ask_role(ask::Votes {
        of: WhichVotes::Open,
        page: PageRequest::every(),
    })?;
    let asks = open.items.iter().filter_map(|vote| rules_of(vote.read()?));
    Ok(asks.max_by_key(|(version, _)| *version))
}

fn rules_of(vote: VoteStands) -> Option<(u64, AccountNumber)> {
    let version = match vote.motion?.read()? {
        Motion::Begin(begin) => begin.version,
        Motion::Upgrade(change) | Motion::UpgradeVouched(change) => change.next.version,
        _ => return None,
    };
    Some((version, vote.asked?.by))
}

/// Newer rules bring older ones along, so theirs is the only vote while the release they were asked for
/// waits.
fn is_still_needed(ctx: &QueryCtx) -> Result<bool, Error> {
    let Some(arrival) = ASKED_TO_BEGIN_FOR.get(ctx)? else {
        return Ok(false);
    };
    let waits = |arrived: Arrival| {
        matches!(
            arrived.state,
            State::Review { .. } | State::ReadyToSet | State::Held
        )
    };
    Ok(ARRIVALS.get(ctx, &arrival)?.is_some_and(waits))
}
