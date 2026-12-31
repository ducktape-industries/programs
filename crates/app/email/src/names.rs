//! The addresses that appear under an ending such as `+orders@example.org`: one that has it and that
//! nobody opened gets a mailbox of its own with its first mail, with the readers and the key of the
//! ending's.
use ::program::{Error, ExecCtx, QueryCtx, not_found, wrong_state};
use abi::open::Open;

use crate::closing::{is_closed, nothing};
use crate::mailboxes::{keep_address, mailbox_at, next_number, now};
use crate::mails::newest_first;
use crate::state::{NAMED, NAMES, NameRow};
use crate::{Appeared, Mail, MailboxId, PageRequest, PageResponse, ending};

/// The mailbox that takes mail to an address: its own, or that of the ending it has.
pub(crate) fn taker(ctx: &QueryCtx, address: &str) -> Result<Option<MailboxId>, Error> {
    let own = mailbox_at(ctx, address)?;
    match (own, ending(address)) {
        (None, Some(ending)) => mailbox_at(ctx, ending),
        (own, _) => Ok(own),
    }
}

/// The ending's mailbox that this one appeared under.
pub(crate) fn within(ctx: &QueryCtx, mailbox: MailboxId) -> Result<Option<MailboxId>, Error> {
    Ok(NAMES.get(ctx, &mailbox)?.map(|name| name.within))
}

/// The mailbox whose readers, key and conversation this one goes by.
pub(crate) fn home(ctx: &QueryCtx, mailbox: MailboxId) -> Result<MailboxId, Error> {
    Ok(within(ctx, mailbox)?.unwrap_or(mailbox))
}

pub(crate) fn has_its_own_readers(ctx: &QueryCtx, mailbox: MailboxId) -> Result<(), Error> {
    match within(ctx, mailbox)? {
        None => Ok(()),
        Some(within) => Err(wrong_state(format!(
            "mailbox {mailbox} goes by the readers and the key of mailbox {within}: name that one"
        ))),
    }
}

/// The mailbox of an address whose mail `taker` takes: its own, or a new one under the ending's.
pub(crate) fn of(ctx: &ExecCtx, address: &str, taker: MailboxId) -> Result<MailboxId, Error> {
    if mailbox_at(ctx, address)?.is_some() {
        return Ok(taker);
    }
    let mailbox = next_number(ctx)?;
    keep_address(ctx, address, mailbox)?;
    let row = NameRow {
        address: address.to_owned(),
        within: taker,
        opened: now(ctx),
        newest: None,
    };
    NAMES.put(ctx, &mailbox, &row);
    Ok(mailbox)
}

/// Puts an address first under its ending as its newest mail is kept.
pub(crate) fn moved(ctx: &ExecCtx, mail: &Mail) -> Result<(), Error> {
    let Some(mut name) = NAMES.get(ctx, &mail.mailbox)? else {
        return Ok(());
    };
    if let Some((before, _)) = name.newest {
        NAMED.remove(ctx, &(name.within, newest_first(before)));
    }
    NAMED.put(ctx, &(name.within, newest_first(mail.id)), &mail.mailbox);
    name.newest = Some((mail.id, mail.kept));
    NAMES.put(ctx, &mail.mailbox, &name);
    Ok(())
}

pub(crate) fn listed(
    ctx: &QueryCtx,
    ending: MailboxId,
    page: &PageRequest,
) -> Result<PageResponse<Open<Appeared>>, Error> {
    if is_closed(ctx, ending)? {
        return Ok(nothing(ctx));
    }
    let named = NAMED.range_of(ctx, &ending, page)?;
    named.try_map(|(_, mailbox)| {
        let row = NAMES.get(ctx, &mailbox)?;
        let row = row.ok_or_else(|| not_found(format!("there is no mailbox {mailbox}")))?;
        Ok(Open::from(Appeared {
            mailbox,
            address: row.address,
            opened: row.opened,
            newest: row.newest.map_or(row.opened, |(_, kept)| kept),
        }))
    })
}
