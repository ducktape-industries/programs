//! email's door: a node that places email answers a carrier's plain HTTP requests on lane
//! ducktape-industries/email/mail: what an address's mail is sealed to, a letter an app asked for
//! that the carrier has still to write, and what the carrier says under its signature, with a mail's
//! body or a letter's beside it.
mod hosted;
#[cfg(test)]
mod tests;

use std::ops::Range;

use abi::BlobId;
use abi::role::halo::{Arrived, Event, Heads, HttpAsked};
use email::{
    Handed, ID, LANE, MAILBOX_PATH, Mail, Mailbox, MailboxId, OpenMailbox, PROGRAM, Query, Reply,
    SAID_PATH, SEALED_PART, SEALING_PATH, Said, Sealing, Signed, Statement, Taking, To, ToWrite,
    Way, Writing, framed, told_asked, unframed,
};
use encryption_role::{KEY_BEHIND, NO_KEY};
use halo_http::{Answer, percent_decoded};
use program::{
    Awaiting, Ctx, Error, Placed, Program, QueryCtx, code, unexpected_reply, wrong_state,
};

/// Every body its node put and did not live to let go of. One that a mail is being brought with as
/// the door starts goes too, and that mail is refused for now, so its sender's server brings it again.
const LEFT_BEHIND: Range<u64> = 0..u64::MAX;

pub struct Door;

impl Program for Door {
    const NAME: &'static str = PROGRAM;
    type Op = Event;
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl Placed for Door {
    const HEADS: Heads = Heads::None;
}

impl Awaiting for Door {
    async fn execute(ctx: Ctx, event: Event) -> Result<(), Error> {
        match event {
            Event::Placed { .. } => {
                halo_role::placed_opens(&ctx, &[LANE], &email::Op::OpenLanes).await?;
                hosted::release(&ctx, LEFT_BEHIND).await
            }
            Event::Lane {
                lane,
                arrived: Arrived::Http { stream, asked },
            } if lane == LANE => {
                let body = halo_http::body(&ctx, stream).await?;
                let answer = match served(&ctx, &asked, &body).await {
                    Ok(answer) => answer,
                    Err(refused) => refusal(&refused),
                };
                halo_http::answer(&ctx, stream, answer).await
            }
            Event::Head { .. }
            | Event::Unfinished { .. }
            | Event::Lane { .. }
            | Event::Seeded { .. }
            | Event::Changed { .. }
            | Event::Cut { .. }
            | Event::Unanswered { .. } => Ok(()),
        }
    }
}

fn plain(status: u16, said: &str) -> Answer {
    Answer::typed(
        status,
        "text/plain; charset=utf-8",
        said.as_bytes().to_vec(),
    )
}

fn refusal(refused: &Error) -> Answer {
    let status = match refused.code.as_str() {
        code::INVALID_INPUT => 400,
        code::UNAUTHORIZED => 403,
        code::NOT_FOUND => 404,
        code::STALE | code::WRONG_STATE | KEY_BEHIND | NO_KEY => 409,
        _ => 503,
    };
    plain(status, &refused.message)
}

async fn served(ctx: &Ctx, asked: &HttpAsked, body: &[u8]) -> Result<Answer, Error> {
    let method = asked.method.to_ascii_uppercase();
    let after = |path: &str| asked.path.strip_prefix(path).map(percent_decoded);
    match (method.as_str(), asked.path.as_str()) {
        ("GET", path) => match (after(SEALING_PATH), after(MAILBOX_PATH), told_asked(path)) {
            (Some(address), _, _) => sealing(ctx, &address).await,
            (None, Some(address), _) => mailbox(ctx, &address).await,
            (None, None, Some(asked)) => to_write(ctx, asked).await,
            (None, None, None) => Ok(Answer::empty(404)),
        },
        ("POST", SAID_PATH) => said(ctx, body).await,
        _ => Ok(Answer::empty(404)),
    }
}

fn newer() -> Error {
    wrong_state("the row is of a newer email than this door")
}

async fn takes(ctx: &Ctx, address: &str) -> Result<Option<Mailbox>, Error> {
    let asked = Query::Takes {
        address: address.to_owned(),
    };
    let found = match hosted::email(ctx, &asked).await? {
        Reply::Mailbox(found) => found,
        other => return Err(unexpected_reply(PROGRAM, "Takes", &other)),
    };
    let Some(found) = found else {
        return Ok(None);
    };
    let mailbox: Mailbox = found.read().ok_or_else(newer)?;
    match mailbox.taking {
        Taking::Mail => Ok(Some(mailbox)),
        Taking::NotYet | Taking::NewKeyOwed => Err(Error::new(
            code::NOT_YET,
            "the mailbox waits for a reader's device to make its key",
        )),
    }
}

async fn sealing(ctx: &Ctx, address: &str) -> Result<Answer, Error> {
    let Some(mailbox) = takes(ctx, address).await? else {
        return Ok(bytes(abi::encode(&None::<Sealing>)));
    };
    let env = ctx.env();
    let home = mailbox.home();
    let to = match (mailbox.under.0, mailbox.key) {
        (Some(under), _) => To::Under(under),
        (None, Some(key)) => To::Key {
            key: key.n,
            public: key.public,
        },
        (None, None) => return Err(newer()),
    };
    let sealing = Sealing {
        network: env.chain_id.clone(),
        program: env.program.to_string(),
        mailbox: home,
        to,
    };
    Ok(bytes(abi::encode(&Some(sealing))))
}

async fn mailbox(ctx: &Ctx, address: &str) -> Result<Answer, Error> {
    let Some(mailbox) = takes(ctx, address).await? else {
        return Ok(bytes(abi::encode(&None::<OpenMailbox>)));
    };
    let key = mailbox.key.filter(|_| mailbox.under.0.is_none());
    let Some(key) = key else {
        return Ok(plain(
            503,
            "this carrier is from before the keys that mail is sealed to now: put it up again",
        ));
    };
    let env = ctx.env();
    let open = OpenMailbox {
        network: env.chain_id.clone(),
        program: env.program.to_string(),
        mailbox: mailbox.id,
        key: key.n,
        public: key.public,
    };
    Ok(bytes(abi::encode(&Some(open))))
}

async fn to_write(ctx: &Ctx, (mailbox, id): (MailboxId, [u8; ID])) -> Result<Answer, Error> {
    let found = match hosted::email(ctx, &Query::ToWrite { mailbox, id }).await? {
        Reply::ToWrite(found) => found,
        other => return Err(unexpected_reply(PROGRAM, "ToWrite", &other)),
    };
    let letter: Option<ToWrite> = match found {
        Some(found) => Some(found.read().ok_or_else(newer)?),
        None => None,
    };
    Ok(bytes(abi::encode(&letter)))
}

fn bytes(body: Vec<u8>) -> Answer {
    Answer::typed(200, "application/octet-stream", body)
}

async fn said(ctx: &Ctx, body: &[u8]) -> Result<Answer, Error> {
    let read = unframed::<Signed>(body);
    let Some((signed, parts)) = read else {
        return Ok(plain(400, "the body is no signed statement"));
    };
    let Ok(statement) = abi::decode::<Statement>(&signed.statement) else {
        return Ok(plain(400, "the statement does not read"));
    };
    if !wanted(ctx, &signed).await? {
        return Ok(Answer::empty(200));
    }
    match statement.said {
        Said::Came { sealed, .. } | Said::CameTo { sealed, .. } => {
            with_its_body(ctx, signed, &sealed.body, parts).await
        }
        Said::Wrote { how, .. } => {
            let body = match how {
                Writing::Written { body, .. } => body,
                Writing::NotWritten { .. } => Vec::new(),
            };
            with_its_body(ctx, signed, &body, parts).await
        }
        Said::Took { mail, .. } => {
            hosted::land(ctx, &email::Op::Said { signed }).await?;
            handed(ctx, mail).await
        }
        Said::Went { .. } => {
            hosted::land(ctx, &email::Op::Said { signed }).await?;
            Ok(Answer::empty(200))
        }
    }
}

async fn wanted(ctx: &Ctx, signed: &Signed) -> Result<bool, Error> {
    let asked = Query::Wanted {
        signed: signed.clone(),
    };
    match hosted::email(ctx, &asked).await? {
        Reply::Wanted(wanted) => Ok(wanted),
        other => Err(unexpected_reply(PROGRAM, "Wanted", &other)),
    }
}

/// Lands a statement that names a body, once that body, brought beside it, is on the network.
async fn with_its_body(
    ctx: &Ctx,
    signed: Signed,
    body: &[BlobId],
    parts: &[u8],
) -> Result<Answer, Error> {
    let parts: Vec<_> = parts.chunks(SEALED_PART).map(<[u8]>::to_vec).collect();
    if parts.is_empty() {
        hosted::land(ctx, &email::Op::Said { signed }).await?;
        return Ok(Answer::empty(200));
    }
    let (bundle, put) = hosted::put(ctx, parts).await?;
    let kept = match put == body {
        true => hosted::land(ctx, &email::Op::Said { signed })
            .await
            .map(|()| Answer::empty(200)),
        false => Ok(plain(400, "the body is not the one the statement names")),
    };
    hosted::release(ctx, bundle..bundle + 1).await?;
    kept
}

async fn handed(ctx: &Ctx, letter: u64) -> Result<Answer, Error> {
    let mail = match hosted::email(ctx, &Query::Mail { mail: letter }).await? {
        Reply::Mail(Some(mail)) => mail.read().ok_or_else(newer)?,
        Reply::Mail(None) => return Ok(plain(404, "the letter was deleted")),
        other => return Err(unexpected_reply(PROGRAM, "Mail", &other)),
    };
    let Mail {
        mailbox,
        thread,
        way: Way::Out { to_carrier, .. },
        sealed,
        ..
    } = mail
    else {
        return Ok(plain(404, "this mail came in"));
    };
    let mailbox: Mailbox = match hosted::email(ctx, &Query::Mailbox { mailbox }).await? {
        Reply::Mailbox(Some(mailbox)) => mailbox.read().ok_or_else(newer)?,
        other => return Err(unexpected_reply(PROGRAM, "Mailbox", &other)),
    };
    let ids: Vec<BlobId> = sealed.body.clone();
    let parts = hosted::blobs(ctx, ids).await?;
    let env = ctx.env();
    let letter = Handed {
        network: env.chain_id.clone(),
        program: env.program.to_string(),
        address: mailbox.address,
        thread,
        sealed,
        to_carrier,
    };
    let parts: Vec<_> = parts.iter().map(Vec::as_slice).collect();
    Ok(bytes(framed(&letter, &parts)))
}
