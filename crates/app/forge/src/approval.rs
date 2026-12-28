//! Whether a change is approved, as forge last announced it: by the rule its merge is held to where
//! its repository requires a review (`changes::reviewed`), whether or not it does. It is judged in a
//! run of its own after each thing that may move it, since the rule may read a long history, which
//! the review or the push that moved it doesn't pay for.
use ::program::{Error, ExecCtx, QueryCtx};
use scheduler_contract::run_apart;

use crate::state::{APPROVED, load_change, load_repo, parse_oid, repo_hash};
use crate::{Change, ChangeState, Op, Verdict, Watched};

/// Judges a change again after an event that may have moved its approval, and forgets one that is over.
pub(crate) fn after(ctx: &ExecCtx, event: &Watched) -> Result<(), Error> {
    let (repo, n) = match event {
        Watched::Merged { repo, n, .. } | Watched::Closed { repo, n, .. } => {
            APPROVED.remove(ctx, &(repo.clone(), *n));
            return Ok(());
        }
        Watched::Reviewed {
            verdict: Verdict::Comment,
            ..
        } => return Ok(()),
        Watched::Reviewed { repo, n, .. }
        | Watched::Head { repo, n, .. }
        | Watched::Edited { repo, n, .. } => (repo, *n),
        _ => return Ok(()),
    };
    judge_apart(ctx, repo, &load_change(ctx, repo, n)?);
    Ok(())
}

/// Books the judgement of a change. One nobody ever approved has no approval to lose.
pub(crate) fn judge_apart(ctx: &ExecCtx, repo: &str, change: &Change) {
    if change.verdicts.approve > 0 {
        let (repo, n) = (repo.to_owned(), change.n);
        let judge = Op::TellApproval { repo, n };
        run_apart(ctx, ctx.env().program.clone(), abi::encode(&judge));
    }
}

fn is_approved(ctx: &QueryCtx, repo: &str, change: &Change) -> Result<bool, Error> {
    let (source, _) = crate::change_heads::load(ctx, repo, change)?;
    let Some(source) = source else {
        return Ok(false);
    };
    let hash = repo_hash(&load_repo(ctx, repo)?);
    crate::changes::reviewed(ctx, repo, change, &parse_oid(hash, &source)?)
}

/// Announces that an open change is approved, or no more, where that moved since it was last told.
pub(crate) fn tell(ctx: &ExecCtx, repo: &str, n: u64) -> Result<(), Error> {
    let change = load_change(ctx, repo, n)?;
    if change.state != ChangeState::Open {
        return Ok(());
    }
    let told = (repo.to_owned(), n);
    let approved = is_approved(ctx, repo, &change)?;
    if approved == APPROVED.has(ctx, &told) {
        return Ok(());
    }
    match approved {
        true => APPROVED.insert(ctx, &told),
        false => APPROVED.remove(ctx, &told),
    }
    crate::announced::approval(ctx, repo, n, approved);
    Ok(())
}
