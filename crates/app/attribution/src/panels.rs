//! What stands for an account at a glance: the panels of each program that has some, asked of
//! it as they are read, those of what waits on the account first, and what waits on it alone. A program
//! that does not answer is left out, so none keeps the others off a screen.
use std::cmp::Reverse;

use ::program::{Error, ExecCtx, ProgramId, QueryCtx};
use abi::open::Open;
use store::Map;

use crate::reader::Reader;
use crate::state::{ASKS, NOTIFIERS, PANELS};
use crate::{Panel, PanelAbout, PanelMark, PanelRow, PanelsAsk, PanelsFor};

type Registered = Map<ProgramId, PanelsAsk>;
type ByTrait<T> = fn(&QueryCtx, &ProgramId, PanelsFor) -> Result<Vec<Open<T>>, Error>;

pub(crate) fn register(ctx: &ExecCtx, asked: Registered, ask: PanelsAsk) -> Result<(), Error> {
    let program = ctx.env().sending_program()?;
    if asked.get(ctx, &program)? != Some(ask) {
        asked.put(ctx, &program, &ask);
    }
    Ok(())
}

pub(crate) fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
    for asked in [PANELS, ASKS] {
        if let Some(ask) = asked.get(ctx, &from.to_owned())? {
            asked.remove(ctx, &from.to_owned());
            asked.put(ctx, &to.to_owned(), &ask);
        }
    }
    Ok(())
}

pub(crate) fn panels(
    ctx: &QueryCtx,
    of: PanelsFor,
) -> Result<Vec<(ProgramId, Open<Panel>)>, Error> {
    let mut shown = gathered(ctx, PANELS, notifier_trait::panels, of)?;
    shown.sort_by_key(|(_, panel)| place(panel));
    Ok(shown)
}

pub(crate) fn asks(
    ctx: &QueryCtx,
    of: PanelsFor,
) -> Result<Vec<(ProgramId, Open<PanelRow>)>, Error> {
    let mut waiting = gathered(ctx, ASKS, notifier_trait::asks, of)?;
    waiting.sort_by_cached_key(|(_, row)| match row.read() {
        Some(row) => (row.mark != PanelMark::Due, Reverse(row.at.0)),
        None => (true, Reverse(None)),
    });
    Ok(waiting)
}

fn gathered<T>(
    ctx: &QueryCtx,
    registered: Registered,
    by_trait: ByTrait<T>,
    of: PanelsFor,
) -> Result<Vec<(ProgramId, Open<T>)>, Error> {
    Reader::asking(ctx)?.reads(of.account)?;
    let mut gathered = Vec::new();
    for (program, ask) in registered.all(ctx)? {
        let made = made(ctx, &program, ask, of).unwrap_or_default();
        gathered.extend(made.into_iter().map(|made| (program.clone(), made)));
    }
    for program in NOTIFIERS.all(ctx)? {
        let made = by_trait(ctx, &program, of).unwrap_or_default();
        gathered.extend(made.into_iter().map(|made| (program.clone(), made)));
    }
    Ok(gathered)
}

/// A device that is told of no panel to show shows the first it has the room for.
pub(crate) fn place(panel: &Open<Panel>) -> u8 {
    match panel.read().and_then(|panel| panel.about.0) {
        Some(PanelAbout::Asks) => 0,
        Some(PanelAbout::Work) => 1,
        None | Some(PanelAbout::Other(_)) => 2,
        Some(PanelAbout::Levels) => 3,
    }
}

fn made<T>(
    ctx: &QueryCtx,
    program: &ProgramId,
    ask: PanelsAsk,
    of: PanelsFor,
) -> Option<Vec<Open<T>>> {
    let request = [vec![ask.query], abi::encode(&of)].concat();
    let answer = ctx.query_raw(program.clone(), request).ok()?;
    let (tag, made) = answer.split_first()?;
    match *tag == ask.reply {
        true => abi::decode(made).ok(),
        false => None,
    }
}
