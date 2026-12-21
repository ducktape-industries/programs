//! How a change a link names stands: over, in its merge line, or whose move it is, the first of its
//! reviewers still asked for a review (as `ReviewRequests` lists them), then its author's.
use ::program::preview::Tone;
use ::program::{Error, QueryCtx};
use store::standings::{On, Stage, Standing};

use crate::change_queries::asks_review;
use crate::state::{CHANGES, MERGE_PLACE};
use crate::{Change, ChangeState, Principal};

const CHECKS: &str = "its checks";

pub(crate) fn standing(ctx: &QueryCtx, path: &[String]) -> Result<Option<Standing>, Error> {
    let Some((repo, n)) = crate::change_link(path) else {
        return Ok(None);
    };
    let Some(change) = CHANGES.get(ctx, &(repo.clone(), n))? else {
        return Ok(None);
    };
    let over = |word: &str, tone: Tone| Stage::Over {
        word: word.to_owned(),
        tone,
    };
    let stage = match change.state {
        ChangeState::Merged => over("Merged", Tone::Good),
        ChangeState::Closed => over("Closed", Tone::Quiet),
        ChangeState::Open => open(ctx, &repo, &change)?,
    };
    Ok(Some(Standing {
        stage,
        since: change.updated_time,
    }))
}

fn open(ctx: &QueryCtx, repo: &str, change: &Change) -> Result<Stage, Error> {
    let in_its_merge_line = MERGE_PLACE.has(ctx, &(repo.to_owned(), change.n));
    if in_its_merge_line {
        return Ok(Stage::Waiting {
            on: On::Words(CHECKS.to_owned()),
        });
    }
    let whose_move = asked_reviewer(ctx, repo, change)?.unwrap_or(&change.author);
    Ok(match Principal::account(whose_move) {
        Some(account) => Stage::Waiting {
            on: On::Account(account),
        },
        None => Stage::UnderWay,
    })
}

fn asked_reviewer<'a>(
    ctx: &QueryCtx,
    repo: &str,
    change: &'a Change,
) -> Result<Option<&'a Principal>, Error> {
    for reviewer in &change.reviewers {
        if asks_review(ctx, repo, change, reviewer)? {
            return Ok(Some(reviewer));
        }
    }
    Ok(None)
}
