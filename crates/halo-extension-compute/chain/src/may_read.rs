//! What the command of a run reads of the network: what everyone's may, more for the accounts somebody
//! gave more, and of that what the run itself says. Judged as a run is asked for and as it starts.
use ::program::{Error, ExecCtx, ProgramId, QueryCtx, not_found, unauthorized};
use abi::role::halo::MAX_PAGE;
use contract::{MayRead, PageRequest, Reads, reads};
use identity_role::AccountNumber;
use store::{Item, Map};

/// None as a network begins, which `as_founded` answers.
pub(crate) const EVERYONES: Item<Option<Reads>> = Item::new("reads_of_everyone");
pub(crate) const ACCOUNTS: Map<AccountNumber, Reads> = Map::new("reads_of/");

/// The network's repositories: a build fetches the git dependencies its own code names.
fn as_founded(ctx: &QueryCtx) -> Reads {
    let env = ctx.env();
    let forge = env.role(forge_trait::NAME).ok();
    Reads::These(forge.cloned().into_iter().collect())
}

fn everyones(ctx: &QueryCtx) -> Result<Reads, Error> {
    let said = EVERYONES.get(ctx)?.flatten();
    Ok(said.unwrap_or_else(|| as_founded(ctx)))
}

pub(crate) fn allow(
    ctx: &ExecCtx,
    account: Option<AccountNumber>,
    reads: Option<Reads>,
) -> Result<(), Error> {
    programs_role::by_the_vote_or_the_names_holder(
        ctx,
        "says what the runs here read of the network",
    )?;
    let reads = reads.map(|reads| that_run(ctx, reads)).transpose()?;
    match (account, reads) {
        (None, reads) => EVERYONES.put(ctx, &reads),
        (Some(account), Some(reads)) => ACCOUNTS.put(ctx, &account, &reads),
        (Some(account), None) => ACCOUNTS.remove(ctx, &account),
    }
    Ok(())
}

pub(crate) fn answered(ctx: &QueryCtx, page: &PageRequest) -> Result<MayRead, Error> {
    Ok(MayRead {
        everyone: everyones(ctx)?,
        accounts: ACCOUNTS.range(ctx, &page.bounded(u64::from(MAX_PAGE)))?,
    })
}

/// What a run of that account reads which says `said` of it: refused where that is more than it may.
pub(crate) fn of_a_run(
    ctx: &QueryCtx,
    account: AccountNumber,
    said: Option<Reads>,
) -> Result<Reads, Error> {
    let everyones = by_names_of_now(ctx, everyones(ctx)?)?;
    let Some(said) = said else {
        return Ok(everyones);
    };
    let said = that_run(ctx, said)?;
    let its_own = ACCOUNTS.get(ctx, &account)?.unwrap_or(Reads::Nothing);
    let its_own = by_names_of_now(ctx, its_own)?;
    let allowed = reads::both(everyones, its_own.clone());
    let Some(more) = reads::beyond(&said, &allowed) else {
        return Ok(said);
    };
    Err(unauthorized(format!(
        "a run of account {account} may read {} of this network, and this one says {} too. Whoever holds the name {}, or the validators' vote, lets it with {{\"allow_reads\":{{\"account\":{account},\"reads\":{}}}}}",
        reads::said(&allowed),
        reads::said(&more),
        ctx.env().program,
        reads::json(&reads::both(its_own, more)),
    )))
}

/// Each program by the name it runs by now, refused where none runs by it.
fn that_run(ctx: &QueryCtx, reads: Reads) -> Result<Reads, Error> {
    renamed(ctx, reads, |asked| {
        Err(not_found(format!(
            "no program runs as {asked} here, so nothing can read it: Roster of the programs role lists the names that run"
        )))
    })
}

fn by_names_of_now(ctx: &QueryCtx, reads: Reads) -> Result<Reads, Error> {
    renamed(ctx, reads, Ok)
}

fn renamed(
    ctx: &QueryCtx,
    reads: Reads,
    where_none_runs: impl Fn(ProgramId) -> Result<ProgramId, Error>,
) -> Result<Reads, Error> {
    let these = match reads {
        Reads::These(these) if !these.is_empty() => these,
        Reads::These(_) | Reads::Nothing => return Ok(Reads::Nothing),
        Reads::Everything => return Ok(Reads::Everything),
    };
    let found = programs_role::named(ctx, these.clone(), None)?;
    let now = these.into_iter().zip(found).map(|(asked, found)| {
        let runs = found.program.map(|entry| entry.program);
        runs.map_or_else(|| where_none_runs(asked), Ok)
    });
    now.collect::<Result<_, _>>().map(Reads::These)
}
