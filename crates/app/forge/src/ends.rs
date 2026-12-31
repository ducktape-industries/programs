//! When the work an op started is over: with the checks it started, which the program in the role `ci`
//! ends, with the merge its change waits in line for, which forge ends itself, or with its answer.
use ::program::{Ctx, Error, ExecCtx, QueryCtx, Ticket};
use awaits_role::{Ending, Ends as _, WorkEnd, WorkWent};
use borsh::BorshSerialize;

use crate::ci::Told;
use crate::{Op, OpReply};

/// Work of forge's that goes on after an op's answer.
#[derive(BorshSerialize)]
pub(crate) enum Work {
    /// The checks a call of the program in the role `ci` started.
    Checks(Ticket),
    /// A change's place in its merge line.
    Merge { repo: String, n: u64 },
}

/// What an op's end is.
pub(crate) enum EndsWith {
    Checks,
    Merge { repo: String, n: u64 },
    Answer,
}

pub(crate) fn of(op: &Op) -> EndsWith {
    match op {
        Op::Push { .. }
        | Op::Receive { .. }
        | Op::Merge { .. }
        | Op::SquashMerge { .. }
        | Op::Rebase { .. }
        | Op::ChangeOpen { .. }
        | Op::ChangeRepoint { .. }
        | Op::Dispatch { .. }
        | Op::Tool(_) => EndsWith::Checks,
        Op::MergeAsk { repo, n, .. } => EndsWith::Merge {
            repo: repo.clone(),
            n: *n,
        },
        _ => EndsWith::Answer,
    }
}

pub(crate) async fn told(
    ctx: &Ctx,
    ends: EndsWith,
    stood_already: bool,
) -> Result<Option<OpReply>, Error> {
    match ends {
        EndsWith::Checks => {
            let somebody_waits = ctx.called_as().is_some();
            match crate::ci::told(ctx, somebody_waits).await? {
                Some(told) if somebody_waits => heard_of_its_checks(ctx, told)?,
                _ => ctx.ending(Ending::Now)?,
            }
            Ok(None)
        }
        EndsWith::Merge { repo, n } => {
            if !stood_already {
                crate::line::entered(ctx, &repo, n).await?;
            }
            crate::ci::told(ctx, false).await?;
            let became = match stood_already {
                true => None,
                false => Some(crate::line::became(ctx, &repo, n)?),
            };
            let ending = match crate::line::waiting_of(ctx, &repo, n)? {
                Some(_) => {
                    let about = change_address(ctx, &repo, n);
                    Ending::later(&Work::Merge { repo, n }, about)
                }
                None => Ending::Now,
            };
            ctx.ending(ending)?;
            Ok(became)
        }
        EndsWith::Answer => {
            crate::ci::told(ctx, false).await?;
            Ok(None)
        }
    }
}

fn heard_of_its_checks(ctx: &Ctx, told: Told) -> Result<(), Error> {
    let checks = Work::Checks(told.ticket);
    match told.refused {
        None => ctx.ending_with(told.ticket, &checks),
        Some(refused) => {
            ctx.ending(Ending::later(&checks, None::<String>))?;
            ctx.end(&checks, WorkEnd::failed(refused.message))
        }
    }
}

fn change_address(ctx: &QueryCtx, repo: &str, n: u64) -> Option<String> {
    let tail = crate::change_path(repo, n);
    let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
    ducklink::path(&ctx.env().program, &tail)
}

pub(crate) fn merge_ended(
    ctx: &ExecCtx,
    repo: &str,
    n: u64,
    went: WorkWent,
    said: String,
) -> Result<(), Error> {
    crate::merge_times::ended(ctx, repo, n, went)?;
    let link = change_address(ctx, repo, n);
    let repo = repo.to_owned();
    let outcome = WorkEnd {
        went,
        said,
        link,
        data: None,
    };
    ctx.end(&Work::Merge { repo, n }, outcome)
}
