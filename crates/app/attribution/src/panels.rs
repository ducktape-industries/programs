//! What stands for an account at a glance: the panels of each program that registered some, asked of
//! it as they are read. One that does not answer is left out, so none keeps the others off a screen.
use ::program::{Error, ExecCtx, ProgramId, QueryCtx};
use abi::open::Open;

use crate::reader::Reader;
use crate::state::PANELS;
use crate::{Panel, PanelsAsk, PanelsFor};

pub(crate) fn register(ctx: &ExecCtx, ask: PanelsAsk) -> Result<(), Error> {
    let program = ctx.env().sending_program()?;
    if PANELS.get(ctx, &program)? != Some(ask) {
        PANELS.put(ctx, &program, &ask);
    }
    Ok(())
}

pub(crate) fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
    if let Some(ask) = PANELS.get(ctx, &from.to_owned())? {
        PANELS.remove(ctx, &from.to_owned());
        PANELS.put(ctx, &to.to_owned(), &ask);
    }
    Ok(())
}

pub(crate) fn panels(
    ctx: &QueryCtx,
    of: PanelsFor,
) -> Result<Vec<(ProgramId, Open<Panel>)>, Error> {
    Reader::asking(ctx)?.reads(of.account)?;
    let mut shown = Vec::new();
    for (program, ask) in PANELS.all(ctx)? {
        let made = made(ctx, &program, ask, of).unwrap_or_default();
        shown.extend(made.into_iter().map(|panel| (program.clone(), panel)));
    }
    Ok(shown)
}

fn made(
    ctx: &QueryCtx,
    program: &ProgramId,
    ask: PanelsAsk,
    of: PanelsFor,
) -> Option<Vec<Open<Panel>>> {
    let request = [vec![ask.query], abi::encode(&of)].concat();
    let answer = ctx.query_raw(program.clone(), request).ok()?;
    let (tag, panels) = answer.split_first()?;
    match *tag == ask.reply {
        true => abi::decode(panels).ok(),
        false => None,
    }
}
