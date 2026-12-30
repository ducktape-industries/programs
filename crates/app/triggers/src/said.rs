//! What a program's own code says of a figure that metrics has not come to yet, which it does within a round:
//! so a trigger can be set on one as soon as that code runs, in the first minute of a network too.
use ::program::{Error, ProgramId, QueryCtx};
use figures_trait::{Figures as _, Own, Takes, figures_of};

use crate::Triggers;
use crate::figures::{Of, figure_and_percentile};

/// Which programs the first half of a figure's id may name: it writes the slash of a name as a dot.
fn may_be_called(name: &str) -> impl Iterator<Item = ProgramId> {
    let parted = move |(at, _): (usize, &str)| format!("{}/{}", &name[..at], &name[at + 1..]);
    let parted = name.match_indices('.').map(parted);
    std::iter::once(name.to_owned()).chain(parted)
}

fn runs_so_called(ctx: &QueryCtx, program: &str) -> Result<bool, Error> {
    let runs = ctx.code_of(program)?.is_some();
    Ok(runs && ctx.runs_as(program)? == program)
}

fn says(ctx: &QueryCtx, program: ProgramId) -> Result<Vec<Own>, Error> {
    let is_this_one = program == ctx.env().program;
    match is_this_one {
        true => Ok(Triggers::figures()),
        false => figures_of(ctx, program),
    }
}

/// What a figure is of, and nothing where no program that runs says it.
pub(crate) fn of(ctx: &QueryCtx, figure: &str) -> Result<Option<Of>, Error> {
    let (said, percentile) = figure_and_percentile(figure);
    let Some((name, word)) = said.split_once(':') else {
        return Ok(None);
    };
    let is_meant = |own: &Own| {
        let has_it = percentile.is_none() | (own.figure.takes == Takes::Spread);
        (own.word == word) & has_it
    };
    for program in may_be_called(name) {
        if !runs_so_called(ctx, &program)? {
            continue;
        }
        let own = says(ctx, program)?.into_iter().find(is_meant);
        if let Some(own) = own {
            return Ok(Some(own.figure.of));
        }
    }
    Ok(None)
}
