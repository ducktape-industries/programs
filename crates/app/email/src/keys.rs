//! What an address's mail is encrypted under: the current version of its mailbox's key at the role
//! `encryption`. Until a device of its readers made the first, it is the last key the mailbox had of its
//! own, which ends when somebody or some device that held it leaves.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, invalid, stale, wrong_state};
use encryption_role::chain::{self, Encryption};
use encryption_role::{KEY_BEHIND, Key, Resource, in_thing};
use identity_role::{Reference, ask};

use crate::program::Email;
use crate::state::MailboxRow;
use crate::{CONTENT, MAILBOX, MailboxId, Sealed, Slip, Taking, Under, item};

impl Encryption for Email {}

fn thing(ctx: &QueryCtx, mailbox: MailboxId) -> Resource {
    Resource::new(&ctx.env().program, MAILBOX, &mailbox.to_string())
}

fn key(ctx: &QueryCtx, home: MailboxId) -> Result<Option<Key>, Error> {
    let key = chain::key(ctx, &thing(ctx, home))?;
    Ok(key.filter(|key| key.version > 0))
}

pub(crate) fn opened(
    ctx: &ExecCtx,
    mailbox: MailboxId,
    readers: Vec<AccountNumber>,
) -> Result<(), Error> {
    Email.create_key(ctx, &thing(ctx, mailbox), readers)
}

pub(crate) fn read_by(
    ctx: &ExecCtx,
    mailbox: MailboxId,
    readers: Vec<AccountNumber>,
) -> Result<(), Error> {
    chain::bring_over(&Email, ctx, &thing(ctx, mailbox), readers)
}

pub(crate) fn closed(ctx: &ExecCtx, mailbox: MailboxId) -> Result<(), Error> {
    match chain::key(ctx, &thing(ctx, mailbox))? {
        Some(_) => read_by(ctx, mailbox, Vec::new()),
        None => Ok(()),
    }
}

pub(crate) fn taking(
    ctx: &QueryCtx,
    home: MailboxId,
    row: &MailboxRow,
) -> Result<(Taking, Option<Under>), Error> {
    let Some(key) = key(ctx, home)? else {
        return Ok((taking_by_its_own(ctx, row)?, None));
    };
    let Some(public) = key.public.filter(|_| key.is_current) else {
        return Ok((Taking::NewKeyOwed, None));
    };
    let under = Under {
        bound_to: key.bound_to.to_string(),
        version: key.version,
        scheme: public.scheme,
        public: public.key,
    };
    Ok((Taking::Mail, Some(under)))
}

fn departed(ctx: &QueryCtx, accounts: Vec<AccountNumber>) -> Result<Vec<u64>, Error> {
    let are = accounts.into_iter().map(Reference::Account).collect();
    let known = ctx.ask_role(ask::Who { are })?;
    let read = known.into_iter().map(|one| one.and_then(|one| one.read()));
    Ok(read
        .map(|one| one.map_or(0, |one| one.departures))
        .collect())
}

fn taking_by_its_own(ctx: &QueryCtx, row: &MailboxRow) -> Result<Taking, Error> {
    if row.key.is_none() {
        return Ok(Taking::NotYet);
    }
    let (accounts, then): (Vec<_>, Vec<_>) = row.holders.iter().copied().unzip();
    let all_read_it = accounts.iter().all(|holder| row.readers.contains(holder));
    let nobody_went = all_read_it && departed(ctx, accounts)? == then;
    Ok(match nobody_went {
        true => Taking::Mail,
        false => Taking::NewKeyOwed,
    })
}

pub(crate) fn takes(
    ctx: &QueryCtx,
    home: MailboxId,
    row: &MailboxRow,
    sealed: &Sealed,
) -> Result<(), Error> {
    let Some(content_key) = sealed.under_a_key() else {
        return takes_by_its_own(ctx, home, row, sealed.key);
    };
    is_a_content_key(&content_key.bytes)?;
    let named = in_thing(&thing(ctx, home), &sealed.item());
    chain::check(ctx, &named, &content_key)
}

fn is_a_content_key(sealed: &[u8]) -> Result<(), Error> {
    match sealed.len() > CONTENT {
        true => Err(invalid(format!(
            "a content key of {} bytes is none: encrypt the mail's 32 bytes for its mailbox, which takes {CONTENT} at most",
            sealed.len()
        ))),
        false => Ok(()),
    }
}

/// Refuses an app's letter that no version of its mailbox's key opens. An earlier version is one: the letter
/// may have been sealed long before the day it goes.
pub(crate) fn was_sealed(ctx: &QueryCtx, mailbox: MailboxId, slip: &Slip) -> Result<(), Error> {
    is_a_content_key(&slip.content)?;
    let newest = key(ctx, mailbox)?.map_or(0, |key| key.version);
    match (1..=newest).contains(&slip.key) {
        true => Ok(()),
        false => Err(invalid(format!(
            "{} is under version {} of its mailbox's key, which had {newest}: seal it with what Sealing answers",
            item(&slip.id),
            slip.key
        ))),
    }
}

fn takes_by_its_own(
    ctx: &QueryCtx,
    home: MailboxId,
    row: &MailboxRow,
    number: u32,
) -> Result<(), Error> {
    if key(ctx, home)?.is_some() {
        return Err(Error::new(
            KEY_BEHIND,
            format!(
                "mail to {} is encrypted under its mailbox's key now, and to key {number} no more: seal it again",
                row.address
            ),
        ));
    }
    if taking_by_its_own(ctx, row)? != Taking::Mail {
        return Err(wrong_state(format!(
            "{} takes no mail yet: a device of one of its readers makes its key as their app runs",
            row.address
        )));
    }
    let newest = row.key.as_ref().map(|key| key.n);
    match newest == Some(number) {
        true => Ok(()),
        false => Err(stale(format!(
            "{} has key {newest:?} now, not {number}: seal it again",
            row.address
        ))),
    }
}

pub(crate) fn set_key() -> Error {
    wrong_state(
        "an address's key is made at the role `encryption` now, by its readers' devices: update the app, or the `ducktape-sealed`, that sent this",
    )
}
