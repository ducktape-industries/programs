//! What another program refused of what a message asked of it (to tell whom it concerns, to remove
//! the files it no longer names): the message stands either way, and the refusal is kept beside it.
use ::program::within::filler;
use ::program::{Error, ExecCtx, MessageId, Outcome, ProgramId, QueryCtx};
use conversations_contract::Refused;
use files_trait::Commit;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use store::Map;

#[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Asked {
    message_id: String,
    program: ProgramId,
    files: Vec<String>,
}

pub(crate) const REFUSED: Map<String, Vec<Refused>> = Map::new("refused/");
pub(crate) const ASKED: Map<u64, Asked> = Map::new("asked/");

fn of_files(ctx: &QueryCtx, message_id: &str, files: Vec<String>) -> Result<Asked, Error> {
    let program = filler::<files_trait::Op>(ctx)?;
    Ok(Asked {
        message_id: message_id.to_owned(),
        program: crate::names::stored(ctx, &program)?,
        files,
    })
}

/// Has the files a message no longer names taken away.
pub(crate) fn ask(
    ctx: &ExecCtx,
    message_id: &str,
    files: Vec<String>,
    commit: Commit,
) -> Result<(), Error> {
    let sent = files_trait::try_commit(ctx, commit)?;
    let seat = filler::<files_trait::Op>(ctx)?;
    sent_of(ctx, message_id, (&seat, files), &sent)
}

/// Keeps what a program refuses of what it was asked, or told, of a message and its files.
pub(crate) fn sent_of(
    ctx: &ExecCtx,
    message_id: &str,
    (program, files): (&ProgramId, Vec<String>),
    sent: &MessageId,
) -> Result<(), Error> {
    let asked = Asked {
        message_id: message_id.to_owned(),
        program: crate::names::stored(ctx, program)?,
        files,
    };
    ASKED.put(ctx, &sent.seq, &asked);
    Ok(())
}

pub(crate) fn answered(ctx: &ExecCtx, id: &MessageId, outcome: &Outcome) -> Result<(), Error> {
    let Some(asked) = ASKED.get(ctx, &id.seq)? else {
        return Ok(());
    };
    ASKED.remove(ctx, &id.seq);
    match outcome {
        Outcome::Applied { .. } => keep(ctx, asked, None),
        Outcome::Rejected(refusal) => keep(ctx, asked, Some(refusal)),
    }
}

pub(crate) fn unread(
    ctx: &ExecCtx,
    message_id: &str,
    files: Vec<String>,
    refusal: &Error,
) -> Result<(), Error> {
    let asked = of_files(ctx, message_id, files)?;
    keep(ctx, asked, Some(refusal))
}

fn keep(ctx: &ExecCtx, asked: Asked, refusal: Option<&Error>) -> Result<(), Error> {
    let before = of(ctx, &asked.message_id)?;
    let mut kept: Vec<Refused> = (before.iter())
        .filter(|one| (&one.program, &one.files) != (&asked.program, &asked.files))
        .cloned()
        .collect();
    kept.extend(refusal.map(|refusal| Refused {
        program: asked.program,
        files: asked.files,
        why: refusal.message.clone(),
    }));
    if kept == before {
        return Ok(());
    }
    match kept.is_empty() {
        true => REFUSED.remove(ctx, &asked.message_id),
        false => REFUSED.put(ctx, &asked.message_id, &kept),
    }
    Ok(())
}

pub(crate) fn of(ctx: &QueryCtx, message_id: &String) -> Result<Vec<Refused>, Error> {
    Ok(REFUSED.get(ctx, message_id)?.unwrap_or_default())
}
