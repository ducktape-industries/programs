//! The one line of work nobody waits for, such as the older rows an upgrade moves: a run a block for
//! the whole network, the programs taking turns, so that it costs a block the same however many of
//! them have such work. The first in the line has its turn as an ordinary entry due the next block.
use program::{Error, ExecCtx, ProgramId, QueryCtx, invalid};

use crate::EntryId;
use crate::rules::{entry, numbered, sweep};
use crate::state::{DUE, InTurn, LINE, TURN};

/// The line keeps a program and an op of its own, and says nothing of how a run went.
pub(crate) fn of_its_own(ctx: &ExecCtx, target: &str, hears: bool) -> Result<(), Error> {
    let program = ctx.env().sending_program()?;
    let another = target != program;
    if another {
        return Err(invalid(format!(
            "a run in turn is an op of the asker's own, {program}'s, not {target}'s"
        )));
    }
    if hears {
        return Err(invalid(
            "a run in turn tells nobody how it went: book it with told null",
        ));
    }
    Ok(())
}

/// A program that stands in the line keeps its place there, and its last ask counts.
pub(crate) fn schedule(ctx: &ExecCtx, payload: Vec<u8>) -> Result<(), Error> {
    let program = ctx.env().sending_program()?;
    sweep(ctx)?;
    let asked = InTurn { program, payload };
    let mut line = standing(ctx)?;
    match (line.iter_mut()).find(|stands| stands.program == asked.program) {
        Some(stands) => *stands = asked,
        None => line.push(asked),
    }
    LINE.put(ctx, &line);
    let nobody_has_a_turn = whose_turn(ctx)?.is_none();
    match nobody_has_a_turn {
        true => give_the_next_turn(ctx),
        false => Ok(()),
    }
}

fn standing(ctx: &QueryCtx) -> Result<Vec<InTurn>, Error> {
    Ok(LINE.get(ctx)?.unwrap_or_default())
}

// Read off the entry, as an older scheduler that ran in between ends one and passes no turn on.
fn whose_turn(ctx: &QueryCtx) -> Result<Option<ProgramId>, Error> {
    let Some(id) = TURN.get(ctx)? else {
        return Ok(None);
    };
    let waits = entry(ctx, id)?.filter(|entry| entry.receipt.is_none());
    Ok(waits.map(|entry| entry.scheduler))
}

fn give_the_next_turn(ctx: &ExecCtx) -> Result<(), Error> {
    let mut line = standing(ctx)?;
    if line.is_empty() {
        TURN.remove(ctx);
        return Ok(());
    }
    let InTurn { program, payload } = line.remove(0);
    LINE.put(ctx, &line);
    let next = ctx.env().height + 1;
    let id = numbered(ctx, program.clone(), next, program, payload)?;
    DUE.insert(ctx, &(next, id));
    TURN.put(ctx, &id);
    Ok(())
}

/// Entry `id` ran or was cancelled: where it was the one whose turn it was, the next has its turn.
pub(crate) fn is_over(ctx: &ExecCtx, id: EntryId) -> Result<(), Error> {
    let had_its_turn = TURN.get(ctx)? == Some(id);
    match had_its_turn {
        true => give_the_next_turn(ctx),
        false => Ok(()),
    }
}

pub(crate) fn line(ctx: &QueryCtx) -> Result<Vec<ProgramId>, Error> {
    let behind = standing(ctx)?.into_iter().map(|stands| stands.program);
    Ok(whose_turn(ctx)?.into_iter().chain(behind).collect())
}

pub(crate) fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
    let mut line = standing(ctx)?;
    let Some(stands) = line.iter_mut().find(|stands| stands.program == from) else {
        return Ok(());
    };
    stands.program = to.to_owned();
    LINE.put(ctx, &line);
    Ok(())
}
