//! What an account asks to be alerted of beyond what a program alerts it of by itself: that program's
//! reasons, a row each, kept under the name it runs by and read, as it reports, under every name it had.
use std::collections::{BTreeMap, BTreeSet};

use ::program::{Error, ExecCtx, QueryCtx, invalid, not_found};

use crate::reader::Reader;
use crate::rules::{Kinds, begins, names_newest_first, unnamed};
use crate::state::ALERTS;
use crate::{AccountNumber, AlertOf, PageRequest, PageResponse, ProgramId, Reason, Strength};

pub(crate) type Strengths = BTreeMap<(AccountNumber, Reason), Strength>;

pub(crate) fn alert_me_of(
    ctx: &ExecCtx,
    program: &ProgramId,
    reasons: Vec<Reason>,
) -> Result<(), Error> {
    let account = ctx.sender_account()?;
    if reasons.iter().any(unnamed) {
        return Err(invalid(
            "a defined reason needs a name, like thread in {\"defined\": \"thread\"}",
        ));
    }
    let runs_as = ctx.runs_as(program)?;
    for name in names_newest_first(ctx, &runs_as)? {
        for kept in ALERTS.scan(ctx, ALERTS.prefix_of(&(account, name)))? {
            ALERTS.remove(ctx, &kept);
        }
    }
    if reasons.is_empty() {
        return Ok(());
    }
    if ctx.code_of(&runs_as)?.is_none() {
        return Err(not_found(format!(
            "no program runs as {program}: name one as the programs program lists it"
        )));
    }
    for reason in reasons {
        ALERTS.insert(ctx, &(account, runs_as.clone(), reason));
    }
    Ok(())
}

pub(crate) fn raise(
    ctx: &QueryCtx,
    program: &ProgramId,
    kinds: &Kinds,
    strengths: &mut Strengths,
) -> Result<(), Error> {
    let woken: BTreeSet<AccountNumber> = (strengths.iter())
        .filter(|(_, strength)| matches!(strength, Strength::Ring | Strength::Alert))
        .map(|((account, _), _)| *account)
        .collect();
    let names = names_newest_first(ctx, program)?;
    let asks = |account: AccountNumber, reason: &Reason| {
        let mut names = names.iter().cloned();
        names.any(|name| ALERTS.has(ctx, &(account, name, reason.clone())))
    };
    let begun = (strengths.keys())
        .filter(|told| kinds.get(told).is_some_and(begins))
        .filter(|(account, _)| !woken.contains(account))
        .filter(|(account, reason)| asks(*account, reason));
    let mut raised = BTreeMap::new();
    for (account, reason) in begun {
        raised.entry(*account).or_insert_with(|| reason.clone());
    }
    for ((account, reason), strength) in strengths {
        if let Some(raised) = raised.get(account) {
            *strength = match reason == raised {
                true => Strength::Alert,
                false => Strength::Quiet,
            };
        }
    }
    Ok(())
}

pub(crate) fn alerts(
    ctx: &QueryCtx,
    account: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<AlertOf>, Error> {
    Reader::asking(ctx)?.reads(account)?;
    ALERTS
        .range_of(ctx, &account, page)?
        .try_map(|(_, program, reason)| {
            Ok(AlertOf {
                program: ctx.runs_as(&program)?,
                reason,
            })
        })
}
