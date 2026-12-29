//! A round's readings, one figure after another: each in a run of its own, going on after the figure read
//! last, until every one was asked for in this round or the next has begun.
use ::program::{Error, ExecCtx};

use crate::state::{ASKED, LAST_ASKED, ROUND, Slot};
use crate::{FigureId, Work, figures, telling, unread, words, work};

fn is_on(ctx: &ExecCtx, round: Slot) -> Result<bool, Error> {
    Ok(ROUND.get(ctx)? == Some(round))
}

pub(crate) fn unread(ctx: &ExecCtx, round: Slot) -> Result<(), Error> {
    if !is_on(ctx, round)? {
        return Ok(());
    }
    if unread::keep(ctx)? {
        telling::read(ctx, &words::OF_THE_ROUNDS.map(str::to_owned))?;
    }
    begin(ctx, round)
}

pub(crate) fn begin(ctx: &ExecCtx, round: Slot) -> Result<(), Error> {
    let last = LAST_ASKED.get(ctx)?.unwrap_or_default();
    go_on_after(ctx, round, &last)
}

pub(crate) fn read(ctx: &ExecCtx, round: Slot, figure: &FigureId) -> Result<(), Error> {
    if !is_on(ctx, round)? {
        return Ok(());
    }
    if let Some(last) = ASKED.get(ctx, figure)? {
        if last >= round {
            return Ok(());
        }
        ASKED.put(ctx, figure, &round);
        figures::read(ctx, figure)?;
    }
    go_on_after(ctx, round, figure)
}

pub(crate) fn go_on_after(ctx: &ExecCtx, round: Slot, figure: &FigureId) -> Result<(), Error> {
    LAST_ASKED.put(ctx, figure);
    let next_after = |after: Option<&[u8]>| -> Result<Option<(FigureId, Slot)>, Error> {
        Ok(ASKED.batch(ctx, after, 1)?.rows.pop())
    };
    let next = match next_after(Some(&ASKED.key(figure)))? {
        Some(next) => Some(next),
        None => next_after(None)?,
    };
    if let Some((figure, _)) = next.filter(|(_, last)| *last < round) {
        work::go_on(ctx, Work::Read { round, figure });
    }
    Ok(())
}
