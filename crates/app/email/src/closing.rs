//! An address closed for good: it is gone with the op, and what it held is cleared a page a run. Which
//! mails it had is known on, since what their carrier signed stands on the chain for anybody to send again.
use ::program::{Error, ExecCtx, QueryCtx};

use crate::discussed::follow;
use crate::later::{self, PAGE};
use crate::mailboxes::{decided_by_the_sender, given_up, row};
use crate::mails::{newest_first, take_out};
use crate::names::{home, within};
use crate::state::{
    CLOSED, FIRST, LEFT, LISTED, MAILBOXES, NAMED, NAMES, READING, TAGGED, THREADS,
};
use crate::upgrade::MOVES;
use crate::{ADDRESSES, MailboxId, PageResponse, apps, keys};

/// Whether a mailbox is closed, itself or with the ending it appeared under, and waits to be cleared.
pub(crate) fn is_closed(ctx: &QueryCtx, mailbox: MailboxId) -> Result<bool, Error> {
    Ok(CLOSED.has(ctx, &mailbox) || CLOSED.has(ctx, &home(ctx, mailbox)?))
}

/// A page of a closed mailbox, which holds nothing for anybody.
pub(crate) fn nothing<T>(ctx: &QueryCtx) -> PageResponse<T> {
    PageResponse {
        height: ctx.env().height,
        items: Vec::new(),
        next: None,
    }
}

/// The mailbox whose number an address's mails are known by, however often it was closed and opened
/// since: the first it had. One that is closed and not cleared yet has it in its own row still.
pub(crate) fn known_by(
    ctx: &QueryCtx,
    address: &str,
    mailbox: MailboxId,
) -> Result<MailboxId, Error> {
    let address = address.to_owned();
    if let Some(first) = FIRST.get(ctx, &address)? {
        return Ok(first);
    }
    Ok(ADDRESSES.get(ctx, &address)?.unwrap_or(mailbox))
}

/// Has an address's mails known on once its row is gone, or names another mailbox.
pub(crate) fn stays_known(ctx: &ExecCtx, address: &str, mailbox: MailboxId) -> Result<(), Error> {
    let first = known_by(ctx, address, mailbox)?;
    FIRST.put(ctx, &address.to_owned(), &first);
    Ok(())
}

pub(crate) fn close(ctx: &ExecCtx, mailbox: MailboxId) -> Result<(), Error> {
    let closed = row(ctx, mailbox)?;
    match within(ctx, mailbox)? {
        Some(ending) => {
            decided_by_the_sender(ctx, &row(ctx, ending)?.address, ending)?;
            close_name(ctx, mailbox)?;
        }
        None => {
            stays_known(ctx, &closed.address, mailbox)?;
            given_up(ctx, closed.address)?;
            MAILBOXES.remove(ctx, &mailbox);
            keys::closed(ctx, mailbox)?;
            for reader in closed.readers {
                READING.remove(ctx, &(reader, mailbox));
                follow(ctx, mailbox, reader, false);
                LEFT.put(ctx, &(reader, mailbox), &(0, 0));
            }
            CLOSED.insert(ctx, &mailbox);
        }
    }
    clear(ctx, mailbox)?;
    later::go_on(ctx)
}

/// Its row in `NAMES` goes last: the notices of its threads stand under the ending it names.
fn close_name(ctx: &ExecCtx, mailbox: MailboxId) -> Result<(), Error> {
    let Some(name) = NAMES.get(ctx, &mailbox)? else {
        return Ok(());
    };
    stays_known(ctx, &name.address, mailbox)?;
    let was_opened_since = ADDRESSES.get(ctx, &name.address)? != Some(mailbox);
    if !was_opened_since {
        ADDRESSES.remove(ctx, &name.address);
    }
    if let Some((newest, _)) = name.newest {
        NAMED.remove(ctx, &(name.within, newest_first(newest)));
    }
    CLOSED.insert(ctx, &mailbox);
    Ok(())
}

/// Clears a page of what a closed mailbox held: the addresses under an ending, each closed by itself,
/// then its threads, then the tags that placed a mail in one and what apps might send. Nothing goes while
/// an upgrade still lists the threads anew, or one that was not listed yet would stay.
pub(crate) fn clear(ctx: &ExecCtx, mailbox: MailboxId) -> Result<(), Error> {
    let all_are_listed = moves::are_done(ctx, MOVES)?;
    if !all_are_listed {
        return Ok(());
    }
    let names = NAMED.scan(ctx, NAMED.prefix_of(&mailbox).limit(PAGE))?;
    let threads = LISTED.scan(ctx, LISTED.prefix_of(&mailbox).limit(PAGE))?;
    if !names.is_empty() {
        for (_, name) in names {
            close_name(ctx, name)?;
        }
        return Ok(());
    }
    if !threads.is_empty() {
        return clear_threads(ctx, threads.into_iter().map(|(_, thread)| thread));
    }
    let tagged = TAGGED.scan(ctx, TAGGED.prefix_of(&mailbox).limit(PAGE))?;
    for (at, _) in &tagged {
        TAGGED.remove(ctx, at);
    }
    let has_more = apps::clear(ctx, mailbox)? | (tagged.len() == PAGE as usize);
    if !has_more {
        NAMES.remove(ctx, &mailbox);
        CLOSED.remove(ctx, &mailbox);
    }
    Ok(())
}

/// Takes out threads until they held a page of mails.
fn clear_threads(
    ctx: &ExecCtx,
    threads: impl Iterator<Item = crate::ThreadId>,
) -> Result<(), Error> {
    let mut mails = 0_u64;
    for id in threads {
        let Some(thread) = THREADS.get(ctx, &id)? else {
            continue;
        };
        take_out(ctx, id, &thread)?;
        mails += u64::from(thread.mails);
        if mails >= PAGE {
            break;
        }
    }
    Ok(())
}
