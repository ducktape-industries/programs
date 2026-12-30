//! The protocol rules a release's code needs and this network does not run yet: such a release waits for
//! them, and valset asks the validators' people to begin them (README, "Newer rules").
use ::program::schema::judge;
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, Reply as Wanted};
use release_protocol::What;
use valset_contract::ask::{ProtocolAt, RulesAsked};
use valset_contract::{Begin, Motion};

use crate::codes::Codes;
use crate::rules::{in_force, of_valset, own_account};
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
    let runs = in_force(codes.ctx)?.map_or(abi::began::FIRST, |now| now.version);
    Ok(match codes.since(code.blob) {
        Ok(since) => since.filter(|since| *since > runs).map(|since| {
            judge::Reason::says(format!(
                "It needs newer rules than this network runs: protocol {since}, where {runs} is in force. It is judged again as the validators begin them."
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
    let decided = of_valset(ctx, ProtocolAt { height: u64::MAX })?;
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
    let ask = valset_contract::Op::Ask {
        motion: Motion::Begin(Begin { previous, version }),
        note: format!(
            "A new version of the program {name} came here and needs these rules. It waits until they begin, and so does each later update that needs them."
        ),
    };
    let valset = ctx.env().role(abi::role::VALIDATORS)?.clone();
    ctx.emit(valset, &ask, Wanted::Wanted);
    Ok(())
}

/// The version of the rules people are asked for, and who asked.
fn asked_for(ctx: &QueryCtx) -> Result<Option<(u64, AccountNumber)>, Error> {
    let Some(asked) = of_valset(ctx, RulesAsked)?.and_then(|asked| asked.read()) else {
        return Ok(None);
    };
    let version = match asked.motion.read() {
        Some(Motion::Begin(begin)) => begin.version,
        Some(Motion::Upgrade(change) | Motion::UpgradeVouched(change)) => change.next.version,
        _ => return Ok(None),
    };
    Ok(Some((version, asked.by)))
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
