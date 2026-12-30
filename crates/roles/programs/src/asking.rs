//! How a program asks the role from the middle of its own work: whether whoever sent it an op holds a
//! name, and what stands under names it means to change.
use ::program::{
    AccountNumber, Error, Principal, ProgramId, QueryCtx, invalid, not_found, unauthorized,
    unexpected_reply,
};

use crate::holder::{holds, who_may};
use crate::{Before, CODE_KIND, Holder, PageRequest, UnderName, Which, ask, the_votes_alone};

/// How names stand, one for each and in their order: at a block, or now.
pub fn named(
    ctx: &QueryCtx,
    names: Vec<ProgramId>,
    at_height: Option<u64>,
) -> Result<Vec<UnderName>, Error> {
    let asked = names.len();
    let found = ctx.ask_role(ask::Names { names, at_height })?;
    let read = found.iter().map_while(|name| name.read());
    let read: Vec<UnderName> = read.collect();
    if read.len() != asked {
        let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
        return Err(unexpected_reply(&programs, "Names", &found));
    }
    Ok(read)
}

pub fn named_under(ctx: &QueryCtx, name: &str, at_height: Option<u64>) -> Result<UnderName, Error> {
    let mut named = named(ctx, vec![name.to_owned()], at_height)?;
    Ok(named.remove(0))
}

/// Who holds a name, none where nobody does.
pub fn holder_of(ctx: &QueryCtx, name: &str) -> Result<Option<Holder>, Error> {
    Ok(named_under(ctx, name, None)?.holder)
}

pub fn before(ctx: &QueryCtx, names: Vec<ProgramId>) -> Result<Vec<Option<Before>>, Error> {
    let named = named(ctx, names, None)?.into_iter();
    Ok(named.map(|name| name.before).collect())
}

/// Whether changes that need each other's new code land in one block or not at all.
pub fn land_as_one(ctx: &QueryCtx) -> Result<bool, Error> {
    let (as_one, _) = ctx.ask_role(ask::Changes {
        of: Which::Waiting,
        page: PageRequest::first(1),
    })?;
    Ok(as_one)
}

pub fn may_update(ctx: &QueryCtx, account: AccountNumber) -> Result<bool, Error> {
    Ok(ctx.ask_role(ask::MayUpdate { account })? == Some(true))
}

pub fn holder_lists(ctx: &QueryCtx, name: &str, account: AccountNumber) -> Result<bool, Error> {
    match holder_of(ctx, name)? {
        Some(holder) => holds(ctx, &holder, account),
        None => Ok(false),
    }
}

pub fn may_set(ctx: &QueryCtx, name: &str, account: AccountNumber) -> Result<bool, Error> {
    if the_votes_alone(&ctx.env().roles, name) {
        return Ok(false);
    }
    Ok(holder_lists(ctx, name, account)? || may_update(ctx, account)?)
}

pub fn by_the_vote_or_the_names_holder(ctx: &QueryCtx, what: &str) -> Result<(), Error> {
    let name = ctx.env().program.clone();
    by_the_vote_or_the_holder_of(ctx, &name, what)
}

pub fn by_the_vote_or_the_holder_of(ctx: &QueryCtx, name: &str, what: &str) -> Result<(), Error> {
    let env = ctx.env();
    if env.authority().is_ok() {
        return Ok(());
    }
    let account = env.sender.as_ref().and_then(Principal::account);
    let holder = holder_of(ctx, name)?;
    let held = match (&holder, account) {
        (Some(holder), Some(account)) => holds(ctx, holder, account)?,
        _ => false,
    };
    if held {
        return Ok(());
    }
    let refused = who_may(ctx, name, holder.as_ref(), what);
    Err(unauthorized(refused))
}

/// Whether a code is held as one a node can load.
pub fn held_code(ctx: &QueryCtx, code: abi::BlobId) -> Result<(), Error> {
    let named = abi::hex(code.digest());
    let Some(header) = ctx.blob_stat(code) else {
        return Err(not_found(format!(
            "code {named} is not held, so no node could load it: put it as a {CODE_KIND:?} blob and wait for a quorum of validators to hold it"
        )));
    };
    if header.kind != CODE_KIND {
        return Err(invalid(format!(
            "code {named} is held as a {:?} blob, not {CODE_KIND:?}: put it as a {CODE_KIND:?} blob",
            header.kind
        )));
    }
    Ok(())
}
