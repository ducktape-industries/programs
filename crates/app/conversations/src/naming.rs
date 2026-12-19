//! Who may be named in a resource, as its program states it through its naming hook: of the
//! accounts asked, the ones a message there may mention. A program that registered none lets this
//! network's accounts be named and no user of another network.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, unauthorized};

use crate::state::NAMING;
use crate::{Resource, Tags};

pub(crate) fn register(ctx: &ExecCtx, naming: Tags) -> Result<(), Error> {
    let Some(program) = crate::opened::program_of(ctx)? else {
        return Err(unauthorized(
            "RegisterNaming comes from a program, as itself",
        ));
    };
    NAMING.put(ctx, &program.to_string(), &naming);
    Ok(())
}

pub(crate) fn of(
    ctx: &QueryCtx,
    root_key: &str,
    accounts: Vec<AccountNumber>,
) -> Result<Vec<AccountNumber>, Error> {
    let resource_key = crate::address::resource_key(root_key);
    let Some(resource) = Resource::of_key(resource_key) else {
        return Ok(this_networks(accounts));
    };
    let Some(tags) = NAMING.get(ctx, &resource.program)? else {
        return Ok(this_networks(accounts));
    };
    let asked = (resource.kind, resource.id, accounts.clone());
    let nameable: Vec<AccountNumber> =
        crate::opened::ask(ctx, &resource.program, &tags, abi::encode(&asked), "naming")?;
    Ok(accounts
        .into_iter()
        .filter(|account| nameable.contains(account))
        .collect())
}

fn this_networks(accounts: Vec<AccountNumber>) -> Vec<AccountNumber> {
    (accounts.into_iter())
        .filter(|account| !crate::foreign::is_foreign(*account))
        .collect()
}
