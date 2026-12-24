//! What both sides of a mirror ask of the other programs by role: forge's repositories and refs,
//! crosspond's links and sends, and forge-sync's own account.
mod closed;
mod mirror;
mod pack;

pub(crate) use closed::closed;
pub(crate) use mirror::{
    answered, carried, compare, end, mirror, mirrors, parts, replied, repoint, sync, take,
    unpackable, unstage,
};
pub(crate) use pack::{begin, built, let_go, pack, part, refs, repo, unbuilt};

use ::program::{
    AccountNumber, Error, ExecCtx, ProgramId, QueryCtx, Reply as Wanted, not_found,
    unexpected_reply,
};
use crosspond_contract::LinkId;
use forge_contract::{RefName, Repo};
use forge_sync_protocol::PAGE;
use protocol::Protocol;

fn port() -> String {
    <forge_sync_protocol::ForgeSync as Protocol>::ROLE.to_owned()
}

fn role(ctx: &QueryCtx, name: &str) -> Result<ProgramId, Error> {
    Ok(ctx.env().role(name)?.clone())
}

fn own_account(ctx: &QueryCtx) -> Result<AccountNumber, Error> {
    use identity_contract::{Query, Reply};
    let identity = role(ctx, abi::role::IDENTITY)?;
    let asked = Query::OfProgram {
        program: ctx.env().program.clone(),
    };
    match ctx.query::<Query, Reply>(&identity, &asked)? {
        Reply::Number(Some(account)) => Ok(account),
        Reply::Number(None) => Err(not_found("forge-sync holds no account of its own")),
        other => Err(unexpected_reply(&identity, "OfProgram", &other)),
    }
}

fn link_is_open(ctx: &QueryCtx, link: LinkId) -> Result<bool, Error> {
    use crosspond_contract::{Query, Reply};
    let crosspond = role(ctx, abi::role::CROSSPOND)?;
    match ctx.query::<Query, Reply>(&crosspond, &Query::Link { link })? {
        Reply::Link(row) => Ok(row.is_some_and(|row| !row.closed)),
        other => Err(unexpected_reply(&crosspond, "Link", &other)),
    }
}

fn untold(
    ctx: &QueryCtx,
    link: LinkId,
    op: &forge_sync_protocol::Op,
) -> Result<Option<String>, Error> {
    if !link_is_open(ctx, link)? {
        return Ok(Some(format!("link {link} is closed")));
    }
    let refused = protocol::untold::<forge_sync_protocol::ForgeSync>(ctx, link, op)?;
    Ok(refused.map(|refused| refused.message))
}

fn notice(ctx: &ExecCtx, link: LinkId, op: &forge_sync_protocol::Op) -> Result<(), Error> {
    if untold(ctx, link, op)?.is_some() {
        return Ok(());
    }
    let account = own_account(ctx)?;
    forge_sync_protocol::send(ctx, link, op, account, None).map(drop)
}

fn book(ctx: &ExecCtx, op: &crate::Op) -> Result<(), Error> {
    let scheduler = role(ctx, abi::role::SCHEDULER)?;
    let booked = scheduler_contract::Op::Schedule {
        height: ctx.env().height + 1,
        target: ctx.env().program.clone(),
        payload: abi::encode(op),
    };
    ctx.emit(scheduler, &booked, Wanted::None);
    Ok(())
}

fn watched(ctx: &ExecCtx, link: LinkId) -> Result<(), Error> {
    let watch = crosspond_contract::Op::Watch {
        link,
        port: port(),
        told: abi::encode(&crate::Op::Closed { link }),
    };
    ctx.emit(role(ctx, abi::role::CROSSPOND)?, &watch, Wanted::None);
    Ok(())
}

fn tried_at_crosspond(ctx: &ExecCtx, op: &crosspond_contract::Op) -> Result<(), Error> {
    let crosspond = role(ctx, abi::role::CROSSPOND)?;
    ctx.emit(crosspond, op, Wanted::Wanted);
    Ok(())
}

fn exhausted(what: &str) -> Error {
    Error::new(
        ::program::code::EXHAUSTED,
        format!("forge-sync has numbered its last {what}"),
    )
}

fn repo_of(ctx: &QueryCtx, name: &str) -> Result<Repo, Error> {
    use forge_contract::{Query, Reply};
    let forge = role(ctx, forge_contract::ROLE)?;
    let asked = Query::Repo {
        repo: name.to_owned(),
    };
    match ctx.query::<Query, Reply>(&forge, &asked)? {
        Reply::Repo { repo, .. } => Ok(repo.repo),
        other => Err(unexpected_reply(&forge, "Repo", &other)),
    }
}

fn refs_after(
    ctx: &QueryCtx,
    repo: String,
    after: Option<String>,
    limit: u32,
) -> Result<(Vec<RefName>, bool), Error> {
    use forge_contract::{Query, Reply};
    let forge = role(ctx, forge_contract::ROLE)?;
    let asked = Query::RefsAfter {
        repo,
        after,
        limit: u64::from(limit.clamp(1, PAGE)),
    };
    match ctx.query::<Query, Reply>(&forge, &asked)? {
        Reply::RefsAfter { refs, more, .. } => Ok((refs, more)),
        other => Err(unexpected_reply(&forge, "RefsAfter", &other)),
    }
}
