//! What another program refused of what a message asked of it (to tell whom it concerns, to remove
//! the files it no longer names): the message stands either way, and the refusal is kept beside it.
use ::program::{Error, ExecCtx, MessageId, Outcome, ProgramId, QueryCtx, Reply};
use conversations_contract::Refused;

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

pub(crate) fn ask<T: BorshSerialize>(
    ctx: &ExecCtx,
    message_id: &str,
    program: &str,
    files: Vec<String>,
    op: &T,
) -> Result<(), Error> {
    let asked = Asked {
        message_id: message_id.to_owned(),
        program: crate::names::stored(ctx, program)?,
        files,
    };
    let sent = ctx.emit(program, op, Reply::Wanted);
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
    program: &str,
    files: Vec<String>,
    refusal: &Error,
) -> Result<(), Error> {
    let asked = Asked {
        message_id: message_id.to_owned(),
        program: crate::names::stored(ctx, program)?,
        files,
    };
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
