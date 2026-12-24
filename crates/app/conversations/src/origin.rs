//! What the identity role says of a typed `@name`: the one account that goes by it.
use std::collections::{BTreeMap, BTreeSet};

use ::program::{Error, QueryCtx, unexpected_reply};
use identity_contract::{Query, Reference, Reply};

use crate::AccountNumber;

pub(crate) fn holders(
    ctx: &QueryCtx,
    names: BTreeSet<String>,
) -> Result<BTreeMap<String, AccountNumber>, Error> {
    if names.is_empty() {
        return Ok(BTreeMap::new());
    }
    let identity = &ctx.env().role(abi::role::IDENTITY)?.clone();
    let references = names.iter().cloned().map(Reference::Name).collect();
    let asked = Query::Resolve { references };
    let holders = match ctx.query::<Query, Reply>(identity, &asked)? {
        Reply::Resolved(holders) => holders,
        other => return Err(unexpected_reply(identity, "Resolved", &other)),
    };
    let named = names.into_iter().zip(holders);
    Ok(named
        .filter_map(|(name, holder)| Some((name, holder?)))
        .collect())
}
