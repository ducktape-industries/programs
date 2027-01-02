//! What a program checks of text it is handed encrypted, whose keys it does not have.
use std::collections::BTreeMap;

use encryption_role::{Resource, Sealed, chain};
use program::{Error, QueryCtx, invalid};

use crate::parts;

/// Refuses `text` where a part of it still stands to be encrypted, goes by another name than `name` or
/// one under it, or is not under the key that `of` has now.
pub fn check(ctx: &QueryCtx, of: &Resource, name: &str, text: &str) -> Result<(), Error> {
    let mut versions: BTreeMap<u32, Sealed> = BTreeMap::new();
    for part in parts(text) {
        let rest = part.item.strip_prefix(name);
        let is_named_so = rest.is_some_and(|rest| rest.is_empty() | rest.starts_with('/'));
        let Some(sealed) = part.encrypted().filter(|_| is_named_so) else {
            return Err(invalid(format!(
                "each part said here is encrypted, and goes by the name {name} or one under it: {} is not so",
                part.item
            )));
        };
        let sealed = sealed.into_iter().cloned();
        versions.extend(sealed.map(|sealed| (sealed.version, sealed)));
    }
    for sealed in versions.values() {
        chain::check(ctx, of, sealed)?;
    }
    Ok(())
}
