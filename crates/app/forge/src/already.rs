//! An op that asks for what already stands, where running it again would refuse, tell everyone twice,
//! throw tested squashes away or list the repository as written to. It answers what stands and
//! changes nothing, and is still judged as the op is (`program::ran`). What stands otherwise than
//! asked is the op's own to refuse.
use ::program::{Error, QueryCtx};
use gitcore::Hash;

use crate::changes::{as_kept, check_branch};
use crate::checks::is_required;
use crate::state::{
    AUTHORED, INITIAL_REF_TARGETS, LIVES_AT, MERGE_PLACE, STATUS_REQUIRED, archived, load_change,
    load_ref, load_repo, load_review, parse_oid, ref_key, repo_hash,
};
use crate::{Change, ChangeState, Op, OpReply, Principal, ReviewDraft, Verdict};

pub(crate) enum Asked {
    Anew,
    Stands(Option<OpReply>),
}

pub(crate) fn asked(ctx: &QueryCtx, actor: &Principal, op: &Op) -> Result<Asked, Error> {
    if repository_stands(ctx, op)? {
        return Ok(Asked::Stands(None));
    }
    Ok(match answer_stands(ctx, actor, op)? {
        Some(reply) => Asked::Stands(Some(reply)),
        None => Asked::Anew,
    })
}

fn repository_stands(ctx: &QueryCtx, op: &Op) -> Result<bool, Error> {
    Ok(match op {
        Op::Archive {
            repo,
            archived: asked,
        } => {
            load_repo(ctx, repo)?;
            *asked == archived(ctx, repo)
        }
        Op::LivesAt { repo, at } => {
            load_repo(ctx, repo)?;
            LIVES_AT.get(ctx, repo)? == *at
        }
        Op::DeleteBranch { repo, branch, .. } => {
            let hash = repo_hash(&load_repo(ctx, repo)?);
            check_branch(branch)?;
            let was_a_branch = INITIAL_REF_TARGETS.has(ctx, &ref_key(repo, branch));
            was_a_branch && load_ref(ctx, repo, branch, hash)?.is_none()
        }
        _ => false,
    })
}

fn answer_stands(ctx: &QueryCtx, actor: &Principal, op: &Op) -> Result<Option<OpReply>, Error> {
    let height = ctx.env().height;
    let as_it_is = |n: u64| OpReply::Change { height, n };
    Ok(match op {
        Op::RequireStatus {
            repo,
            context,
            reporter,
            required,
        } => {
            load_repo(ctx, repo)?;
            let stands = STATUS_REQUIRED.get(ctx, &(repo.clone(), context.clone()))?;
            let as_asked = stands.as_ref() == required.then_some(reporter);
            let says = || is_required(ctx, repo, context, *required);
            as_asked.then(says).transpose()?
        }
        Op::ChangeClose { repo, n } => {
            let closed = load_change(ctx, repo, *n)?.state == ChangeState::Closed;
            closed.then(|| as_it_is(*n))
        }
        Op::ReviewSubmit { repo, n, review } => {
            let hash = repo_hash(&load_repo(ctx, repo)?);
            load_change(ctx, repo, *n)?;
            let stands = verdict_that_stands(ctx, hash, (repo, *n, actor), review)?;
            stands.map(|id| OpReply::Review { height, n: *n, id })
        }
        Op::MergeLeave { repo, n } => {
            let landed = load_change(ctx, repo, *n)?.state == ChangeState::Merged;
            let waits = MERGE_PLACE.has(ctx, &(repo.clone(), *n));
            (!waits && !landed).then(|| as_it_is(*n))
        }
        Op::MergeAsk {
            repo,
            n,
            expected_from,
        } => {
            let hash = repo_hash(&load_repo(ctx, repo)?);
            let change = load_change(ctx, repo, *n)?;
            let source = parse_oid(hash, expected_from)?.to_hex();
            let place = crate::line::waiting_of(ctx, repo, *n)?;
            let waits = place.is_some_and(|(_, waiting)| waiting.source == source);
            merged_from(&change, &source, height).or_else(|| waits.then(|| as_it_is(*n)))
        }
        Op::Merge {
            repo,
            into,
            expected_from,
            change: Some(n),
            ..
        }
        | Op::SquashMerge {
            repo,
            into,
            expected_from,
            message: None,
            change: Some(n),
            ..
        } => {
            let hash = repo_hash(&load_repo(ctx, repo)?);
            let change = load_change(ctx, repo, *n)?;
            let source = parse_oid(hash, expected_from)?.to_hex();
            merged_from(&change, &source, height).filter(|_| change.into == *into)
        }
        _ => None,
    })
}

fn merged_from(change: &Change, source: &str, height: u64) -> Option<OpReply> {
    let heads = change.merged_heads.as_ref()?;
    let oid = change.merge_oid.clone()?;
    (heads.source == source).then_some(OpReply::Merged {
        height,
        oid,
        change: Some(change.n),
    })
}

fn verdict_that_stands(
    ctx: &QueryCtx,
    hash: Hash,
    (repo, n, actor): (&str, u64, &Principal),
    draft: &ReviewDraft,
) -> Result<Option<u64>, Error> {
    if draft.verdict == Verdict::Comment {
        return Ok(None);
    }
    let theirs = AUTHORED.prefix_of(&(repo.to_owned(), n, actor.clone()));
    let Some((_, _, _, newest)) = AUTHORED.scan(ctx, theirs.reverse().limit(1))?.pop() else {
        return Ok(None);
    };
    let same = load_review(ctx, repo, n, newest)?.draft == as_kept(hash, draft.clone())?;
    Ok(same.then_some(newest))
}
