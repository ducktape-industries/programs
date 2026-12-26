//! What each op writes and each query answers: a secret's row is its owner's, under the owner's
//! own name, which a removed one holds till its readers and asks are gone.
use ::program::{Error, ExecCtx, QueryCtx, already_exists, invalid, not_found};

use crate::following::{is_removed, readers_changed, removed};
use crate::state::{Name, SECRETS};
use crate::vault::release;
use crate::{Access, AccountNumber, PageRequest, PageResponse, RefRow, SecretKind, SecretRow};

pub(crate) fn stored(ctx: &QueryCtx, name: &Name) -> Result<SecretRow, Error> {
    SECRETS.get(ctx, name)?.ok_or_else(|| {
        not_found(format!(
            "account {} has no secret named {:?}. An op reaches its sender's own secrets alone, and Refs lists an account's: is it another account's? {}",
            name.0,
            name.1,
            ctx.env().ask_to_sign("that account", "this op")
        ))
    })
}

pub(crate) fn create(
    ctx: &ExecCtx,
    name: Name,
    kind: SecretKind,
    label: String,
    access: Access,
) -> Result<(), Error> {
    if name.1.is_empty() {
        return Err(invalid("a secret needs a name"));
    }
    if let SecretKind::Key(_) = kind {
        return Err(unused("a key that only signs"));
    }
    delivered_alone(&access)?;
    if SECRETS.has(ctx, &name) {
        return Err(already_exists(format!(
            "account {} already has a secret named {:?}",
            name.0, name.1
        )));
    }
    if is_removed(ctx, &name)? {
        return Err(already_exists(format!(
            "the asks and readers of the secret {:?} that account {} removed are still being taken away",
            name.1, name.0
        )));
    }
    let row = SecretRow {
        kind,
        label,
        access,
        created: ctx.env().time,
    };
    SECRETS.put(ctx, &name, &row);
    Ok(())
}

fn delivered_alone(access: &Access) -> Result<(), Error> {
    match (access.sign, access.inject) {
        (None, None) => Ok(()),
        (Some(_), _) => Err(unused("a sign policy")),
        (None, Some(_)) => Err(unused("an inject policy")),
    }
}

fn unused(what: &str) -> Error {
    invalid(format!(
        "nothing on this network uses {what}: a secret is a value delivered to a person's device, by its read policy"
    ))
}

pub(crate) fn set_access(ctx: &ExecCtx, name: Name, access: Access) -> Result<(), Error> {
    delivered_alone(&access)?;
    let mut row = stored(ctx, &name)?;
    if row.access == access {
        return Ok(());
    }
    row.access = access;
    SECRETS.put(ctx, &name, &row);
    readers_changed(ctx, &name)
}

pub(crate) fn relabel(ctx: &ExecCtx, name: Name, label: String) -> Result<(), Error> {
    let mut row = stored(ctx, &name)?;
    if row.label == label {
        return Ok(());
    }
    row.label = label;
    SECRETS.put(ctx, &name, &row);
    Ok(())
}

pub(crate) fn remove(ctx: &ExecCtx, name: Name) -> Result<(), Error> {
    stored(ctx, &name)?;
    release(ctx, &name)?;
    SECRETS.remove(ctx, &name);
    removed(ctx, &name)
}

pub(crate) fn secret(ctx: &QueryCtx, name: &Name) -> Result<Option<SecretRow>, Error> {
    SECRETS.get(ctx, name)
}

pub(crate) fn refs(
    ctx: &QueryCtx,
    owner: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<RefRow>, Error> {
    Ok(SECRETS
        .range_of(ctx, &owner, page)?
        .map(|((owner, name), secret)| RefRow {
            owner,
            name,
            secret,
        }))
}
