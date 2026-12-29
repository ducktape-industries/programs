//! The notice of a new mail, one a thread: told to each reader of its mailbox who has not seen it,
//! and taken back once they have, or once somebody answered or put the thread away. Its words name the
//! address alone. Beside them it carries the mail's envelope as it is sealed, which their device opens.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx};
use abi::open::{Later, Open};
use notifications_contract::{
    Actor, Change, Drawn, Object, Op as Notifications, Reason, Relation, Report, Said, Sealed,
    Strength, Words, WordsAsk, for_the_seat, seated,
};

use crate::later::PAGE;
use crate::mailboxes::row;
use crate::mails::{seen_by, standing};
use crate::names::home;
use crate::state::{LEFT, NOTED, THREADS, ThreadRow};
use crate::{Mail, MailboxId, Noted, Query, Reply, THREAD, ThreadId};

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
    let ask = WordsAsk::of(|change| Query::Drawn { change }, &Reply::Drawn(None))?;
    let op = Notifications::ReportDrawn { report, ask };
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
    let noted = (home(ctx, thread.mailbox)?, id);
    match told.is_empty() {
        true => NOTED.remove(ctx, &noted),
        false => NOTED.insert(ctx, &noted),
    }
    THREADS.put(ctx, &id, &thread);
    Ok(())
}

pub(crate) fn withdrawn(ctx: &ExecCtx, id: ThreadId, thread: &ThreadRow) -> Result<(), Error> {
    NOTED.remove(ctx, &(home(ctx, thread.mailbox)?, id));
    report(ctx, id, &mut thread.clone(), &[])
}

/// Takes back what stands for somebody who left the mailbox, on a page of its threads after `told_to`.
pub(crate) fn tell_over(ctx: &ExecCtx, mailbox: MailboxId, told_to: ThreadId) -> Result<(), Error> {
    let after = NOTED.key(&(mailbox, told_to));
    let page = NOTED.prefix_of(&mailbox).after(after).limit(PAGE);
    let page = NOTED.scan(ctx, page)?;
    for (_, id) in &page {
        if standing(ctx, *id)?.is_some() {
            told(ctx, *id, Moved::Same)?;
        }
    }
    match page.get(PAGE as usize - 1) {
        Some((_, last)) => LEFT.put(ctx, &mailbox, last),
        None => LEFT.remove(ctx, &mailbox),
    }
    Ok(())
}

fn thread_of(ctx: &QueryCtx, change: &Change) -> Result<Option<(ThreadId, ThreadRow)>, Error> {
    for_the_seat(ctx)?;
    let object = &change.source.object;
    let named = object.id().parse::<ThreadId>().ok();
    let Some(id) = named.filter(|_| object.kind() == THREAD) else {
        return Ok(None);
    };
    Ok(standing(ctx, id)?.map(|thread| (id, thread)))
}

pub(crate) fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Words>, Error> {
    let Some((id, thread)) = thread_of(ctx, change)? else {
        return Ok(None);
    };
    said_of(ctx, id, &thread).map(Some)
}

pub(crate) fn drawn(ctx: &QueryCtx, change: &Change) -> Result<Option<Open<Drawn>>, Error> {
    let Some((id, thread)) = thread_of(ctx, change)? else {
        return Ok(None);
    };
    let words = said_of(ctx, id, &thread)?;
    let sealed = match thread.newest_in {
        Some(mail) => Some(noted(ctx, crate::mails::kept(ctx, mail)?)?),
        None => None,
    };
    let said = Said {
        by: None,
        room: None,
        text: words.body.clone(),
        picture: None,
        answer: None,
        sealed: Later(sealed),
    };
    Ok(Some(Open::from(Drawn {
        words: Open::from(words),
        said: Some(Open::from(said)),
        thread: Later(None),
    })))
}

fn noted(ctx: &QueryCtx, mail: Mail) -> Result<Sealed, Error> {
    let noted = Noted {
        mailbox: home(ctx, mail.mailbox)?,
        address: row(ctx, mail.mailbox)?.address,
        sealed: crate::Sealed {
            body: Vec::new(),
            ..mail.sealed
        },
    };
    Ok(Sealed {
        form: Noted::FORM.to_owned(),
        message: abi::encode(&noted),
    })
}

/// Filed under the mailbox, so a list holds one row of it however many threads are new, and opened at
/// the thread.
fn said_of(ctx: &QueryCtx, id: ThreadId, thread: &ThreadRow) -> Result<Words, Error> {
    let address = row(ctx, thread.mailbox)?.address;
    let words = |item: &[String]| {
        let (called, title) = (address.clone(), address.clone());
        Words::of(&ctx.env().program, item, called, title, "New mail".into())
    };
    let its_mailbox = thread.mailbox.to_string();
    let link = words(&[its_mailbox.clone(), id.to_string()]).link;
    Ok(Words {
        link,
        ..words(&[its_mailbox])
    })
}
