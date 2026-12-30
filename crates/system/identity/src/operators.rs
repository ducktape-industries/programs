//! The network's operators, who suspend and resume any account: the members of the group ownership
//! names as the network's owners (`NameOwners`), and nobody while it names none.
use ::program::{Error, ExecCtx, Principal, QueryCtx};
pub(crate) use ownership_role::operates;
use ownership_role::{WhichGroup, WhichMembers, grouped};

use crate::{AccountNumber, Op, PageRequest, PageResponse};

pub(crate) fn operators(
    ctx: &QueryCtx,
    page: PageRequest,
) -> Result<PageResponse<AccountNumber>, Error> {
    let scope = PageRequest::scope_of(&"operators");
    let owners = grouped(ctx, WhichGroup::Owners, WhichMembers::All(page.clone()))?;
    let Some(owners) = owners else {
        return page.listing(ctx, scope)?.slice(&[]);
    };
    Ok(PageResponse {
        height: ctx.env().height,
        items: owners.members.items,
        next: owners.members.next,
    })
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
    let changes_whether_an_account_acts = matches!(
        op,
        Op::Pause { .. } | Op::Suspend { .. } | Op::Resume { .. }
    );
    match changes_whether_an_account_acts {
        true => sent_by_one(ctx),
        false => Ok(false),
    }
}
