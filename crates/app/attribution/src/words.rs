//! The words of a notice, asked when it is read of the program that reported it, under the name that
//! program runs by now. A program that gives none is worded plainly here, so every notice reads
//! finished.
use ::program::{Error, ExecCtx, ProgramId, QueryCtx};
use abi::open::{Later, Open};
use notifications_contract::tables::ENDS;

use crate::rules::notice;
use crate::state::{LIVE_NOTICES, WORDS, Worder, newest_first};
use crate::{Change, Drawn, Said, Told, Worded, Words, WordsAsk};

pub(crate) fn ask_at(ctx: &ExecCtx, ask: WordsAsk, draws: bool) -> Result<(), Error> {
    let program = ctx.env().sending_program()?;
    let worder = (program.clone(), ask, Later(draws));
    if WORDS.get(ctx, &program)?.as_ref() != Some(&worder) {
        WORDS.put(ctx, &program, &worder);
    }
    Ok(())
}

pub(crate) fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
    if let Some((_, ask, draws)) = WORDS.get(ctx, &from.to_owned())? {
        let worder = (to.to_owned(), ask, draws);
        WORDS.put(ctx, &from.to_owned(), &worder);
        WORDS.put(ctx, &to.to_owned(), &worder);
    }
    Ok(())
}

fn worder(ctx: &QueryCtx, reported: &ProgramId) -> Result<Option<Worder>, Error> {
    let mut asked = reported.clone();
    while let Some(worder) = WORDS.get(ctx, &asked)? {
        if worder.0 == asked {
            return Ok(Some(worder));
        }
        asked = worder.0;
    }
    Ok(None)
}

type Given = (Option<Open<Words>>, Option<(ProgramId, Open<Said>)>);

fn given(ctx: &QueryCtx, change: &Change) -> Result<Given, Error> {
    let asked = asked(ctx, change)?;
    Ok(asked.unwrap_or_else(|| (Some(Open::from(Words::plain(change))), None)))
}

fn asked(ctx: &QueryCtx, change: &Change) -> Result<Option<Given>, Error> {
    let Some((program, ask, Later(draws))) = worder(ctx, &change.source.program)? else {
        return Ok(None);
    };
    let request = [vec![ask.query], abi::encode(change)].concat();
    let Ok(answer) = ctx.query_raw(program.clone(), request) else {
        return Ok(None);
    };
    let said = answer.split_first().filter(|(tag, _)| **tag == ask.reply);
    Ok(said.and_then(|(_, answered)| match draws {
        true => drawn(program, answered),
        false => {
            let words: Option<Words> = abi::decode(answered).ok()?;
            Some((words.map(Open::from), None))
        }
    }))
}

fn drawn(program: ProgramId, answered: &[u8]) -> Option<Given> {
    let answered: Option<Open<Drawn>> = abi::decode(answered).ok()?;
    let Some(drawn) = answered else {
        return Some((None, None));
    };
    let Drawn { words, said } = drawn.read()?;
    Some((Some(words), said.map(|said| (program, said))))
}

fn stands(ctx: &QueryCtx, change: &Change) -> bool {
    LIVE_NOTICES.has(ctx, &(change.recipient, newest_first(change.seq)))
}

pub(crate) fn worded(ctx: &QueryCtx, seq: u64) -> Result<Option<Worded>, Error> {
    let Some(notice) = notice(ctx, seq)? else {
        return Ok(None);
    };
    let (words, _) = given(ctx, &notice.change)?;
    Ok(Some(Worded {
        stands: stands(ctx, &notice.change),
        ends: ENDS.get(ctx, &seq)?,
        words: words.and_then(|words| words.read()),
        notice,
    }))
}

pub(crate) fn told(ctx: &QueryCtx, seq: u64) -> Result<Option<Open<Told>>, Error> {
    let Some(notice) = notice(ctx, seq)? else {
        return Ok(None);
    };
    let (words, said) = given(ctx, &notice.change)?;
    Ok(Some(Open::from(Told {
        stands: stands(ctx, &notice.change),
        ends: ENDS.get(ctx, &seq)?,
        words,
        said: Later(said),
        notice: Open::from(notice),
    })))
}
