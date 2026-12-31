//! What an account asks for beside what a program tells it by itself: to be alerted of more of that
//! program's reasons, or to have it keep quiet, each kept under the name the program runs by and read
//! under every name it had. Which programs ever told anybody aloud is noted here as they do.
use std::collections::{BTreeMap, BTreeSet};

use ::program::{Error, ExecCtx, QueryCtx, invalid, not_found};
use abi::open::Open;

use crate::reader::Reader;
use crate::rules::{Kinds, begins, names_newest_first, unnamed};
use crate::state::{ALERTS, CHANGES, HasRung, LOUD, NOTICES, QUIETED};
use crate::{
    AccountNumber, AlertOf, PageRequest, PageResponse, ProgramId, Reason, Strength, Teller,
};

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
    runs(ctx, program, &runs_as)?;
    for reason in reasons {
        ALERTS.insert(ctx, &(account, runs_as.clone(), reason));
    }
    Ok(())
}

pub(crate) fn keep_quiet(ctx: &ExecCtx, program: &ProgramId, quiet: bool) -> Result<(), Error> {
    let account = ctx.sender_account()?;
    let runs_as = ctx.runs_as(program)?;
    for name in names_newest_first(ctx, &runs_as)? {
        QUIETED.remove(ctx, &(account, name));
    }
    if quiet {
        runs(ctx, program, &runs_as)?;
        QUIETED.insert(ctx, &(account, runs_as));
    }
    Ok(())
}

fn runs(ctx: &QueryCtx, asked: &ProgramId, runs_as: &ProgramId) -> Result<(), Error> {
    match ctx.code_of(runs_as)? {
        Some(_) => Ok(()),
        None => Err(not_found(format!(
            "no program runs as {asked}: name one as the programs program lists it"
        ))),
    }
}

pub(crate) fn as_asked(
    ctx: &ExecCtx,
    program: &ProgramId,
    kinds: &Kinds,
    strengths: &mut Strengths,
) -> Result<(), Error> {
    let names = names_newest_first(ctx, program)?;
    raise(ctx, &names, kinds, strengths);
    let begun = (strengths.iter()).filter(|(told, _)| kinds.get(told).is_some_and(begins));
    let rings = begun.filter_map(|(_, strength)| rings_if_loud(*strength));
    if let Some(rings) = rings.max() {
        note_loud(ctx, program, rings)?;
    }
    hush(ctx, &names, strengths);
    Ok(())
}

fn raise(ctx: &QueryCtx, names: &[ProgramId], kinds: &Kinds, strengths: &mut Strengths) {
    let woken: BTreeSet<AccountNumber> = (strengths.iter())
        .filter(|(_, strength)| matches!(strength, Strength::Ring | Strength::Alert))
        .map(|((account, _), _)| *account)
        .collect();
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
}

fn hush(ctx: &QueryCtx, names: &[ProgramId], strengths: &mut Strengths) {
    let mut quieted = BTreeMap::new();
    for ((account, _), strength) in strengths {
        let is_quieted = *quieted.entry(*account).or_insert_with(|| {
            let mut names = names.iter().cloned();
            names.any(|name| QUIETED.has(ctx, &(*account, name)))
        });
        if is_quieted {
            *strength = Strength::Quiet;
        }
    }
}

fn rings_if_loud(strength: Strength) -> Option<HasRung> {
    match strength {
        Strength::Ring => Some(true),
        Strength::Alert | Strength::Present => Some(false),
        Strength::Quiet => None,
    }
}

fn note_loud(ctx: &ExecCtx, program: &ProgramId, rings: HasRung) -> Result<(), Error> {
    let noted = LOUD.get(ctx, program)?;
    let rings = rings | (noted == Some(true));
    if noted != Some(rings) {
        LOUD.put(ctx, program, &rings);
    }
    Ok(())
}

pub(crate) fn note_who_was_loud_before(
    ctx: &ExecCtx,
    after: Option<&[u8]>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let page = NOTICES.batch(ctx, after, limit)?;
    for ((_, seq), strength) in page.rows {
        let Some(rings) = rings_if_loud(strength) else {
            continue;
        };
        if let Some(change) = CHANGES.get(ctx, &seq)? {
            note_loud(ctx, &ctx.runs_as(&change.source.program)?, rings)?;
        }
    }
    Ok(page.next)
}

pub(crate) fn renamed(ctx: &ExecCtx, from: &ProgramId, to: &ProgramId) -> Result<(), Error> {
    if let Some(rings) = LOUD.get(ctx, from)? {
        LOUD.remove(ctx, from);
        note_loud(ctx, to, rings)?;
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

pub(crate) fn tellers(
    ctx: &QueryCtx,
    account: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<Open<Teller>>, Error> {
    Reader::asking(ctx)?.reads(account)?;
    let mut tellers: BTreeMap<ProgramId, Teller> = BTreeMap::new();
    let mut teller = |program: ProgramId, rings: bool, quiet: bool| {
        let named = program.clone();
        let teller = tellers.entry(program).or_insert_with(|| Teller {
            program: named,
            rings: false,
            quiet: false,
        });
        teller.rings |= rings;
        teller.quiet |= quiet;
    };
    for (program, rings) in LOUD.all(ctx)? {
        teller(program, rings, false);
    }
    for (_, program) in QUIETED.scan(ctx, QUIETED.prefix_of(&account))? {
        teller(ctx.runs_as(&program)?, false, true);
    }
    let mut running = Vec::new();
    for (program, teller) in tellers {
        if ctx.code_of(&program)?.is_some() {
            running.push((program.into_bytes(), Open::of(&teller)));
        }
    }
    let listing = page.listing(ctx, QUIETED.key(&account))?;
    Ok(listing.reply(running))
}
