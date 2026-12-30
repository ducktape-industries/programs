//! What the identity role says of a typed `@name`: the one account that goes by it.
use std::collections::{BTreeMap, BTreeSet};

use ::program::{Error, QueryCtx};
use identity_role::{Reference, ask};

use crate::AccountNumber;

pub(crate) fn holders(
    ctx: &QueryCtx,
    names: BTreeSet<String>,
) -> Result<BTreeMap<String, AccountNumber>, Error> {
    if names.is_empty() {
        return Ok(BTreeMap::new());
    }
    let are = names.iter().cloned().map(Reference::Name).collect();
    let holders = ctx.ask_role(ask::Who { are })?;
    let named = names.into_iter().zip(holders);
    Ok(named
        .filter_map(|(name, holder)| Some((name, holder?.read()?.number)))
        .collect())
}
