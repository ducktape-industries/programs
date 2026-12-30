//! Which figures a program says of its own answers: asked of each program once, and again whenever its code
//! changed, or that of metrics, which may read what an earlier one passed over. One program in each run.
use ::program::{Error, ExecCtx, ProgramId, QueryCtx, wrong_state};
use programs_contract::{Query as Programs, Reply as FromPrograms};
use store::PageRequest;

use crate::state::{LOOKED, TO_LOOK_AT};
use crate::{Work, figures, work};

const CHANGES_AT_ONCE: u64 = 50;

fn programs(ctx: &QueryCtx, asked: &Programs) -> Result<FromPrograms, Error> {
    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
    ctx.query(programs, asked)
}

fn every_program(ctx: &QueryCtx) -> Result<Vec<ProgramId>, Error> {
    let page = PageRequest::every();
    let FromPrograms::Running(running) = programs(ctx, &Programs::Programs { page })? else {
        return Err(wrong_state(
            "the programs role answered Programs with another reply",
        ));
    };
    let running = running.items.into_iter();
    Ok(running.map(|running| running.program).collect())
}

fn changed_since(ctx: &QueryCtx, height: u64) -> Result<Option<Vec<ProgramId>>, Error> {
    let page = PageRequest::first(CHANGES_AT_ONCE);
    let FromPrograms::Landed(landed) = programs(ctx, &Programs::Landed { page })? else {
        return Err(wrong_state(
            "the programs role answered Landed with another reply",
        ));
    };
    let newer: Vec<ProgramId> = landed
        .items
        .into_iter()
        .take_while(|landed| landed.height >= height)
        .map(|landed| landed.program)
        .collect();
    let is_all = (newer.len() as u64) < CHANGES_AT_ONCE;
    Ok(is_all.then_some(newer))
}

pub(crate) fn changes(ctx: &ExecCtx) -> Result<(), Error> {
    let changed = match LOOKED.get(ctx)? {
        Some(height) => changed_since(ctx, height)?,
        None => None,
    };
    let me = &ctx.env().program;
    let changed = match changed {
        Some(changed) if !changed.contains(me) => changed,
        _ => every_program(ctx)?,
    };
    LOOKED.put(ctx, &ctx.env().height);
    TO_LOOK_AT.insert_all(ctx, changed.iter().filter(|program| *program != me));
    go_on(ctx)
}

fn go_on(ctx: &ExecCtx) -> Result<(), Error> {
    if let Some((program, ())) = TO_LOOK_AT.batch(ctx, None, 1)?.rows.pop() {
        work::go_on(ctx, Work::Look { program });
    }
    Ok(())
}

pub(crate) fn go_on_after(ctx: &ExecCtx, program: &ProgramId) -> Result<(), Error> {
    TO_LOOK_AT.remove(ctx, program);
    go_on(ctx)
}

pub(crate) fn again(ctx: &ExecCtx, program: &ProgramId) -> Result<(), Error> {
    TO_LOOK_AT.insert(ctx, program);
    go_on(ctx)
}

pub(crate) fn look(ctx: &ExecCtx, program: &ProgramId) -> Result<(), Error> {
    if !TO_LOOK_AT.has(ctx, program) {
        return Ok(());
    }
    if ctx.code_of(program)?.is_some() {
        let own = figures_trait::figures_of(ctx, program.clone())?;
        figures::said_by(ctx, program, own)?;
    }
    go_on_after(ctx, program)
}
