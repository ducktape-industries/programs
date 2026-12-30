//! A mailbox's conversation, through which its readers' devices had the keys it had of its own: who reads
//! it, what it is called, and whom email says takes part there.
use ::program::{AccountNumber, Error, ExecCtx, Principal, QueryCtx};
use messaging_trait::News;
use resource_trait::{Access, Address, Described, Label, Posting, What};

use crate::mailboxes::mailbox_at;
use crate::state::{MAILBOXES, MailboxRow};
use crate::{ADDRESSES, MAILBOX, MailboxId, resource};

pub(crate) fn follow(ctx: &ExecCtx, mailbox: MailboxId, account: AccountNumber, following: bool) {
    let news = match following {
        true => News::Joined(account),
        false => News::Left(account),
    };
    messaging_trait::changed(ctx, resource(&ctx.env().program, mailbox), news);
}

fn mailbox_of(
    ctx: &QueryCtx,
    kind: &str,
    id: &str,
) -> Result<Option<(MailboxId, MailboxRow)>, Error> {
    let numbered = id.parse::<MailboxId>().ok();
    match numbered.filter(|_| kind == MAILBOX) {
        Some(mailbox) => numbered_so(ctx, mailbox),
        None => Ok(None),
    }
}

fn numbered_so(
    ctx: &QueryCtx,
    mailbox: MailboxId,
) -> Result<Option<(MailboxId, MailboxRow)>, Error> {
    Ok(MAILBOXES.get(ctx, &mailbox)?.map(|row| (mailbox, row)))
}

/// By the key of an address's row, which has an owner.
fn owned(ctx: &QueryCtx, key: &[u8]) -> Result<Option<(MailboxId, MailboxRow)>, Error> {
    let Ok(address) = ADDRESSES.key_of(key) else {
        return Ok(None);
    };
    match mailbox_at(ctx, &address)? {
        Some(mailbox) => numbered_so(ctx, mailbox),
        None => Ok(None),
    }
}

pub(crate) fn access(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Access>, Error> {
    Ok(mailbox_of(ctx, kind, id)?.map(|_| Access {
        posting: Posting::Asked,
        threads: false,
        ..Access::OPEN
    }))
}

/// Its readers, whatever it is they are to be let do.
pub(crate) fn admits(
    ctx: &QueryCtx,
    kind: &str,
    id: &str,
    mut who: Vec<Principal>,
) -> Result<Vec<Principal>, Error> {
    let readers = mailbox_of(ctx, kind, id)?.map_or_else(Vec::new, |(_, row)| row.readers);
    who.retain(|one| (one.account()).is_some_and(|account| readers.contains(&account)));
    Ok(who)
}

pub(crate) fn members(
    ctx: &QueryCtx,
    kind: &str,
    id: &str,
    accounts: Vec<AccountNumber>,
) -> Result<Vec<AccountNumber>, Error> {
    let who = accounts.into_iter().map(Principal::Account).collect();
    let read_it = admits(ctx, kind, id, who)?;
    Ok(read_it.iter().filter_map(Principal::account).collect())
}

fn called((mailbox, row): &(MailboxId, MailboxRow)) -> Label {
    Label {
        title: row.address.clone(),
        path: vec![mailbox.to_string()],
    }
}

pub(crate) fn label(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Label>, Error> {
    Ok(mailbox_of(ctx, kind, id)?.as_ref().map(called))
}

pub(crate) fn describe(ctx: &QueryCtx, what: What) -> Result<Option<Described>, Error> {
    let named = match what {
        What::Object { kind, id, part } if part.is_empty() => mailbox_of(ctx, &kind, &id)?,
        What::Item { key } => owned(ctx, &key)?,
        What::Object { .. } | What::Link { .. } => None,
    };
    Ok(named.map(|named| Described {
        at: Address::of(resource(&ctx.env().program, named.0)),
        seq: None,
        label: Some(called(&named)),
    }))
}
