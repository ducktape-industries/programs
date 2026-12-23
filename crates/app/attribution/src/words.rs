//! The words of a notice, asked when it is read of the program that reported it, under the name that
//! program runs by now. A program that gives none is worded plainly here, so every notice reads
//! finished.
use ::program::{Error, ExecCtx, ProgramId, QueryCtx};
use notifications_contract::tables::ENDS;

use crate::rules::notice;
use crate::state::{LIVE_NOTICES, WORDS, newest_first};
use crate::{Change, Worded, Words, WordsAsk};

pub(crate) fn ask_at(ctx: &ExecCtx, ask: WordsAsk) -> Result<(), Error> {
    let program = ctx.env().sending_program()?;
    let worder = (program.clone(), ask);
    if WORDS.get(ctx, &program)?.as_ref() != Some(&worder) {
        WORDS.put(ctx, &program, &worder);
    }
    Ok(())
}

pub(crate) fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
    if let Some((_, ask)) = WORDS.get(ctx, &from.to_owned())? {
        let worder = (to.to_owned(), ask);
        WORDS.put(ctx, &from.to_owned(), &worder);
        WORDS.put(ctx, &to.to_owned(), &worder);
    }
    Ok(())
}

fn worder(ctx: &QueryCtx, reported: &ProgramId) -> Result<Option<(ProgramId, WordsAsk)>, Error> {
    let mut asked = reported.clone();
    while let Some((program, ask)) = WORDS.get(ctx, &asked)? {
        if program == asked {
            return Ok(Some((program, ask)));
        }
        asked = program;
    }
    Ok(None)
}

fn said(ctx: &QueryCtx, change: &Change) -> Result<Option<Option<Words>>, Error> {
    let Some((program, ask)) = worder(ctx, &change.source.program)? else {
        return Ok(None);
    };
    let request = [vec![ask.query], abi::encode(change)].concat();
    let Ok(answer) = ctx.query_raw(program, request) else {
        return Ok(None);
    };
    let said = answer.split_first().filter(|(tag, _)| **tag == ask.reply);
    Ok(said.and_then(|(_, words)| abi::decode(words).ok()))
}

fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Words>, Error> {
    Ok(said(ctx, change)?.unwrap_or_else(|| Some(Words::plain(change))))
}

pub(crate) fn worded(ctx: &QueryCtx, seq: u64) -> Result<Option<Worded>, Error> {
    let Some(notice) = notice(ctx, seq)? else {
        return Ok(None);
    };
    let change = &notice.change;
    Ok(Some(Worded {
        stands: LIVE_NOTICES.has(ctx, &(change.recipient, newest_first(seq))),
        ends: ENDS.get(ctx, &seq)?,
        words: words(ctx, change)?,
        notice,
    }))
}
