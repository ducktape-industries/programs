//! The computer that has the words of a talk, told them by an app of the person's: it answers each request of
//! the talk by them for as long as something goes on in it, so the person may close the app. Once nothing
//! does it lets go of them, and an app tells the next request, which the person's next words open. What they
//! write while the model is asked waits for that to end, and their app may be closed by then, so it is said
//! to whoever asks the model at once.
use ::program::within::Sealed;
use ::program::{Error, ExecCtx, ProgramId, QueryCtx, Reply};
use sealed_asks_trait::{Op, own_is_held};

use super::is_talk;
use crate::{Asking, ThreadRow, model_program};

fn holder(ctx: &QueryCtx, row: &ThreadRow) -> Result<Option<ProgramId>, Error> {
    if !is_talk(ctx, row.id) {
        return Ok(None);
    }
    let asked = model_program::of_conversation(ctx, row.id)?;
    Ok(asked.filter(|program| {
        let talk = (row.agent, row.id.to_string());
        own_is_held(ctx, program.clone(), talk)
    }))
}

pub(super) fn is_held(ctx: &QueryCtx, row: &ThreadRow) -> Result<bool, Error> {
    holder(ctx, row).map(|holder| holder.is_some())
}

pub(crate) fn lets_go(ctx: &ExecCtx, row: &ThreadRow) -> Result<(), Error> {
    if let Some(program) = holder(ctx, row)? {
        let rests = Op::OwnRests {
            agent: row.agent,
            talk: row.id.to_string(),
        };
        ctx.emit_raw(program, Sealed::of::<Op>(&rests).bytes(), Reply::None);
    }
    Ok(())
}

/// The person wrote `words` in a talk: where the model is asked just now, the next request holds them.
pub(super) fn hears_more(ctx: &ExecCtx, row: &ThreadRow, words: &str) -> Result<(), Error> {
    if row.asking == Asking::Idle {
        return Ok(());
    }
    if let Some(program) = model_program::of_conversation(ctx, row.id)? {
        let said = Op::OwnSaid {
            agent: row.agent,
            talk: row.id.to_string(),
            words: words.to_owned(),
        };
        ctx.emit_raw(program, Sealed::of::<Op>(&said).bytes(), Reply::None);
    }
    Ok(())
}
