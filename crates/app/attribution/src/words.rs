//! The words of a notice, asked when it is read of the program that reported it, under the name that
//! program runs by now. A program that gives none is worded plainly here, so every notice reads
//! finished.
use ::program::{Error, ExecCtx, ProgramId, QueryCtx};
use abi::open::{Later, Open};
use notifications_contract::tables::ENDS;

use crate::rules::{head, live_notices, notice, notice_of, strengths_after};
use crate::state::{LIVE_NOTICES, NOTIFIERS, TIMES, WORDS, Worder, newest_first};
use crate::{
    AccountNumber, Change, Drawn, Notice, PageRequest, Said, Strength, Told, ToldPage, Worded,
    Words, WordsAsk,
};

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

/// What a program says of a change now.
#[derive(Default)]
struct Given {
    words: Option<Open<Words>>,
    said: Option<(ProgramId, Open<Said>)>,
    thread: Later<Option<u64>>,
}

impl Given {
    fn in_words(words: Option<Words>) -> Given {
        Given {
            words: words.map(Open::from),
            ..Given::default()
        }
    }
}

fn given(ctx: &QueryCtx, change: &Change) -> Result<Given, Error> {
    let asked = asked(ctx, change)?;
    Ok(asked.unwrap_or_else(|| Given::in_words(Some(Words::plain(change)))))
}

fn asked(ctx: &QueryCtx, change: &Change) -> Result<Option<Given>, Error> {
    let program = ctx.runs_as(&change.source.program)?;
    if NOTIFIERS.has(ctx, &program) {
        let answered = notifier_trait::words(ctx, &program, change);
        return Ok(answered.ok().and_then(|drawn| given_as(program, drawn)));
    }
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
            Some(Given::in_words(words))
        }
    }))
}

fn drawn(program: ProgramId, answered: &[u8]) -> Option<Given> {
    given_as(program, abi::decode(answered).ok()?)
}

fn given_as(program: ProgramId, answered: Option<Open<Drawn>>) -> Option<Given> {
    let Some(drawn) = answered else {
        return Some(Given::default());
    };
    let Drawn {
        words,
        said,
        thread,
    } = drawn.read()?;
    Some(Given {
        words: Some(words),
        said: said.map(|said| (program, said)),
        thread,
    })
}

fn stands(ctx: &QueryCtx, change: &Change) -> bool {
    LIVE_NOTICES.has(ctx, &(change.recipient, newest_first(change.seq)))
}

pub(crate) fn worded(ctx: &QueryCtx, seq: u64) -> Result<Option<Worded>, Error> {
    let Some(notice) = notice(ctx, seq)? else {
        return Ok(None);
    };
    let Given { words, .. } = given(ctx, &notice.change)?;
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
    let given = given(ctx, &notice.change)?;
    Ok(Some(finished(ctx, notice, given)?))
}

fn finished(ctx: &QueryCtx, notice: Notice, given: Given) -> Result<Open<Told>, Error> {
    let Given {
        words,
        said,
        thread,
    } = given;
    Ok(Open::from(Told {
        stands: stands(ctx, &notice.change),
        ends: ENDS.get(ctx, &notice.change.seq)?,
        words,
        said: Later(said),
        thread,
        at: Later(TIMES.get(ctx, &notice.change.height)?),
        notice: Open::from(notice),
    }))
}

/// How many of an account's notices one page goes through; a quiet one costs it that row alone.
pub(crate) const WALKED: u64 = 512;

pub(crate) fn told_since(
    ctx: &QueryCtx,
    recipient: AccountNumber,
    after: u64,
    limit: Option<u64>,
) -> Result<ToldPage, Error> {
    let walked = strengths_after(ctx, recipient, after, &PageRequest::first(WALKED))?;
    let limit = PageRequest { after: None, limit }.limit() as usize;
    let mut page = ToldPage {
        height: walked.height,
        items: Vec::new(),
        through: after,
        more: walked.next.is_some(),
    };
    for ((_, seq), strength) in walked.items {
        if page.items.len() == limit {
            page.more = true;
            break;
        }
        if strength != Strength::Quiet {
            let notice = notice_of(ctx, seq, strength)?;
            let given = match stands(ctx, &notice.change) {
                true => given(ctx, &notice.change)?,
                false => Given::default(),
            };
            page.items.push(finished(ctx, notice, given)?);
        }
        page.through = seq;
    }
    Ok(page)
}

/// The newest `limit` of what stands for an account, and the newest number there is: whoever begins to
/// follow the account goes on after it.
pub(crate) fn standing(
    ctx: &QueryCtx,
    account: AccountNumber,
    limit: Option<u64>,
) -> Result<ToldPage, Error> {
    let live = live_notices(ctx, account, &PageRequest { after: None, limit })?;
    let told = live.items.into_iter().rev();
    let told = told.filter(|notice| notice.strength != Strength::Quiet);
    let told = told.map(|notice| {
        let given = given(ctx, &notice.change)?;
        finished(ctx, notice, given)
    });
    Ok(ToldPage {
        height: live.height,
        items: told.collect::<Result<_, _>>()?,
        through: head(ctx)?,
        more: false,
    })
}
