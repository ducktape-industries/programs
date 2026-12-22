//! What files tells the program filling the hierarchy role, in the commit's step order: a moved
//! path is carried to its new path and a removed path is ended, so a filed path follows its file
//! and leaves the workspace with it. files registers nothing: a path is not listed as Ungrouped.
use ::program::ExecCtx;
use hierarchy_contract::Op;

pub(crate) enum Told {
    Ended(Vec<String>),
    Moved(Vec<String>, Vec<String>),
}

fn address(ctx: &ExecCtx, segments: &[String]) -> Option<String> {
    let segments: Vec<&str> = segments.iter().map(String::as_str).collect();
    ducklink::path(&ctx.env().program, &segments)
}

fn one(ctx: &ExecCtx, told: &Told) -> Option<Op> {
    Some(match told {
        Told::Ended(path) => Op::End {
            addresses: vec![address(ctx, path)?],
        },
        Told::Moved(from, to) => Op::Moved {
            moves: vec![(address(ctx, from)?, address(ctx, to)?)],
        },
    })
}

pub(crate) fn tell(ctx: &ExecCtx, told: &[Told]) {
    let mut runs: Vec<Op> = Vec::new();
    for op in told.iter().filter_map(|told| one(ctx, told)) {
        match (runs.last_mut(), op) {
            (Some(Op::End { addresses }), Op::End { addresses: more }) => addresses.extend(more),
            (Some(Op::Moved { moves }), Op::Moved { moves: more }) => moves.extend(more),
            (_, op) => runs.push(op),
        }
    }
    for op in &runs {
        hierarchy_contract::tell_the_workspace(ctx, op);
    }
}
