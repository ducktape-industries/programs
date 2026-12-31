//! A letter an app asked for, until its carrier wrote it: the app names words that stand approved and hands
//! over what a device sealed, and the carrier, the one that can open it, fills them in. From then on it is a
//! letter as any other (`letters.rs`), and how that one ends is told to the app that waits for it.
use ::program::{Ctx, Error, ExecCtx, QueryCtx, code, invalid, stale, wrong_state};
use abi::role::halo::http;
use awaits_role::{Ending, Ends as _, WorkEnd};
use egress_trait::Request;
use email_trait::Sealing;
use pending_trait::Delivery;

use crate::apps::{self, Sends, approved, asking, not_approved, sends_from};
use crate::closing::known_by;
use crate::letters::{self, by_its_own_run, wrapped_for_the_carrier};
use crate::mailboxes::{carrier_of, now, row, shown};
use crate::mails::{keep, kept, kept_as, put_away};
use crate::state::{ASKED, ApprovedRow, AskedRow, BEGUN, MADE, MadeRow, PROGRAMS};
use crate::{
    FILLING, ID, LETTER_FORM, Mail, MailId, MailboxId, Op, Sealed, SealedWith, Slip, Standing,
    ToWrite, Way, Writing, WrittenFor, asked_path,
};
use crate::{keys, mails};

/// What names a letter an app asked for, as each mail is kept once by: the mailbox that its address's mails
/// are known by, and the id it was sealed under.
pub(crate) type AskedAs = (MailboxId, [u8; ID]);

fn end(ctx: &ExecCtx, asked: &AskedAs, end: WorkEnd) -> Result<(), Error> {
    ctx.end(asked, end)
}

fn not_sent(why: &str) -> WorkEnd {
    WorkEnd::failed(format!("The email did not go out: {why}."))
}

fn sealed_again(name: &str) -> Error {
    stale(format!(
        "this letter was begun in earlier words called {name:?}, and one letter is written in one wording alone: seal a new one"
    ))
}

fn of_another() -> Error {
    stale(
        "a letter of this id was begun by another app or in other words, or was deleted since: seal a new one",
    )
}

fn well_made(slip: &Slip) -> Result<(), Error> {
    wrapped_for_the_carrier(&slip.to_carrier)?;
    match slip.filling.len() > FILLING {
        true => Err(invalid(format!(
            "what a letter is filled with takes {FILLING} bytes sealed at most"
        ))),
        false => Ok(()),
    }
}

pub(crate) fn send(ctx: &ExecCtx, letter: email_trait::Letter) -> Result<(), Error> {
    let program = asking(ctx)?;
    let from = sends_from(ctx, &letter.from)?;
    let slip: Slip = abi::decode(&letter.sealed).map_err(|_| {
        invalid(format!(
            "sealed is no letter of the form {LETTER_FORM}: a device seals it with what Sealing answers"
        ))
    })?;
    let asked = (known_by(ctx, &from.address, from.mailbox)?, slip.id);
    let app = PROGRAMS.stored(ctx, &program)?;
    let is_this = |of: &str, words: &str| (of == app.as_str()) & (words == letter.words);
    if let Some(row) = ASKED.get(ctx, &asked)? {
        return match is_this(&row.program, &row.words) {
            true => ctx.ending(Ending::later(&asked, None)),
            false => Err(of_another()),
        };
    }
    let stands = approved(ctx, from.mailbox, &program, &letter.words)?;
    let stands = stands.ok_or_else(|| not_approved(&program, &letter.words, &from.address))?;
    if let Some(mail) = kept_as(ctx, &from.address, from.mailbox, slip.id)? {
        let made = MADE.get(ctx, &mail)?;
        let made = made.filter(|made| is_this(&made.program, &made.words));
        let made = made.ok_or_else(of_another)?;
        return goes_on(ctx, &from, &program, (mail, made), &stands, &asked);
    }
    well_made(&slip)?;
    keys::was_sealed(ctx, from.mailbox, &slip)?;
    let is_of_other_words = BEGUN
        .get(ctx, &asked)?
        .is_some_and(|begun| begun != stands.number);
    if is_of_other_words {
        return Err(sealed_again(&letter.words));
    }
    apps::count_one(ctx, &from, &program)?;
    let row = AskedRow {
        mailbox: from.mailbox,
        program: app,
        words: letter.words,
        approval: stands.number,
        by: ctx.sender_account()?,
        slip,
        at: now(ctx),
    };
    BEGUN.put(ctx, &asked, &stands.number);
    ASKED.put(ctx, &asked, &row);
    wake_next(ctx, &asked)?;
    ctx.ending(Ending::later(&asked, None))
}

/// A letter that was written already and that its app asks for again: nothing new, but where it is known
/// not to have gone out.
fn goes_on(
    ctx: &ExecCtx,
    from: &Sends,
    program: &str,
    (id, made): (MailId, MadeRow),
    stands: &ApprovedRow,
    asked: &AskedAs,
) -> Result<(), Error> {
    let letter = kept(ctx, id)?;
    let Way::Out { standing, .. } = &letter.way else {
        return Err(wrong_state("a mail of this id came in"));
    };
    match standing {
        Standing::Sent { .. } => ctx.ending(Ending::Now),
        Standing::Waiting | Standing::Taken => ctx.ending(Ending::later(asked, None)),
        Standing::Unknown => Err(wrong_state(format!(
            "whether letter {id} went out is not known, so sending it again may bring it twice: a reader of {} does that where it has to be (SendAgain)",
            from.address
        ))),
        Standing::NotTaken | Standing::Refused { .. } => {
            if made.approval != stands.number {
                return Err(sealed_again(&made.words));
            }
            apps::count_one(ctx, from, program)?;
            let attempt = letters::once_more(ctx, letter, None)?;
            MADE.put(ctx, &id, &MadeRow { attempt, ..made });
            ctx.ending(Ending::later(asked, None))
        }
    }
}

fn wake_next(ctx: &ExecCtx, (mailbox, id): &AskedAs) -> Result<(), Error> {
    let wake = Op::WakeAsked {
        mailbox: *mailbox,
        id: *id,
    };
    scheduler_role::next_block(ctx, &ctx.env().program, &wake)
}

/// The words a letter was asked for in, while they stand as they did.
fn still_approved(ctx: &QueryCtx, asked: &AskedRow) -> Result<Option<ApprovedRow>, Error> {
    let stands = approved(ctx, asked.mailbox, &asked.program, &asked.words)?;
    Ok(stands.filter(|stands| stands.number == asked.approval))
}

pub(crate) fn to_write(ctx: &QueryCtx, asked: AskedAs) -> Result<Option<ToWrite>, Error> {
    let Some(row) = ASKED.get(ctx, &asked)? else {
        return Ok(None);
    };
    let Some(stands) = still_approved(ctx, &row)? else {
        return Ok(None);
    };
    let Some(mailbox) = shown(ctx, row.mailbox)?.and_then(|mailbox| mailbox.read()) else {
        return Ok(None);
    };
    let env = ctx.env();
    Ok(Some(ToWrite {
        network: env.chain_id.clone(),
        program: env.program.to_string(),
        address: mailbox.address,
        apps: PROGRAMS.every_id(ctx, &row.program)?,
        words: stands.words,
        slip: row.slip,
    }))
}

pub(crate) async fn wake(ctx: Ctx, asked: AskedAs) -> Result<(), Error> {
    by_its_own_run(&ctx)?;
    let Some(row) = ASKED.get(&ctx, &asked)? else {
        return Ok(());
    };
    let no_more = "its words were changed or taken back before it was written";
    let (true, Some(mailbox)) = (
        still_approved(&ctx, &row)?.is_some(),
        shown(&ctx, row.mailbox)?.and_then(|mailbox| mailbox.read()),
    ) else {
        ASKED.remove(&ctx, &asked);
        return end(&ctx, &asked, not_sent(no_more));
    };
    let ask = Request {
        service: carrier_of(&ctx, &mailbox.address)?.service,
        head: http::Head {
            method: http::Method::Post,
            target: asked_path(asked.0, &asked.1),
            headers: Vec::new(),
        },
        body: Vec::new(),
        delivery: Delivery::Whole,
    };
    let _its_run_is_over = egress_trait::request(&ctx, ask).await;
    let is_unwritten = ASKED.get(&ctx, &asked)?.is_some_and(|now| now.at == row.at);
    if !is_unwritten {
        return Ok(());
    }
    let why = match still_approved(&ctx, &row)? {
        Some(_) => "the mail server of its domain could not be reached, or did not answer",
        None => no_more,
    };
    ASKED.remove(&ctx, &asked);
    end(&ctx, &asked, not_sent(why))
}

/// The address whose carrier says it wrote a letter.
pub(crate) fn address_of(ctx: &QueryCtx, asked: &AskedAs) -> Result<String, Error> {
    Ok(row(ctx, waiting(ctx, asked)?.mailbox)?.address)
}

pub(crate) fn waiting(ctx: &QueryCtx, asked: &AskedAs) -> Result<AskedRow, Error> {
    ASKED
        .get(ctx, asked)?
        .ok_or_else(|| wrong_state("no letter an app asked for waits to be written under this id"))
}

pub(crate) fn wrote(ctx: &ExecCtx, asked: AskedAs, how: Writing) -> Result<(), Error> {
    let row = waiting(ctx, &asked)?;
    ASKED.remove(ctx, &asked);
    let is_approved = still_approved(ctx, &row)?.is_some();
    match how {
        Writing::NotWritten { why } => {
            BEGUN.remove(ctx, &asked);
            end(ctx, &asked, not_sent(&why.said()))
        }
        Writing::Written { .. } if !is_approved => {
            let why = "its words were changed or taken back as it was written";
            end(ctx, &asked, not_sent(why))
        }
        Writing::Written {
            envelope,
            body,
            size,
        } => {
            let AskedRow {
                mailbox,
                program,
                words,
                approval,
                by,
                slip,
                ..
            } = row;
            let address = self::row(ctx, mailbox)?.address;
            let sealed = Sealed {
                id: slip.id,
                key: slip.key,
                content: slip.content,
                envelope,
                body,
                size,
            };
            let way = Way::Out {
                by,
                attempt: 1,
                standing: Standing::Waiting,
                to_carrier: slip.to_carrier,
            };
            let letter = keep(ctx, &address, mailbox, None, way, sealed)?;
            put_away(ctx, letter.thread, true)?;
            let made = MadeRow {
                program,
                words,
                asked,
                approval,
                attempt: 1,
            };
            MADE.put(ctx, &letter.id, &made);
            BEGUN.remove(ctx, &asked);
            letters::on_its_way(ctx, letter.id, 1)
        }
    }
}

/// Refused where an app's letter is about to go whose words nobody lets go any more. One that a reader sent
/// again themselves goes: that is a person's letter.
pub(crate) fn may_go(ctx: &QueryCtx, letter: &Mail, attempt: u32) -> Result<(), Error> {
    let made = MADE.get(ctx, &letter.id)?;
    let Some(made) = made.filter(|made| made.attempt == attempt) else {
        return Ok(());
    };
    let stands = approved(ctx, letter.mailbox, &made.program, &made.words)?;
    match stands.filter(|stands| stands.number == made.approval) {
        Some(_) => Ok(()),
        None => {
            let address = row(ctx, letter.mailbox)?.address;
            let program = PROGRAMS.now(ctx, &made.program)?;
            Err(not_approved(&program, &made.words, &address))
        }
    }
}

/// Tells an app that waits for its letter what became of it, once that is known.
pub(crate) fn stands(ctx: &ExecCtx, letter: &Mail, standing: &Standing) -> Result<(), Error> {
    let Some(made) = MADE.get(ctx, &letter.id)? else {
        return Ok(());
    };
    let ended = match standing {
        Standing::Waiting | Standing::Taken => return Ok(()),
        Standing::Sent { .. } => WorkEnd::done("The email went out."),
        Standing::Refused { .. } => not_sent("the mail service refused it"),
        Standing::NotTaken => match may_go(ctx, letter, made.attempt) {
            Ok(()) => not_sent("the mail server of its domain could not be reached"),
            Err(_) => not_sent("its words were changed or taken back before it left"),
        },
        Standing::Unknown => {
            WorkEnd::failed("The mail server was lost as it sent the email, so it may have gone.")
        }
    };
    end(ctx, &made.asked, ended)
}

/// What is left of an app's letter goes with the letter.
pub(crate) fn deleted(ctx: &ExecCtx, letter: MailId) -> Result<(), Error> {
    let Some(made) = MADE.get(ctx, &letter)? else {
        return Ok(());
    };
    MADE.remove(ctx, &letter);
    let why = "The email was deleted before anybody knew whether it went out.";
    end(ctx, &made.asked, WorkEnd::withdrawn(why))
}

pub(crate) fn written_for(ctx: &QueryCtx, letter: MailId) -> Result<Option<WrittenFor>, Error> {
    let stands = mails::mail(ctx, letter)?.is_some();
    let made = MADE.get(ctx, &letter)?.filter(|_| stands);
    made.map(|made| {
        Ok(WrittenFor {
            program: PROGRAMS.now(ctx, &made.program)?,
            words: made.words,
        })
    })
    .transpose()
}

pub(crate) fn sealing(ctx: &QueryCtx, from: &str) -> Result<Option<Sealing>, Error> {
    let from = match sends_from(ctx, from) {
        Ok(from) => from,
        Err(none) if none.code == code::NOT_FOUND => return Ok(None),
        Err(refused) => return Err(refused),
    };
    let mailbox = shown(ctx, from.mailbox)?.and_then(|mailbox| mailbox.read());
    let Some(under) = mailbox.and_then(|mailbox| mailbox.under.0) else {
        return Ok(None);
    };
    let env = ctx.env();
    let with = SealedWith {
        network: env.chain_id.clone(),
        program: env.program.to_string(),
        opens: carrier_of(ctx, &from.address)?.opens,
        address: from.address,
        mailbox: from.mailbox,
        under,
    };
    Ok(Some(Sealing {
        form: LETTER_FORM.to_owned(),
        with: abi::encode(&with),
    }))
}

/// A new code of the program cuts off the runs that waited for a carrier to write a letter: each is told of
/// again.
pub(crate) fn cut_off(ctx: &ExecCtx) -> Result<(), Error> {
    let asked = ASKED.all(ctx)?.into_iter();
    asked
        .map(|(at, _)| at)
        .try_for_each(|at| wake_next(ctx, &at))
}
