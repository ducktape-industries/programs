//! Which figures a program says of its own answers: asked of each program once, and again whenever its code
//! changed, or that of metrics, which may read what an earlier one passed over. One program in each run.
use ::program::{Error, ExecCtx, ProgramId, QueryCtx, code};
use abi::open::Open;
use programs_role::{Course, Which, ask};
use store::PageRequest;

use crate::state::{LOOKED, TO_LOOK_AT};
use crate::{Work, figures, work};

const CHANGES_AT_ONCE: u64 = 50;

fn every_program(ctx: &QueryCtx) -> Result<Vec<ProgramId>, Error> {
    let (_, running, _) = ctx.ask_role(ask::Roster)?;
    Ok(running.into_iter().map(|entry| entry.program).collect())
}

/// Where a change led: the program that runs by it, or the one it took off.
fn changed(Course { change, .. }: Course) -> ProgramId {
    change.lands().unwrap_or(change.program()).to_owned()
}

/// None where more changed than one page tells, or where the role tells of no change it made.
fn changed_since(ctx: &QueryCtx, height: u64) -> Result<Option<Vec<ProgramId>>, Error> {
    let page = PageRequest::first(CHANGES_AT_ONCE);
    let of = Which::Landed;
    let (_, landed) = match ctx.ask_role(ask::Changes { of, page }) {
        Err(refused) if refused.code == code::UNSUPPORTED => return Ok(None),
        answer => answer?,
    };
    let told = landed.items.iter().map(Open::read);
    let Some(landed) = told.collect::<Option<Vec<Course>>>() else {
        return Ok(None);
    };
    let newer = landed
        .into_iter()
        .take_while(|course| course.height >= height);
    let newer: Vec<ProgramId> = newer.map(changed).collect();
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
