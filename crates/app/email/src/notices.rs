//! The notice of a new mail, one a thread: told to each reader of its mailbox who has not seen it,
//! and taken back once they have, or once somebody answered or put the thread away.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx};
use notifications_contract::{
    Actor, Change, Object, Op as Notifications, Reason, Relation, Report, Strength, Words,
    WordsAsk, for_the_seat, seated,
};

use crate::later::PAGE;
use crate::mailboxes::row;
use crate::mails::seen_by;
use crate::state::{LEFT, MAILBOXES, NOTED, THREADS, ThreadRow};
use crate::{MailboxId, Query, Reply, THREAD, ThreadId};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Moved {
    /// A mail came, so a reader who was told of an earlier one is told again.
    NewMail,
    /// Who still has something to see may have changed.
    Same,
}

fn still_to_see(
    ctx: &QueryCtx,
    id: ThreadId,
    thread: &ThreadRow,
) -> Result<Vec<AccountNumber>, Error> {
    let is_answered = thread.newest_out > thread.newest_in;
    let is_over = is_answered || thread.archived;
    if is_over {
        return Ok(Vec::new());
    }
    let mut left = Vec::new();
    for reader in row(ctx, thread.mailbox)?.readers {
        if seen_by(ctx, thread.mailbox, id, reader)? < thread.newest_in {
            left.push(reader);
        }
    }
    Ok(left)
}

fn report(
    ctx: &ExecCtx,
    id: ThreadId,
    thread: &mut ThreadRow,
    told: &[AccountNumber],
) -> Result<(), Error> {
    let Some(seat) = seated(ctx.env()) else {
        return Ok(());
    };
    thread.reported += 1;
    let relations = told.iter().map(|recipient| {
        let related = Relation {
            recipient: *recipient,
            reason: Reason::Report,
            detail: thread
                .newest_in
                .unwrap_or_default()
                .to_string()
                .into_bytes(),
        };
        related.noted(Some(Strength::Alert))
    });
    let report = Report {
        object: Object::new(THREAD, id.to_string())?,
        revision: thread.reported,
        actor: Actor::System,
        relations: relations.collect(),
        transfers: Vec::new(),
    };
    let ask = WordsAsk::of(|change| Query::Words { change }, &Reply::Words(None))?;
    let op = Notifications::ReportWorded { report, ask };
    ctx.emit(&seat, &op, ::program::Reply::None);
    Ok(())
}

pub(crate) fn told(ctx: &ExecCtx, id: ThreadId, moved: Moved) -> Result<(), Error> {
    let mut thread = crate::mails::thread(ctx, id)?;
    if moved == Moved::NewMail {
        report(ctx, id, &mut thread, &[])?;
    }
    let told = still_to_see(ctx, id, &thread)?;
    report(ctx, id, &mut thread, &told)?;
    let noted = (thread.mailbox, id);
    match told.is_empty() {
        true => NOTED.remove(ctx, &noted),
        false => NOTED.insert(ctx, &noted),
    }
    THREADS.put(ctx, &id, &thread);
    Ok(())
}

pub(crate) fn withdrawn(ctx: &ExecCtx, id: ThreadId, thread: &ThreadRow) -> Result<(), Error> {
    NOTED.remove(ctx, &(thread.mailbox, id));
    report(ctx, id, &mut thread.clone(), &[])
}

/// Takes back what stands for somebody who left the mailbox, on a page of its threads after `told_to`.
pub(crate) fn tell_over(ctx: &ExecCtx, mailbox: MailboxId, told_to: ThreadId) -> Result<(), Error> {
    let after = NOTED.key(&(mailbox, told_to));
    let page = NOTED.prefix_of(&mailbox).after(after).limit(PAGE);
    let page = NOTED.scan(ctx, page)?;
    for (_, id) in &page {
        told(ctx, *id, Moved::Same)?;
    }
    match page.get(PAGE as usize - 1) {
        Some((_, last)) => LEFT.put(ctx, &mailbox, last),
        None => LEFT.remove(ctx, &mailbox),
    }
    Ok(())
}

/// Filed under the mailbox, so a list holds one row of it however many threads are new, and opened at
/// the thread.
pub(crate) fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Words>, Error> {
    for_the_seat(ctx)?;
    let object = &change.source.object;
    let named = object.id().parse::<ThreadId>().ok();
    let Some(id) = named.filter(|_| object.kind() == THREAD) else {
        return Ok(None);
    };
    let Some(thread) = THREADS.get(ctx, &id)? else {
        return Ok(None);
    };
    let Some(mailbox) = MAILBOXES.get(ctx, &thread.mailbox)? else {
        return Ok(None);
    };
    let words = |item: &[String]| {
        let (called, title) = (mailbox.address.clone(), mailbox.address.clone());
        Words::of(&ctx.env().program, item, called, title, "New mail".into())
    };
    let its_mailbox = thread.mailbox.to_string();
    let link = words(&[its_mailbox.clone(), id.to_string()]).link;
    let words = Words {
        link,
        ..words(&[its_mailbox])
    };
    Ok(Some(words))
}
