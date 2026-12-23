//! The merge line: each target branch's changes waiting to land, the squash of its front change
//! staged on the target's head, and the required statuses on that commit that land or drop it.
use ::program::{
    Ctx, Error, ExecCtx, MessageId, Outcome, QueryCtx, Reply, not_found, stale, unauthorized,
    wrong_state,
};
use store::Listing;

use crate::state::{
    MERGE_ASKS, MERGE_BY_COMMIT, MERGE_LEFT, MERGE_LINE, MERGE_PLACE, MERGE_STAGED, MERGE_STAGING,
    STATUS_REQUIRED, STATUSES, load_change, load_ref, load_repo, next, parse_oid, protected,
    repo_hash, resolve, set_ref,
};
use crate::{
    CheckState, MergeLeft, MergeWaiting, MergedHeads, Op, OpReply, PageResponse, Principal, Repo,
    StagedMerge, Watched,
};
use std::collections::BTreeSet;

type Line = (String, Vec<u8>);

fn line_of(repo: &str, into: &[u8]) -> Line {
    (repo.to_owned(), into.to_vec())
}

fn front(ctx: &QueryCtx, line: &Line) -> Result<Option<(u64, MergeWaiting)>, Error> {
    let first = MERGE_LINE.scan(ctx, MERGE_LINE.prefix_of(line).limit(1))?;
    Ok(first
        .into_iter()
        .next()
        .map(|((_, _, seq), waiting)| (seq, waiting)))
}

fn short(commit: &str) -> &str {
    commit.get(..12).unwrap_or(commit)
}

pub(crate) fn enter(
    ctx: &ExecCtx,
    actor: &Principal,
    repo: &str,
    n: u64,
    expected_from: &str,
) -> Result<(), Error> {
    let hash = repo_hash(&load_repo(ctx, repo)?);
    let change = load_change(ctx, repo, n)?;
    crate::changes::require_open(&change)?;
    let expected = parse_oid(hash, expected_from)?;
    let source = resolve(ctx, repo, &change.from, hash)?;
    if source != expected {
        return Err(stale(format!(
            "change {n}'s source is at {}, not expected_from {}",
            source.to_hex(),
            expected.to_hex()
        )));
    }
    crate::changes::require_review(ctx, repo, Some(&change), source)?;
    let place = (repo.to_owned(), n);
    if MERGE_PLACE.has(ctx, &place) {
        return Err(wrong_state(format!(
            "change {n} is in its merge line already: MergeLeave takes it out"
        )));
    }
    let seq = next(MERGE_ASKS.get(ctx)?.unwrap_or(0))?;
    MERGE_ASKS.put(ctx, &seq);
    let waiting = MergeWaiting {
        n,
        source: source.to_hex(),
        by: actor.clone(),
    };
    MERGE_LINE.put(ctx, &(repo.to_owned(), change.into.clone(), seq), &waiting);
    MERGE_PLACE.put(ctx, &place, &(change.into.clone(), seq));
    MERGE_LEFT.remove(ctx, &place);
    Ok(())
}

pub(crate) async fn entered(ctx: &Ctx, repo: &str, n: u64) -> Result<(), Error> {
    let line = line_of(repo, &load_change(ctx, repo, n)?.into);
    let front_is_staged = MERGE_STAGED.has(ctx, &line);
    if !front_is_staged {
        let itself = ctx.env().program.clone();
        let step = abi::encode(&stage_of(&line));
        if let Err(refused) = ctx.call_raw(itself, step).await {
            step_refused(ctx, &line, &refused.message)?;
        }
    }
    ctx.set_return_data(abi::encode(&became(ctx, repo, n)?));
    Ok(())
}

fn became(ctx: &QueryCtx, repo: &str, n: u64) -> Result<OpReply, Error> {
    let height = ctx.env().height;
    if let Some(left) = last_left(ctx, repo, n)? {
        return Ok(OpReply::Left {
            height,
            n,
            reason: left.reason,
        });
    }
    Ok(match load_change(ctx, repo, n)?.merge_oid {
        Some(oid) => OpReply::Merged {
            height,
            oid,
            change: Some(n),
        },
        None => OpReply::Change { height, n },
    })
}

pub(crate) fn last_left(ctx: &QueryCtx, repo: &str, n: u64) -> Result<Option<MergeLeft>, Error> {
    MERGE_LEFT.get(ctx, &(repo.to_owned(), n))
}

pub(crate) fn leave(ctx: &ExecCtx, repo: &str, n: u64) -> Result<OpReply, Error> {
    load_repo(ctx, repo)?;
    let was_waiting = left(ctx, repo, n, "it was taken out of the merge line")?;
    if !was_waiting {
        return Err(wrong_state(format!("change {n} is in no merge line")));
    }
    Ok(OpReply::Change {
        height: ctx.env().height,
        n,
    })
}

pub(crate) fn left(ctx: &ExecCtx, repo: &str, n: u64, reason: &str) -> Result<bool, Error> {
    let place = (repo.to_owned(), n);
    let Some((into, seq)) = MERGE_PLACE.get(ctx, &place)? else {
        return Ok(false);
    };
    let line = line_of(repo, &into);
    let was_front = front(ctx, &line)?.is_some_and(|(front_seq, _)| front_seq == seq);
    MERGE_PLACE.remove(ctx, &place);
    MERGE_LINE.remove(ctx, &(repo.to_owned(), into.clone(), seq));
    let left = MergeLeft {
        into: into.clone(),
        reason: reason.to_owned(),
        height: ctx.env().height,
    };
    MERGE_LEFT.put(ctx, &place, &left);
    if was_front {
        unstage(ctx, &line)?;
        restage(ctx, &line);
    }
    let event = Watched::Left {
        repo: repo.to_owned(),
        n,
        into,
        reason: reason.to_owned(),
    };
    crate::watchers::tell(ctx, &event)?;
    Ok(true)
}

fn waiting_of(ctx: &QueryCtx, repo: &str, n: u64) -> Result<Option<MergeWaiting>, Error> {
    let Some((into, seq)) = MERGE_PLACE.get(ctx, &(repo.to_owned(), n))? else {
        return Ok(None);
    };
    let waiting = MERGE_LINE
        .get(ctx, &(repo.to_owned(), into, seq))?
        .ok_or_else(|| not_found(format!("change {n}'s place in its merge line is missing")))?;
    Ok(Some(waiting))
}

pub(crate) fn source_moved(ctx: &ExecCtx, repo: &str, n: u64, head: &str) -> Result<(), Error> {
    let Some(waiting) = waiting_of(ctx, repo, n)? else {
        MERGE_LEFT.remove(ctx, &(repo.to_owned(), n));
        return Ok(());
    };
    if waiting.source == head {
        return Ok(());
    }
    let reason = format!(
        "its source moved to {}, past the head {} it was asked at",
        short(head),
        short(&waiting.source)
    );
    left(ctx, repo, n, &reason).map(|_| ())
}

pub(crate) fn target_moved(ctx: &ExecCtx, repo: &str, into: &[u8]) -> Result<(), Error> {
    let line = line_of(repo, into);
    let waiting = front(ctx, &line)?.is_some();
    if !waiting {
        return Ok(());
    }
    unstage(ctx, &line)?;
    restage(ctx, &line);
    Ok(())
}

pub(crate) fn status_reported(ctx: &ExecCtx, repo: &str, commit: &str) -> Result<(), Error> {
    let key = (repo.to_owned(), commit.to_owned());
    let Some(into) = MERGE_BY_COMMIT.get(ctx, &key)? else {
        return Ok(());
    };
    restage(ctx, &line_of(repo, &into));
    Ok(())
}

pub(crate) fn replied(ctx: &ExecCtx, id: &MessageId, outcome: &Outcome) -> Result<(), Error> {
    let Some(line) = MERGE_STAGING.get(ctx, &id.seq)? else {
        return Ok(());
    };
    MERGE_STAGING.remove(ctx, &id.seq);
    let Outcome::Rejected(refused) = outcome else {
        return Ok(());
    };
    step_refused(ctx, &line, &refused.message)
}

pub(crate) fn ci_refused(
    ctx: &ExecCtx,
    repo: &str,
    into: &[u8],
    commit: &str,
    refusal: &str,
) -> Result<(), Error> {
    let staged = MERGE_STAGED.get(ctx, &line_of(repo, into))?;
    let still = staged.filter(|staged| staged.commit == commit);
    let Some(staged) = still else {
        return Ok(());
    };
    if !crate::checks::waits_for_ci(ctx, repo, commit)? {
        return Ok(());
    }
    let reason = format!(
        "ci, whose statuses {repo} requires, refused its merge commit {}: {refusal}",
        short(commit)
    );
    left(ctx, repo, staged.n, &reason).map(|_| ())
}

pub(crate) fn tell_ci_what_waits_for_it(ctx: &ExecCtx) -> Result<(), Error> {
    for ((repo, into), staged) in MERGE_STAGED.all(ctx)? {
        if crate::checks::waits_for_ci(ctx, &repo, &staged.commit)? {
            crate::ci::tell(ctx, &staged_event(&repo, &into, &staged));
        }
    }
    Ok(())
}

fn staged_event(repo: &str, into: &[u8], staged: &StagedMerge) -> Watched {
    Watched::Staged {
        repo: repo.to_owned(),
        n: staged.n,
        into: into.to_vec(),
        commit: staged.commit.clone(),
    }
}

fn step_refused(ctx: &ExecCtx, line: &Line, refusal: &str) -> Result<(), Error> {
    let Some((_, waiting)) = front(ctx, line)? else {
        return Ok(());
    };
    let reason = format!("its merge step was refused: {refusal}");
    left(ctx, &line.0, waiting.n, &reason).map(|_| ())
}

pub(crate) fn stage(ctx: &ExecCtx, repo: &str, into: &[u8]) -> Result<(), Error> {
    let env = ctx.env();
    let from_forge = env.sending_program()? == env.program;
    if !from_forge {
        return Err(unauthorized("only forge stages its merge lines"));
    }
    let line = line_of(repo, into);
    let Some((_, waiting)) = front(ctx, &line)? else {
        return unstage(ctx, &line);
    };
    let hash = repo_hash(&load_repo(ctx, repo)?);
    let Some(target) = load_ref(ctx, repo, into, hash)? else {
        return left(ctx, repo, waiting.n, "its target branch is gone").map(|_| ());
    };
    let staged_on_target = MERGE_STAGED
        .get(ctx, &line)?
        .is_some_and(|staged| staged.n == waiting.n && staged.base == target.to_hex());
    if staged_on_target {
        return settle(ctx, &line);
    }
    unstage(ctx, &line)?;
    let commit = match crate::changes::squash_for_line(ctx, repo, hash, &waiting, target) {
        Ok(commit) => commit.to_hex(),
        Err(refused) => {
            let reason = format!(
                "its squash on {} could not be built: {}",
                short(&target.to_hex()),
                refused.message
            );
            return left(ctx, repo, waiting.n, &reason).map(|_| ());
        }
    };
    let staged = StagedMerge {
        n: waiting.n,
        source: waiting.source,
        base: target.to_hex(),
        commit: commit.clone(),
    };
    MERGE_STAGED.put(ctx, &line, &staged);
    MERGE_BY_COMMIT.put(ctx, &(repo.to_owned(), commit.clone()), &into.to_vec());
    crate::collect::reached(ctx, &crate::collect::hex_roots([&Some(commit)]))?;
    crate::watchers::tell(ctx, &staged_event(repo, into, &staged))?;
    settle(ctx, &line)
}

pub(crate) fn restage_repo(ctx: &ExecCtx, repo: &str) -> Result<(), Error> {
    let staged = MERGE_STAGED.scan(ctx, MERGE_STAGED.prefix_of(&repo.to_owned()))?;
    for (line, _) in staged {
        unstage(ctx, &line)?;
        restage(ctx, &line);
    }
    Ok(())
}

fn unstage(ctx: &ExecCtx, line: &Line) -> Result<(), Error> {
    if let Some(staged) = MERGE_STAGED.get(ctx, line)? {
        MERGE_STAGED.remove(ctx, line);
        MERGE_BY_COMMIT.remove(ctx, &(line.0.clone(), staged.commit));
    }
    Ok(())
}

fn stage_of(line: &Line) -> Op {
    Op::MergeStage {
        repo: line.0.clone(),
        into: line.1.clone(),
    }
}

fn restage(ctx: &ExecCtx, line: &Line) {
    let id = ctx.emit(ctx.env().program.clone(), &stage_of(line), Reply::Wanted);
    MERGE_STAGING.put(ctx, &id.seq, line);
}

fn settle(ctx: &ExecCtx, line: &Line) -> Result<(), Error> {
    let Some(staged) = MERGE_STAGED.get(ctx, line)? else {
        return Ok(());
    };
    let repo = &line.0;
    let mut waiting = false;
    for (context, reporter) in crate::checks::required(ctx, repo)? {
        let key = (
            repo.clone(),
            staged.commit.clone(),
            reporter.clone(),
            context.clone(),
        );
        let state = STATUSES.get(ctx, &key)?.map(|status| status.state);
        match state {
            Some(CheckState::Passed) => {}
            Some(CheckState::Pending) | None => {
                if let Some(why) = crate::checks::never_comes(ctx, &context, &reporter)? {
                    return left(ctx, repo, staged.n, &why).map(|_| ());
                }
                waiting = true;
            }
            Some(ended) => {
                let reason = format!(
                    "{context} {} on its merge commit {}",
                    ended.word(),
                    short(&staged.commit)
                );
                return left(ctx, repo, staged.n, &reason).map(|_| ());
            }
        }
    }
    if waiting {
        return Ok(());
    }
    land(ctx, line, staged)
}

fn land(ctx: &ExecCtx, line: &Line, staged: StagedMerge) -> Result<(), Error> {
    let (repo, into) = line;
    let hash = repo_hash(&load_repo(ctx, repo)?);
    let change = load_change(ctx, repo, staged.n)?;
    let source = parse_oid(hash, &staged.source)?;
    if let Err(refused) = crate::changes::require_review(ctx, repo, Some(&change), source) {
        return left(ctx, repo, staged.n, &refused.message).map(|_| ());
    }
    let Some(waiting) = waiting_of(ctx, repo, staged.n)? else {
        return Err(not_found(format!(
            "change {} is staged but waits in no merge line",
            staged.n
        )));
    };
    let place = (repo.clone(), staged.n);
    if let Some((_, seq)) = MERGE_PLACE.get(ctx, &place)? {
        MERGE_LINE.remove(ctx, &(repo.clone(), into.clone(), seq));
    }
    MERGE_PLACE.remove(ctx, &place);
    unstage(ctx, line)?;
    let commit = parse_oid(hash, &staged.commit)?;
    let heads = MergedHeads {
        source: staged.source,
        target: staged.base,
    };
    crate::changes::merged(ctx, &waiting.by, repo, change, heads, &commit)?;
    set_ref(ctx, repo, into, &commit)
}

fn requires_statuses(ctx: &QueryCtx, repo: &str) -> Result<bool, Error> {
    let required =
        STATUS_REQUIRED.scan(ctx, STATUS_REQUIRED.prefix_of(&repo.to_owned()).limit(1))?;
    Ok(!required.is_empty())
}

pub(crate) fn moved_only_by_their_line(
    ctx: &QueryCtx,
    name: &str,
    repo: &Repo,
    references: &[Vec<u8>],
) -> Result<BTreeSet<Vec<u8>>, Error> {
    if !requires_statuses(ctx, name)? {
        return Ok(BTreeSet::new());
    }
    Ok(references
        .iter()
        .filter(|reference| protected(ctx, name, repo, reference))
        .cloned()
        .collect())
}

pub(crate) fn refuse_outside_the_line(ctx: &QueryCtx, repo: &str) -> Result<(), Error> {
    if !requires_statuses(ctx, repo)? {
        return Ok(());
    }
    Err(wrong_state(format!(
        "{repo} requires statuses on the commit a merge lands, so its changes merge through their target's merge line: MergeAsk"
    )))
}

pub(crate) fn waiting(
    ctx: &QueryCtx,
    repo: &str,
    into: &[u8],
    listing: &Listing,
) -> Result<(Option<StagedMerge>, PageResponse<MergeWaiting>), Error> {
    load_repo(ctx, repo)?;
    let line = line_of(repo, into);
    let staged = MERGE_STAGED.get(ctx, &line)?;
    let page = MERGE_LINE
        .page_of(ctx, &line, listing)?
        .map(|(_, waiting)| waiting);
    Ok((staged, page))
}
