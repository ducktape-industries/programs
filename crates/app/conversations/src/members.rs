//! Who takes part in a resource, as its program states it through its members hook: of the
//! accounts asked, the ones it counts as the resource's members. A program that registered none
//! counts every account asked.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, unauthorized};

use crate::state::MEMBERSHIP;
use crate::{Resource, Tags};

pub(crate) fn register(ctx: &ExecCtx, members: Tags) -> Result<(), Error> {
    let Some(program) = crate::opened::program_of(ctx)? else {
        return Err(unauthorized(
            "RegisterMembers comes from a program, as itself",
        ));
    };
    MEMBERSHIP.put(ctx, &program.to_string(), &members);
    Ok(())
}

pub(crate) fn of(
    ctx: &QueryCtx,
    root_key: &str,
    accounts: Vec<AccountNumber>,
) -> Result<Vec<AccountNumber>, Error> {
    let resource_key = crate::address::resource_key(root_key);
    let Some(resource) = Resource::of_key(resource_key) else {
        return Ok(accounts);
    };
    let Some(tags) = MEMBERSHIP.get(ctx, &resource.program)? else {
        return Ok(accounts);
    };
    let asked = (resource.kind, resource.id, accounts.clone());
    let members: Vec<AccountNumber> = crate::opened::ask(
        ctx,
        &resource.program,
        &tags,
        abi::encode(&asked),
        "members",
    )?;
    Ok(accounts
        .into_iter()
        .filter(|account| members.contains(account))
        .collect())
}
