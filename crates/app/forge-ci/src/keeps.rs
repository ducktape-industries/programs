//! The blobs checks produced, held for as long as something reads them: a run's until a newer run
//! of its file for the same event passes whole, and a squash's until its change ends.
use ::program::{Error, ExecCtx, QueryCtx};
use forge_ci_contract::Event;
use forge_ci_contract::runner::CheckOutput;

use crate::checks::ended_all;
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

pub(crate) fn passed_whole(ctx: &ExecCtx, passed: &RunRow) -> Result<(), Error> {
    let lane = lane(passed);
    for (_, id) in RUNS_HELD_ON_LANE.scan(ctx, RUNS_HELD_ON_LANE.prefix_of(&lane))? {
        let gave_way = id < passed.id && ended_all(&of_run(ctx, id)?);
        if gave_way {
            let_go(ctx, &load_run(ctx, id)?);
        }
    }
    Ok(())
}

pub(crate) fn change_ended(ctx: &ExecCtx, repo: &str, n: u64) -> Result<(), Error> {
    let squashes = (repo.to_owned(), abi::encode(&Event::Merge { n }));
    for (_, _, id) in RUNS_OF_EVENT.scan(ctx, RUNS_OF_EVENT.prefix_of(&squashes))? {
        let_go(ctx, &load_run(ctx, id)?);
    }
    Ok(())
}

fn let_go(ctx: &ExecCtx, run: &RunRow) {
    ctx.blob_release_lines(lines_of(run.id));
    RUNS_HELD_ON_LANE.remove(ctx, &(lane(run), run.id));
}
