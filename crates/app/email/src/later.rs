//! What an op leaves to runs of their own, a page a run, in the network's one line of work nobody
//! waits for: the mails of a long thread somebody deleted, what a closed address held, the notices that
//! stood for somebody as they left an address.
use ::program::{Error, ExecCtx, QueryCtx};

use crate::state::{CLOSED, DELETED, LEFT};
use crate::{AccountNumber, MailboxId, Op, PageRequest, ThreadId};
use crate::{closing, mails, notices};

/// How many mails, or threads, one run goes through.
pub(crate) const PAGE: u64 = 25;

enum Owed {
    Mails(ThreadId),
    Closed(MailboxId),
    Notices((AccountNumber, MailboxId), (MailboxId, ThreadId)),
}

fn owed(ctx: &QueryCtx) -> Result<Option<Owed>, Error> {
    let first = PageRequest::first(1);
    if let Some(thread) = DELETED.range(ctx, &first)?.items.pop() {
        return Ok(Some(Owed::Mails(thread)));
    }
    if let Some(mailbox) = CLOSED.range(ctx, &first)?.items.pop() {
        return Ok(Some(Owed::Closed(mailbox)));
    }
    let left = LEFT.range(ctx, &first)?.items.pop();
    Ok(left.map(|(left, told_to)| Owed::Notices(left, told_to)))
}

/// Books the next page where one is owed.
pub(crate) fn go_on(ctx: &ExecCtx) -> Result<(), Error> {
    if owed(ctx)?.is_some() {
        scheduler_contract::again_in_turn(ctx, &Op::CarryOn);
    }
    Ok(())
}

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    match owed(ctx)? {
        Some(Owed::Mails(thread)) => mails::clear(ctx, thread)?,
        Some(Owed::Closed(mailbox)) => closing::clear(ctx, mailbox)?,
        Some(Owed::Notices(left, told_to)) => notices::tell_over(ctx, left, told_to)?,
        None => {}
    }
    go_on(ctx)
}
