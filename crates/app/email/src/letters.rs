//! A letter on its way out: sent, its carrier told through egress a block later, taken once per
//! attempt, and what became of it. Nothing sends one again by itself, since no mail system knows a
//! letter it sent already.
use ::program::{Cause, Ctx, Error, ExecCtx, QueryCtx, invalid, stale, unauthorized, wrong_state};
use egress_contract::{Delivery, Op as Egress, Request, http};

use crate::mailboxes::{carrier_of, now, read_by_the_sender, row, takes_mail_under};
use crate::mails::{is_wrapped, keep, kept, kept_as, mail, tag, thread};
use crate::notices;
use crate::state::{MAILS, ON_THEIR_WAY};
use crate::{Mail, MailId, MailboxId, Op, Outcome, Sealed, Standing, ThreadId, Way, letter_path};

struct Out {
    attempt: u32,
    standing: Standing,
}

fn out(mail: &Mail) -> Result<Out, Error> {
    match &mail.way {
        Way::Out {
            attempt, standing, ..
        } => Ok(Out {
            attempt: *attempt,
            standing: standing.clone(),
        }),
        Way::In => Err(invalid(format!("mail {} came in", mail.id))),
    }
}

fn at_attempt(mail: &Mail, attempt: u32) -> Result<Standing, Error> {
    let out = out(mail)?;
    match out.attempt == attempt {
        true => Ok(out.standing),
        false => Err(stale(format!(
            "letter {} is at attempt {}, not {attempt}",
            mail.id, out.attempt
        ))),
    }
}

fn now_stands(ctx: &ExecCtx, mut mail: Mail, stands: Standing) {
    let is_on_its_way = matches!(stands, Standing::Waiting | Standing::Taken);
    match is_on_its_way {
        true => ON_THEIR_WAY.insert(ctx, &mail.id),
        false => ON_THEIR_WAY.remove(ctx, &mail.id),
    }
    if let Way::Out { standing, .. } = &mut mail.way {
        *standing = stands;
    }
    MAILS.put(ctx, &(mail.thread, mail.id), &mail);
}

fn wrapped_for_the_carrier(to_carrier: &[u8]) -> Result<(), Error> {
    match is_wrapped(to_carrier) {
        true => Ok(()),
        false => Err(invalid(
            "to_carrier is the content key wrapped to the carrier's X-Wing key",
        )),
    }
}

fn wake_next(ctx: &ExecCtx, mail: MailId, attempt: u32) -> Result<(), Error> {
    let wake = Op::Wake { mail, attempt };
    scheduler_contract::next_block(ctx, &ctx.env().program, &wake)
}

pub(crate) fn send(
    ctx: &ExecCtx,
    mailbox: MailboxId,
    answered: Option<ThreadId>,
    sealed: Sealed,
    to_carrier: Vec<u8>,
) -> Result<(), Error> {
    let (by, mailbox_row) = read_by_the_sender(ctx, mailbox)?;
    if let Some(sent) = kept_as(ctx, &mailbox_row.address, mailbox, sealed.id)? {
        ctx.set_return_data(abi::encode(&sent));
        return Ok(());
    }
    wrapped_for_the_carrier(&to_carrier)?;
    takes_mail_under(ctx, &mailbox_row, sealed.key)?;
    if let Some(answered) = answered {
        let is_of_the_mailbox = thread(ctx, answered)?.mailbox == mailbox;
        if !is_of_the_mailbox {
            return Err(invalid(format!(
                "thread {answered} is not one of {}'s",
                mailbox_row.address
            )));
        }
    }
    let attempt = 1;
    let way = Way::Out {
        by,
        attempt,
        standing: Standing::Waiting,
        to_carrier,
    };
    let letter = keep(ctx, &mailbox_row.address, mailbox, answered, way, sealed)?;
    ON_THEIR_WAY.insert(ctx, &letter.id);
    ctx.set_return_data(abi::encode(&letter.id));
    wake_next(ctx, letter.id, attempt)?;
    notices::told(ctx, letter.thread, notices::Moved::Same)
}

pub(crate) fn send_again(ctx: &ExecCtx, id: MailId, wrapped: Vec<u8>) -> Result<(), Error> {
    let mut letter = kept(ctx, id)?;
    read_by_the_sender(ctx, letter.mailbox)?;
    wrapped_for_the_carrier(&wrapped)?;
    let went = matches!(out(&letter)?.standing, Standing::Sent { .. });
    if went {
        return Err(wrong_state(format!("letter {id} went out")));
    }
    let mut next = 0;
    if let Way::Out {
        attempt,
        to_carrier,
        ..
    } = &mut letter.way
    {
        *attempt += 1;
        *to_carrier = wrapped;
        next = *attempt;
    }
    now_stands(ctx, letter, Standing::Waiting);
    wake_next(ctx, id, next)
}

pub(crate) fn taken_next(ctx: &QueryCtx, id: MailId, attempt: u32) -> Result<Mail, Error> {
    let letter = kept(ctx, id)?;
    match at_attempt(&letter, attempt)? {
        Standing::Waiting => Ok(letter),
        other => Err(wrong_state(format!(
            "letter {id} waits for no carrier at attempt {attempt}: {other:?}"
        ))),
    }
}

pub(crate) fn took(ctx: &ExecCtx, id: MailId, attempt: u32) -> Result<(), Error> {
    let letter = taken_next(ctx, id, attempt)?;
    now_stands(ctx, letter, Standing::Taken);
    Ok(())
}

pub(crate) fn ends_next(ctx: &QueryCtx, id: MailId, attempt: u32) -> Result<Mail, Error> {
    let letter = kept(ctx, id)?;
    match at_attempt(&letter, attempt)? {
        Standing::Taken | Standing::Unknown => Ok(letter),
        other => Err(wrong_state(format!(
            "letter {id} is with no carrier at attempt {attempt}: {other:?}"
        ))),
    }
}

pub(crate) fn went(ctx: &ExecCtx, id: MailId, attempt: u32, how: Outcome) -> Result<(), Error> {
    let letter = ends_next(ctx, id, attempt)?;
    let stands = match how {
        Outcome::Sent { own } => {
            tag(ctx, letter.mailbox, own, letter.thread)?;
            Standing::Sent { at: now(ctx) }
        }
        Outcome::Refused { why } => Standing::Refused { why },
        Outcome::NotOpened => Standing::NotTaken,
    };
    now_stands(ctx, letter, stands);
    Ok(())
}

fn by_its_own_run(ctx: &ExecCtx) -> Result<(), Error> {
    let env = ctx.env();
    let is_scheduled = matches!(env.cause, Cause::Scheduled { .. });
    let is_its_own = is_scheduled && ctx.sent_by_program(&env.program)?;
    match is_its_own {
        true => Ok(()),
        false => Err(unauthorized("Wake is the program's own scheduled run")),
    }
}

fn waits(ctx: &QueryCtx, id: MailId, attempt: u32) -> Result<Option<Mail>, Error> {
    let letter = mail(ctx, id)?;
    let still =
        |letter: &Mail| at_attempt(letter, attempt).is_ok_and(|now| now == Standing::Waiting);
    Ok(letter.filter(still))
}

pub(crate) async fn wake(ctx: Ctx, id: MailId, attempt: u32) -> Result<(), Error> {
    by_its_own_run(&ctx)?;
    let Some(letter) = waits(&ctx, id, attempt)? else {
        return Ok(());
    };
    let address = row(&ctx, letter.mailbox)?.address;
    let ask = Egress::Request {
        request: Request::Http {
            service: carrier_of(&ctx, &address)?.service,
            head: http::Head {
                method: http::Method::Post,
                target: letter_path(id, attempt),
                headers: Vec::new(),
            },
            body: Vec::new(),
        },
        delivery: Delivery::Whole,
        wait: None,
    };
    let egress = ctx.env().role(abi::role::EGRESS)?.clone();
    let _its_run_is_over = ctx.call_raw(egress, abi::encode(&ask)).await;
    let Some(letter) = mail(&ctx, id)? else {
        return Ok(());
    };
    match at_attempt(&letter, attempt) {
        Ok(Standing::Waiting) => now_stands(&ctx, letter, Standing::NotTaken),
        Ok(Standing::Taken) => now_stands(&ctx, letter, Standing::Unknown),
        _ => {}
    }
    Ok(())
}

/// A new code of the program cuts off the runs that waited for a carrier: a letter nobody took is
/// told of again, and what became of a taken one is unknown until its carrier says.
pub(crate) fn cut_off(ctx: &ExecCtx) -> Result<(), Error> {
    for id in ON_THEIR_WAY.all(ctx)? {
        let Some(letter) = mail(ctx, id)? else {
            continue;
        };
        let out = out(&letter)?;
        match out.standing {
            Standing::Taken => now_stands(ctx, letter, Standing::Unknown),
            _ => wake_next(ctx, id, out.attempt)?,
        }
    }
    Ok(())
}
