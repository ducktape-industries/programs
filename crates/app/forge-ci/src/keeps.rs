//! The blobs checks produced, held for as long as something reads them: a run's until a newer run
//! of its file for the same event has ended, or, where that one did not pass whole and this one is
//! the last that did, until one does; and a change's, its squashes' among them, until it ends.
use ::program::{Error, ExecCtx, QueryCtx};
use forge_ci_contract::Event;
use forge_ci_contract::runner::CheckOutput;

use crate::checks::{ended_all, passed_all};
use crate::state::{RUNS_HELD_ON_LANE, RUNS_OF_EVENT, RunRow, load_run, of_run};

const RUN_LINE: &[u8] = b"run/";

fn lane(run: &RunRow) -> Vec<u8> {
    abi::encode(&(&run.repo, &run.workflow, &run.event))
}

fn lines_of(run: u64) -> Vec<u8> {
    [RUN_LINE, &run.to_be_bytes()].concat()
}

pub(crate) fn hold(
    ctx: &ExecCtx,
    run: &RunRow,
    job: &str,
    outputs: &[CheckOutput],
) -> Result<(), Error> {
    RUNS_HELD_ON_LANE.insert(ctx, &(lane(run), run.id));
    for output in outputs {
        let line = [lines_of(run.id), abi::encode(&(job, &output.path))].concat();
        ctx.blob_hold_on(output.blob, line)?;
    }
    Ok(())
}

pub(crate) fn is_there(ctx: &QueryCtx, output: &CheckOutput) -> bool {
    ctx.blob_stat(output.blob).is_some()
}

pub(crate) fn run_moved(ctx: &ExecCtx, run: &RunRow) -> Result<(), Error> {
    let checks = of_run(ctx, run.id)?;
    let lane = lane(run);
    let is_held = RUNS_HELD_ON_LANE.has(ctx, &(lane.clone(), run.id));
    let left_nothing = checks.iter().all(|check| check.outputs.is_empty());
    let is_whole = passed_all(&checks) && (is_held || left_nothing);
    let takes_their_place = ended_all(&checks) && (is_held || is_whole);
    if !takes_their_place {
        return Ok(());
    }
    let mut last_whole_stays = !is_whole;
    let held = RUNS_HELD_ON_LANE.scan(ctx, RUNS_HELD_ON_LANE.prefix_of(&lane))?;
    for (_, id) in held.into_iter().rev().filter(|(_, id)| *id < run.id) {
        let checks = of_run(ctx, id)?;
        if !ended_all(&checks) {
            continue;
        }
        if last_whole_stays && passed_all(&checks) {
            last_whole_stays = false;
            continue;
        }
        let_go(ctx, &load_run(ctx, id)?);
    }
    Ok(())
}

pub(crate) fn change_ended(ctx: &ExecCtx, repo: &str, n: u64) -> Result<(), Error> {
    for event in [
        Event::Opened { n },
        Event::Updated { n },
        Event::Merge { n },
    ] {
        let its_runs = (repo.to_owned(), abi::encode(&event));
        for (_, _, id) in RUNS_OF_EVENT.scan(ctx, RUNS_OF_EVENT.prefix_of(&its_runs))? {
            let_go(ctx, &load_run(ctx, id)?);
        }
    }
    Ok(())
}

fn let_go(ctx: &ExecCtx, run: &RunRow) {
    ctx.blob_release_lines(lines_of(run.id));
    RUNS_HELD_ON_LANE.remove(ctx, &(lane(run), run.id));
}
