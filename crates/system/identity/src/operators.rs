//! The network's operators, who suspend and resume any account: the members of the group ownership
//! names as the network's owners (`NameOwners`), and nobody while it names none.
use ::program::{Error, ExecCtx, Principal, QueryCtx, unexpected_reply};
use ownership_contract::{Query as OwnershipQuery, Reply as OwnershipReply, network_owners};

use crate::{AccountNumber, Op, PageRequest, PageResponse};

pub(crate) fn operates(ctx: &QueryCtx, account: AccountNumber) -> Result<bool, Error> {
    let Some(group) = network_owners(ctx)? else {
        return Ok(false);
    };
    let ownership = ctx.env().role(abi::role::OWNERSHIP)?.clone();
    let asked = OwnershipQuery::InGroup { group, account };
    match ctx.query::<OwnershipQuery, OwnershipReply>(&ownership, &asked)? {
        OwnershipReply::InGroup(listed) => Ok(listed),
        other => Err(unexpected_reply(&ownership, "InGroup", &other)),
    }
}

pub(crate) fn operators(
    ctx: &QueryCtx,
    page: PageRequest,
) -> Result<PageResponse<AccountNumber>, Error> {
    let Some(group) = network_owners(ctx)? else {
        let scope = PageRequest::scope_of(&"operators");
        return page.listing(ctx, scope)?.slice(&[]);
    };
    let ownership = ctx.env().role(abi::role::OWNERSHIP)?.clone();
    let asked = OwnershipQuery::Members { group, page };
    match ctx.query::<OwnershipQuery, OwnershipReply>(&ownership, &asked)? {
        OwnershipReply::Members(members) => Ok(members),
        other => Err(unexpected_reply(&ownership, "Members", &other)),
    }
}

fn sent_by_one(ctx: &QueryCtx) -> Result<bool, Error> {
    match &ctx.env().sender {
        Some(Principal::Account(number)) => operates(ctx, *number),
        Some(Principal::Root) | None => Ok(false),
    }
}

pub(crate) fn moderating(ctx: &ExecCtx) -> Result<bool, Error> {
    let by_the_vote = ctx.env().authority().is_ok();
    Ok(by_the_vote || sent_by_one(ctx)?)
}

pub(crate) fn may_send(ctx: &QueryCtx, op: &Op) -> Result<bool, Error> {
    let changes_whether_an_account_acts = matches!(op, Op::Suspend { .. } | Op::Resume { .. });
    match changes_whether_an_account_acts {
        true => sent_by_one(ctx),
        false => Ok(false),
    }
}
