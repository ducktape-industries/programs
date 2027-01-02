//! What both sides of a mirror ask of the other programs by role: forge's repositories and refs,
//! crosspond's links and sends, and forge-sync's own account.
mod closed;
mod copies;
pub(crate) mod holders;
mod mirror;
mod pack;
mod sharing;

pub(crate) use closed::closed;
pub(crate) use copies::{copied, copy, end_copy, linked, shut};
pub(crate) use mirror::{
    answered, carried, compare, end, mirror, mirrors, parts, replied, repoint, sync, take,
    unpackable, unstage,
};
pub(crate) use pack::{
    begin, built, built_cut, let_go, pack, pack_newest, pack_refs, part, refs, repo, unbuilt,
};
pub(crate) use sharing::{
    ask_owners, decline, forgotten, hears_its_role, publish, published, share, sharing,
    unpublished, unshared, voted,
};

use ::program::{AccountNumber, Error, ExecCtx, ProgramId, QueryCtx, not_found, unexpected_reply};
use abi::NetworkId;
use crosspond_trait::LinkId;
use forge_contract::{RefInfo, RefName, Repo};
pub(crate) use forge_sync_contract::ROLE as PORT;
use forge_sync_protocol::PAGE;
use subscriptions_trait::{Hears, subscribe};

fn role(ctx: &QueryCtx, name: &str) -> Result<ProgramId, Error> {
    Ok(ctx.env().role(name)?.clone())
}

fn own_account(ctx: &QueryCtx) -> Result<AccountNumber, Error> {
    identity_role::account_of(ctx, &ctx.env().program)?
        .ok_or_else(|| not_found("forge-sync holds no account of its own"))
}

/// The network at a link's other end, open or closed.
pub(crate) fn network_of(ctx: &QueryCtx, link: LinkId) -> Result<NetworkId, Error> {
    crosspond_trait::link(ctx, link)?
        .map(|row| row.network)
        .ok_or_else(|| not_found(format!("this network has no link {link}")))
}

fn link_is_open(ctx: &QueryCtx, link: LinkId) -> Result<bool, Error> {
    crosspond_trait::is_open(ctx, link)
}

fn notice(ctx: &ExecCtx, link: LinkId, op: &forge_sync_protocol::Op) -> Result<(), Error> {
    if !link_is_open(ctx, link)? {
        return Ok(());
    }
    let account = own_account(ctx)?;
    forge_sync_protocol::send(ctx, link, op, account, None).map(drop)
}

fn hears_it_close(ctx: &ExecCtx, link: LinkId) -> Result<(), Error> {
    let crosspond = role(ctx, crosspond_trait::NAME)?;
    let Some(address) = crosspond_trait::announced_at(&crosspond, link) else {
        return Ok(());
    };
    subscribe(ctx, address, Hears::All).map(drop)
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

/// The refs of these names that stand, in the order asked.
fn refs_named(ctx: &QueryCtx, repo: String, names: &[String]) -> Result<Vec<RefInfo>, Error> {
    use forge_contract::{Query, Reply};
    let forge = role(ctx, forge_contract::ROLE)?;
    let names = names.iter().map(|name| name.as_bytes().to_vec()).collect();
    match ctx.query::<Query, Reply>(&forge, &Query::RefsNamed { repo, names })? {
        Reply::RefsNamed(refs) => Ok(refs),
        other => Err(unexpected_reply(&forge, "RefsNamed", &other)),
    }
}
