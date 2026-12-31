//! The merge line: each target branch's changes waiting to land, front first. As many as the
//! repository's depth are tested at once: the front one's squash on the target's head, each next
//! one's on the squash in front of it. One whose squash has no check left to run is no longer tested,
//! so the next change is, on that squash. Only the front change lands or leaves by its test. One whose
//! test says it would leave is stepped over: it holds its place, and nothing is tested on it. A
//! change comes in at its turn, the ask it first came in by, behind what is tested already.
use ::program::{
    Ctx, Error, ExecCtx, QueryCtx, Range, Reply, invalid, not_found, stale, unauthorized,
    wrong_state,
};
use abi::open::Open;
use awaits_role::WorkWent;
use gitcore::Oid;
use gitcore::walk::{Verdict, is_ancestor, merge_bases};
use identity_role::CallsAccount as _;
use scheduler_role::{RunRefused, When};
use store::Listing;

use crate::made_from::ThroughSquashes;
use crate::objects::ObjectStore;
use crate::ops::cap;
use crate::state::{
    MERGE_ASKED_AT, MERGE_ASKS, MERGE_BY_COMMIT, MERGE_DEPTH, MERGE_LEFT, MERGE_LINE, MERGE_MOVED,
    MERGE_PLACE, MERGE_STAGED, MERGE_TESTED, MERGE_TURN, REVIEW_REQUIRED, STATUS_REQUIRED,
    load_bounds, load_change, load_ref, load_repo, next, parse_oid, protected, repo_hash, resolve,
    set_ref,
};
use crate::{
    CheckState, MergeLeft, MergeTested, MergeWaiting, MergedHeads, Op, OpReply, PageResponse,
    Principal, RefusedMerge, Repo, StagedMerge, Watched,
};
use std::collections::BTreeSet;

const THE_FRONT_ALONE: u64 = 1;

type Line = (String, Vec<u8>);

fn line_of(repo: &str, into: &[u8]) -> Line {
    (repo.to_owned(), into.to_vec())
}

fn moved_in(line: &Line, n: u64) -> (String, Vec<u8>, u64) {
    (line.0.clone(), line.1.clone(), n)
}

fn place_at(line: &Line, seq: u64) -> (String, Vec<u8>, u64) {
    (line.0.clone(), line.1.clone(), seq)
}

fn short(commit: &str) -> &str {
    commit.get(..12).unwrap_or(commit)
}

/// A place whose turn to be tested has come, with no test on the commit in front of it.
struct Untested {
    seq: u64,
    waiting: MergeWaiting,
    base: String,
}

/// The one thing a merge line has to do next.
enum Work {
    Follow(u64),
    Stage(Untested),
    Land(StagedMerge),
    Leave { n: u64, reason: String, turn: Turn },
}

/// What becomes of the turn of a change that leaves its line: it is over where a required check
/// failed on the change or somebody took it out, and kept where anything else stood in its way.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Turn {
    Kept,
    Over,
}

type Place = (u64, MergeWaiting);

fn front_of(ctx: &QueryCtx, line: &Line) -> Result<Option<Place>, Error> {
    first_in(ctx, MERGE_LINE.prefix_of(line))
}

fn next_behind(ctx: &QueryCtx, line: &Line, seq: u64) -> Result<Option<Place>, Error> {
    let last = MERGE_LINE.key(&place_at(line, seq));
    first_in(ctx, MERGE_LINE.prefix_of(line).after(last))
}

fn first_in(ctx: &QueryCtx, places: Range) -> Result<Option<Place>, Error> {
    let first = MERGE_LINE.scan(ctx, places.limit(1))?.pop();
    Ok(first.map(|((_, _, seq), waiting)| (seq, waiting)))
}

fn next_work(ctx: &QueryCtx, line: &Line) -> Result<Option<Work>, Error> {
    let (repo, into) = line;
    let moved = MERGE_MOVED.scan(ctx, MERGE_MOVED.prefix_of(line).limit(1))?;
    if let Some((_, _, n)) = moved.into_iter().next() {
        return Ok(Some(Work::Follow(n)));
    }
    let Some((front, first)) = front_of(ctx, line)? else {
        return Ok(None);
    };
    let hash = repo_hash(&load_repo(ctx, repo)?);
    let Some(target) = load_ref(ctx, repo, into, hash)? else {
        let reason = "its target branch is gone".to_owned();
        let (n, turn) = (first.n, Turn::Kept);
        return Ok(Some(Work::Leave { n, reason, turn }));
    };
    let depth = depth(ctx, repo)?;
    let mut in_front = target.to_hex();
    let mut under_test = 0;
    let mut place = Some((front, first));
    while let Some((seq, waiting)) = place {
        let tested = MERGE_TESTED.get(ctx, &place_at(line, seq))?;
        let had_its_turn = tested.is_some();
        let Some(tested) = tested.filter(|tested| tested.base() == in_front) else {
            if !had_its_turn && under_test >= depth {
                return Ok(None);
            }
            if let Some(reason) = failed_head(ctx, repo, &waiting.source)? {
                let (n, turn) = (waiting.n, Turn::Over);
                return Ok(Some(Work::Leave { n, reason, turn }));
            }
            let base = in_front;
            return Ok(Some(Work::Stage(Untested { seq, waiting, base })));
        };
        let ends = if_it_were_the_front(ctx, repo, &tested)?;
        if seq == front && ends.is_some() {
            return Ok(ends);
        }
        let would_leave = matches!(ends, Some(Work::Leave { .. }));
        if let Some(staged) = tested.staged().filter(|_| !would_leave) {
            in_front.clone_from(&staged.commit);
            if ends.is_none() && crate::checks::one_runs_at(ctx, repo, &staged.commit)? {
                under_test += 1;
            }
        }
        place = next_behind(ctx, line, seq)?;
    }
    Ok(None)
}

pub(crate) fn failed_head(ctx: &QueryCtx, repo: &str, head: &str) -> Result<Option<String>, Error> {
    let failed: Vec<String> = crate::checks::required_on(ctx, repo, head)?
        .into_iter()
        .filter(|check| check.said == Some(CheckState::Failed))
        .map(|check| check.context)
        .collect();
    Ok((!failed.is_empty()).then(|| {
        format!(
            "{} failed on its head {}: push a fix, or run it again",
            failed.join(", "),
            short(head)
        )
    }))
}

fn if_it_were_the_front(
    ctx: &QueryCtx,
    repo: &str,
    tested: &MergeTested,
) -> Result<Option<Work>, Error> {
    let staged = match tested {
        MergeTested::Staged(staged) => staged,
        MergeTested::Refused(RefusedMerge { n, reason, .. }) => {
            let (n, reason, turn) = (*n, reason.clone(), Turn::Kept);
            return Ok(Some(Work::Leave { n, reason, turn }));
        }
    };
    let n = staged.n;
    let mut waits = false;
    for check in crate::checks::required_on(ctx, repo, &staged.commit)? {
        match check.said {
            Some(CheckState::Passed) => {}
            Some(CheckState::Pending) | None => {
                let never = crate::checks::never_comes(ctx, &check.context, &check.reporter)?;
                if let Some(reason) = never {
                    let turn = Turn::Kept;
                    return Ok(Some(Work::Leave { n, reason, turn }));
                }
                waits = true;
            }
            Some(ended) => {
                let reason = format!(
                    "{} {} on its merge commit {}",
                    check.context,
                    ended.word(),
                    short(&staged.commit)
                );
                let turn = match ended {
                    CheckState::Failed => Turn::Over,
                    _ => Turn::Kept,
                };
                return Ok(Some(Work::Leave { n, reason, turn }));
            }
        }
    }
    Ok((!waits).then(|| Work::Land(staged.clone())))
}

pub(crate) fn stage(ctx: &ExecCtx, repo: &str, into: &[u8]) -> Result<(), Error> {
    let env = ctx.env();
    let from_forge = env.sending_program()? == env.program;
    if !from_forge {
        return Err(unauthorized("only forge stages its merge lines"));
    }
    let line = line_of(repo, into);
    let work = match next_work(ctx, &line)? {
        Some(Work::Follow(n)) => return follow(ctx, &line, n),
        Some(Work::Stage(place)) => {
            build(ctx, &line, place)?;
            next_work(ctx, &line)?
        }
        work => work,
    };
    end_front_or_stage_on(ctx, &line, work)
}

fn end_front_or_stage_on(ctx: &ExecCtx, line: &Line, work: Option<Work>) -> Result<(), Error> {
    match work {
        Some(Work::Land(staged)) => land(ctx, line, staged),
        Some(Work::Leave { n, reason, turn }) => left(ctx, &line.0, n, &reason, turn).map(|_| ()),
        Some(Work::Follow(_) | Work::Stage(_)) => book_step(ctx, line),
        None => Ok(()),
    }
}

fn stage_of(line: &Line) -> Op {
    Op::MergeStage {
        repo: line.0.clone(),
        into: line.1.clone(),
    }
}

fn book_step(ctx: &ExecCtx, line: &Line) -> Result<(), Error> {
    let env = ctx.env();
    let scheduler = env.role(abi::role::SCHEDULER)?.clone();
    let (repo, into) = line.clone();
    let step = scheduler_role::Op::Book {
        when: When::Height(env.height.saturating_add(1)),
        target: env.program.clone(),
        payload: abi::encode(&stage_of(line)),
        told: Some(RunRefused::told_as(|refused| Op::MergeStageRefused {
            repo,
            into,
            refused,
        })),
    };
    ctx.emit(scheduler, &step, Reply::None);
    Ok(())
}

fn go_on(ctx: &ExecCtx, line: &Line) -> Result<(), Error> {
    match next_work(ctx, line)? {
        Some(_) => book_step(ctx, line),
        None => Ok(()),
    }
}

fn set_tested(
    ctx: &ExecCtx,
    line: &Line,
    seq: u64,
    tested: Option<&MergeTested>,
) -> Result<(), Error> {
    let place = place_at(line, seq);
    let by_commit = |staged: &StagedMerge| (line.0.clone(), staged.commit.clone());
    let before = MERGE_TESTED.get(ctx, &place)?;
    let before = before.as_ref().and_then(MergeTested::staged);
    if let Some(before) = before {
        MERGE_BY_COMMIT.remove(ctx, &by_commit(before));
    }
    let staged = tested.and_then(MergeTested::staged);
    if let Some(staged) = staged {
        MERGE_BY_COMMIT.put(ctx, &by_commit(staged), &line.1);
        crate::merge_times::built(ctx, &line.0, staged.n)?;
    }
    let [old, new] = [before, staged].map(|staged| staged.map(|staged| staged.commit.as_str()));
    crate::roots::squash_moves(ctx, old, new)?;
    match tested {
        Some(tested) => MERGE_TESTED.put(ctx, &place, tested),
        None => MERGE_TESTED.remove(ctx, &place),
    }
    Ok(())
}

fn unbuilt(base: &str, refused: &Error) -> String {
    format!(
        "its squash on {} could not be built, and once that is settled and it is asked again it has its turn back: {}",
        short(base),
        refused.message
    )
}

fn build(ctx: &ExecCtx, line: &Line, place: Untested) -> Result<(), Error> {
    let (repo, into) = line;
    let Untested { seq, waiting, base } = place;
    let hash = repo_hash(&load_repo(ctx, repo)?);
    let on = parse_oid(hash, &base)?;
    let commit = match crate::changes::squash_for_line(ctx, repo, hash, &waiting, on) {
        Ok(commit) => commit.to_hex(),
        Err(refused) => {
            let reason = unbuilt(&base, &refused);
            let n = waiting.n;
            let refused = MergeTested::Refused(RefusedMerge { n, base, reason });
            return set_tested(ctx, line, seq, Some(&refused));
        }
    };
    let staged = StagedMerge {
        n: waiting.n,
        source: waiting.source,
        base,
        commit,
    };
    let told = staged_event(repo, into, &staged);
    set_tested(ctx, line, seq, Some(&MergeTested::Staged(staged)))?;
    crate::watchers::tell(ctx, &told)
}

fn land(ctx: &ExecCtx, line: &Line, staged: StagedMerge) -> Result<(), Error> {
    let (repo, into) = line;
    let hash = repo_hash(&load_repo(ctx, repo)?);
    let change = load_change(ctx, repo, staged.n)?;
    let source = parse_oid(hash, &staged.source)?;
    if let Err(refused) = crate::changes::require_review(ctx, repo, Some(&change), source) {
        return left(ctx, repo, staged.n, &refused.message, Turn::Kept).map(|_| ());
    }
    let Some((seq, waiting)) = waiting_of(ctx, repo, staged.n)? else {
        return Err(not_found(format!(
            "change {} is staged but waits in no merge line",
            staged.n
        )));
    };
    MERGE_LINE.remove(ctx, &place_at(line, seq));
    MERGE_PLACE.remove(ctx, &(repo.clone(), staged.n));
    set_tested(ctx, line, seq, None)?;
    let commit = parse_oid(hash, &staged.commit)?;
    let heads = MergedHeads {
        source: staged.source,
        target: staged.base,
    };
    crate::changes::merged(ctx, &waiting.by, repo, change, heads, &commit)?;
    set_ref(ctx, repo, into, &commit)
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
    crate::changes::require_open(ctx, &change)?;
    let expected = parse_oid(hash, expected_from)?;
    let source = resolve(ctx, repo, &change.from, hash)?;
    if source != expected {
        return Err(stale(format!(
            "change {n}'s source is at {}, not expected_from {}: it moved, so read what is new there and ask at the head it has now",
            source.to_hex(),
            expected.to_hex()
        )));
    }
    crate::changes::require_review(ctx, repo, Some(&change), source)?;
    let place = (repo.to_owned(), n);
    if let Some(failed) = failed_head(ctx, repo, &source.to_hex())? {
        return Err(wrong_state(format!(
            "change {n} does not enter its merge line: {failed}"
        )));
    }
    let line = line_of(repo, &change.into);
    let waiting = MergeWaiting {
        n,
        source: source.to_hex(),
        by: actor.clone(),
    };
    MERGE_ASKED_AT.put(ctx, &place, &ctx.env().height);
    if let Some((seq, _)) = waiting_of(ctx, repo, n)? {
        return stands_at(ctx, &line, seq, &waiting);
    }
    comes_in(ctx, &line, &waiting)?;
    crate::merge_times::asked(ctx, repo, n);
    MERGE_LEFT.remove(ctx, &place);
    crate::announced::merge_asked(ctx, repo, n, actor);
    Ok(())
}

fn turn_of(ctx: &QueryCtx, line: &Line, n: u64, seq: u64) -> Result<u64, Error> {
    let kept = MERGE_TURN.get(ctx, &(line.0.clone(), n))?;
    let here = kept.filter(|(into, _)| *into == line.1);
    Ok(here.map_or(seq, |(_, turn)| turn))
}

fn waits_at(ctx: &ExecCtx, line: &Line, seq: u64, turn: u64, waiting: &MergeWaiting) {
    let (change, into) = ((line.0.clone(), waiting.n), line.1.clone());
    MERGE_LINE.put(ctx, &place_at(line, seq), waiting);
    MERGE_PLACE.put(ctx, &change, &(into.clone(), seq));
    MERGE_TURN.put(ctx, &change, &(into, turn));
}

fn comes_in(ctx: &ExecCtx, line: &Line, waiting: &MergeWaiting) -> Result<(), Error> {
    let mut free = next(MERGE_ASKS.get(ctx)?.unwrap_or(0))?;
    MERGE_ASKS.put(ctx, &free);
    let turn = turn_of(ctx, line, waiting.n, free)?;
    let mut ahead = MERGE_LINE.scan(ctx, MERGE_LINE.prefix_of(line))?;
    while let Some(((_, _, seq), other)) = ahead.last() {
        let (seq, others_turn) = (*seq, turn_of(ctx, line, other.n, *seq)?);
        if others_turn < turn || MERGE_TESTED.has(ctx, &place_at(line, seq)) {
            break;
        }
        waits_at(ctx, line, free, others_turn, other);
        free = seq;
        ahead.pop();
    }
    waits_at(ctx, line, free, turn, waiting);
    Ok(())
}

fn in_front_of(ctx: &QueryCtx, line: &Line, seq: u64) -> Result<Vec<MergeWaiting>, Error> {
    let places = MERGE_LINE.scan(ctx, MERGE_LINE.prefix_of(line))?;
    let ahead = places.into_iter().take_while(|((_, _, at), _)| *at < seq);
    Ok(ahead.map(|(_, waiting)| waiting).collect())
}

/// Has a waiting change stand at another head of its source where it is.
fn stands_at(ctx: &ExecCtx, line: &Line, seq: u64, waiting: &MergeWaiting) -> Result<(), Error> {
    MERGE_MOVED.remove(ctx, &moved_in(line, waiting.n));
    MERGE_LINE.put(ctx, &place_at(line, seq), waiting);
    set_tested(ctx, line, seq, None)
}

/// Follows a waiting change to the head its source moved to: it stays where that head only merged the
/// target in cleanly, and leaves with its turn kept where there is something new to approve.
fn follow(ctx: &ExecCtx, line: &Line, n: u64) -> Result<(), Error> {
    let (repo, into) = line;
    MERGE_MOVED.remove(ctx, &moved_in(line, n));
    let Some((seq, waiting)) = waiting_of(ctx, repo, n)? else {
        return go_on(ctx, line);
    };
    let hash = repo_hash(&load_repo(ctx, repo)?);
    let asked = parse_oid(hash, &waiting.source)?;
    let head = resolve(ctx, repo, &load_change(ctx, repo, n)?.from, hash)?;
    if head == asked {
        return go_on(ctx, line);
    }
    let source = head.to_hex();
    if crate::covers::one_covers(ctx, repo, into, &[asked].into(), &head)? {
        stands_at(ctx, line, seq, &MergeWaiting { source, ..waiting })?;
        return go_on(ctx, line);
    }
    let reason = format!(
        "its source moved to {}, past the head {} it was asked at: once that is approved, ask again and it has its turn back",
        short(&source),
        short(&waiting.source)
    );
    left(ctx, repo, n, &reason, Turn::Kept).map(|_| ())
}

fn refused_whatever_is_ahead(ctx: &QueryCtx, line: &Line, n: u64) -> Result<Option<String>, Error> {
    let (repo, into) = line;
    let Some((seq, waiting)) = waiting_of(ctx, repo, n)? else {
        return Ok(None);
    };
    let tested = MERGE_TESTED.get(ctx, &place_at(line, seq))?;
    let has_its_squash = tested.as_ref().and_then(MergeTested::staged).is_some();
    let ahead = in_front_of(ctx, line, seq)?;
    let its_step_judged_it = has_its_squash || ahead.is_empty();
    if its_step_judged_it {
        return Ok(None);
    }
    let change = load_change(ctx, repo, n)?;
    let source = parse_oid(repo_hash(&load_repo(ctx, repo)?), &waiting.source)?;
    let Some(target) = load_ref(ctx, repo, into, source.hash())? else {
        return Ok(None);
    };
    let built = crate::changes::squash_merge(ctx, Some(&change), (source, target));
    let Err(refused) = built else {
        return Ok(None);
    };
    let store = ObjectStore::new(ctx);
    let walk = cap(load_bounds(ctx)?.log_walk);
    for waiting in ahead {
        let other = parse_oid(source.hash(), &waiting.source)?;
        let apart = meet_on_the_target(&store, (source, other), target, walk);
        let may_settle_it = !matches!(apart, Ok(true));
        if may_settle_it {
            return Ok(None);
        }
    }
    Ok(Some(unbuilt(&target.to_hex(), &refused)))
}

fn meet_on_the_target(
    store: &ObjectStore,
    (one, other): (Oid, Oid),
    target: Oid,
    walk: usize,
) -> gitcore::Result<bool> {
    let history = ThroughSquashes::between(store.clone(), &[one, other], &[target], walk)?;
    for shared in merge_bases(&history, &[one], &other, walk)? {
        let landed = is_ancestor(&history, &shared, &target, walk)?;
        if landed != Verdict::Yes {
            return Ok(false);
        }
    }
    Ok(true)
}

pub(crate) async fn entered(ctx: &Ctx, repo: &str, n: u64) -> Result<(), Error> {
    let line = line_of(repo, &load_change(ctx, repo, n)?.into);
    let has_work = next_work(ctx, &line)?.is_some();
    if has_work {
        let itself = ctx.env().program.clone();
        let step = abi::encode(&stage_of(&line));
        if let Err(refused) = ctx.call_raw(itself, step).await {
            step_refused(ctx, &line, &refused.message)?;
        }
    }
    match refused_whatever_is_ahead(ctx, &line, n)? {
        Some(reason) => left(ctx, repo, n, &reason, Turn::Kept).map(|_| ()),
        None => Ok(()),
    }
}

pub(crate) fn became(ctx: &QueryCtx, repo: &str, n: u64) -> Result<OpReply, Error> {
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

pub(crate) fn leave(
    ctx: &ExecCtx,
    actor: &Principal,
    repo: &str,
    n: u64,
) -> Result<OpReply, Error> {
    crate::changes::require_open(ctx, &load_change(ctx, repo, n)?)?;
    let who = match actor.account() {
        Some(account) => ctx.called(account)?,
        None => ctx.env().program.clone(),
    };
    given_up(
        ctx,
        repo,
        n,
        &format!("{who} took it out of the merge line"),
    )?;
    Ok(OpReply::Change {
        height: ctx.env().height,
        n,
    })
}

pub(crate) fn given_up(ctx: &ExecCtx, repo: &str, n: u64, why: &str) -> Result<bool, Error> {
    left_as(ctx, repo, n, why, (WorkWent::Withdrawn, Turn::Over))
}

pub(crate) fn left(
    ctx: &ExecCtx,
    repo: &str,
    n: u64,
    reason: &str,
    turn: Turn,
) -> Result<bool, Error> {
    left_as(ctx, repo, n, reason, (WorkWent::Failed, turn))
}

fn left_as(
    ctx: &ExecCtx,
    repo: &str,
    n: u64,
    reason: &str,
    (went, turn): (WorkWent, Turn),
) -> Result<bool, Error> {
    let place = (repo.to_owned(), n);
    if turn == Turn::Over {
        MERGE_TURN.remove(ctx, &place);
    }
    let Some((into, seq)) = MERGE_PLACE.get(ctx, &place)? else {
        return Ok(false);
    };
    let line = line_of(repo, &into);
    if turn == Turn::Kept {
        let kept = turn_of(ctx, &line, n, seq)?;
        MERGE_TURN.put(ctx, &place, &(into.clone(), kept));
    }
    MERGE_MOVED.remove(ctx, &moved_in(&line, n));
    MERGE_PLACE.remove(ctx, &place);
    MERGE_LINE.remove(ctx, &place_at(&line, seq));
    set_tested(ctx, &line, seq, None)?;
    let left = MergeLeft {
        into: into.clone(),
        reason: reason.to_owned(),
        height: ctx.env().height,
    };
    MERGE_LEFT.put(ctx, &place, &left);
    go_on(ctx, &line)?;
    let event = Watched::Left {
        repo: repo.to_owned(),
        n,
        into,
        reason: reason.to_owned(),
    };
    crate::watchers::tell(ctx, &event)?;
    let said = format!("{repo} change {n} left its merge line: {reason}");
    crate::ends::merge_ended(ctx, repo, n, went, said)?;
    Ok(true)
}

pub(crate) fn waiting_of(
    ctx: &QueryCtx,
    repo: &str,
    n: u64,
) -> Result<Option<(u64, MergeWaiting)>, Error> {
    let Some((into, seq)) = MERGE_PLACE.get(ctx, &(repo.to_owned(), n))? else {
        return Ok(None);
    };
    let waiting = MERGE_LINE
        .get(ctx, &(repo.to_owned(), into, seq))?
        .ok_or_else(|| not_found(format!("change {n}'s place in its merge line is missing")))?;
    Ok(Some((seq, waiting)))
}

pub(crate) fn source_moved(ctx: &ExecCtx, repo: &str, n: u64) -> Result<(), Error> {
    let change = (repo.to_owned(), n);
    let Some((into, _)) = MERGE_PLACE.get(ctx, &change)? else {
        MERGE_LEFT.remove(ctx, &change);
        return Ok(());
    };
    let line = line_of(repo, &into);
    MERGE_MOVED.insert(ctx, &moved_in(&line, n));
    book_step(ctx, &line)
}

pub(crate) fn target_moved(ctx: &ExecCtx, repo: &str, into: &[u8]) -> Result<(), Error> {
    go_on(ctx, &line_of(repo, into))
}

pub(crate) fn status_reported(ctx: &ExecCtx, repo: &str, commit: &str) -> Result<(), Error> {
    let key = (repo.to_owned(), commit.to_owned());
    let Some(into) = MERGE_BY_COMMIT.get(ctx, &key)? else {
        return Ok(());
    };
    let line = line_of(repo, &into);
    let judged = crate::checks::have_judged(ctx, repo, commit)?;
    let staged = staged_as(ctx, &line, commit)?;
    if let Some((_, staged)) = staged.filter(|_| judged) {
        crate::merge_times::judged(ctx, repo, staged.n)?;
    }
    go_on(ctx, &line)
}

pub(crate) fn booked_step_refused(
    ctx: &ExecCtx,
    repo: &str,
    into: &[u8],
    refused: &RunRefused,
) -> Result<(), Error> {
    let scheduler = ctx.env().role(abi::role::SCHEDULER)?.clone();
    ctx.sent_by(&scheduler)?;
    step_refused(ctx, &line_of(repo, into), &refused.refusal.sentence)
}

fn step_refused(ctx: &ExecCtx, line: &Line, refusal: &str) -> Result<(), Error> {
    let reason = format!("its merge step was refused: {refusal}");
    match next_work(ctx, line)? {
        Some(Work::Stage(Untested { seq, waiting, base })) => {
            let n = waiting.n;
            untestable(ctx, line, seq, RefusedMerge { n, base, reason })
        }
        Some(Work::Follow(n) | Work::Land(StagedMerge { n, .. }) | Work::Leave { n, .. }) => {
            left(ctx, &line.0, n, &reason, Turn::Kept).map(|_| ())
        }
        None => Ok(()),
    }
}

fn untestable(ctx: &ExecCtx, line: &Line, seq: u64, refused: RefusedMerge) -> Result<(), Error> {
    set_tested(ctx, line, seq, Some(&MergeTested::Refused(refused)))?;
    let work = next_work(ctx, line)?;
    end_front_or_stage_on(ctx, line, work)
}

fn staged_as(
    ctx: &QueryCtx,
    line: &Line,
    commit: &str,
) -> Result<Option<(u64, StagedMerge)>, Error> {
    let tested = MERGE_TESTED.scan(ctx, MERGE_TESTED.prefix_of(line))?;
    Ok(tested.into_iter().find_map(|((_, _, seq), tested)| {
        let staged = tested.staged().filter(|staged| staged.commit == commit)?;
        Some((seq, staged.clone()))
    }))
}

pub(crate) fn ci_refused(
    ctx: &ExecCtx,
    repo: &str,
    into: &[u8],
    commit: &str,
    refusal: &str,
) -> Result<(), Error> {
    let line = line_of(repo, into);
    let Some((seq, staged)) = staged_as(ctx, &line, commit)? else {
        return Ok(());
    };
    if !crate::checks::waits_for_ci(ctx, repo, commit)? {
        return Ok(());
    }
    let reason = format!(
        "ci, whose statuses {repo} requires, refused its merge commit {}: {refusal}",
        short(commit)
    );
    let StagedMerge { n, base, .. } = staged;
    untestable(ctx, &line, seq, RefusedMerge { n, base, reason })
}

pub(crate) fn tell_ci_what_waits_for_it(ctx: &ExecCtx) -> Result<(), Error> {
    for ((repo, into, _), tested) in MERGE_TESTED.all(ctx)? {
        let Some(staged) = tested.staged() else {
            continue;
        };
        if crate::checks::waits_for_ci(ctx, &repo, &staged.commit)? {
            crate::ci::tell(ctx, &staged_event(&repo, &into, staged))?;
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

pub(crate) fn is_tested_behind_another(
    ctx: &QueryCtx,
    repo: &str,
    commit: &str,
) -> Result<bool, Error> {
    let key = (repo.to_owned(), commit.to_owned());
    let Some(into) = MERGE_BY_COMMIT.get(ctx, &key)? else {
        return Ok(false);
    };
    let line = line_of(repo, &into);
    let front = front_of(ctx, &line)?.map(|(seq, _)| seq);
    let staged = staged_as(ctx, &line, commit)?.map(|(seq, _)| seq);
    Ok(staged.is_some() && staged != front)
}

fn tested_lines(ctx: &QueryCtx, repo: &str) -> Result<BTreeSet<Line>, Error> {
    let tested = MERGE_TESTED.scan(ctx, MERGE_TESTED.prefix_of(&repo.to_owned()))?;
    let lines = tested.into_iter().map(|((repo, into, _), _)| (repo, into));
    Ok(lines.collect())
}

pub(crate) fn restage_repo(ctx: &ExecCtx, repo: &str) -> Result<(), Error> {
    for line in tested_lines(ctx, repo)? {
        for ((_, _, seq), _) in MERGE_TESTED.scan(ctx, MERGE_TESTED.prefix_of(&line))? {
            set_tested(ctx, &line, seq, None)?;
        }
        go_on(ctx, &line)?;
    }
    Ok(())
}

pub(crate) fn depth(ctx: &QueryCtx, repo: &str) -> Result<u64, Error> {
    Ok(MERGE_DEPTH
        .get(ctx, &repo.to_owned())?
        .unwrap_or(THE_FRONT_ALONE))
}

pub(crate) fn set_depth(ctx: &ExecCtx, repo: &str, depth: u64) -> Result<(), Error> {
    load_repo(ctx, repo)?;
    if depth == 0 {
        return Err(invalid(
            "a merge line tests its front change at least: depth is 1 or more",
        ));
    }
    MERGE_DEPTH.put(ctx, &repo.to_owned(), &depth);
    for line in tested_lines(ctx, repo)? {
        go_on(ctx, &line)?;
    }
    Ok(())
}

pub(crate) fn keep_staged_by_place(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let page = MERGE_STAGED.batch(ctx, after.as_deref(), limit)?;
    for (line, staged) in page.rows {
        MERGE_STAGED.remove(ctx, &line);
        let place = MERGE_PLACE.get(ctx, &(line.0.clone(), staged.n))?;
        let waits = place.filter(|(into, seq)| {
            let was_tested_since = MERGE_TESTED.has(ctx, &place_at(&line, *seq));
            *into == line.1 && !was_tested_since
        });
        match waits {
            Some((_, seq)) => set_tested(ctx, &line, seq, Some(&MergeTested::Staged(staged)))?,
            None => MERGE_BY_COMMIT.remove(ctx, &(line.0.clone(), staged.commit)),
        }
    }
    Ok(page.next)
}

pub(crate) fn requires_statuses(ctx: &QueryCtx, repo: &str) -> Result<bool, Error> {
    let required =
        STATUS_REQUIRED.scan(ctx, STATUS_REQUIRED.prefix_of(&repo.to_owned()).limit(1))?;
    Ok(!required.is_empty())
}

/// Of the refs a push names, those only a merge moves: the protected branches of a repository that
/// asks a review or a status of what merges. One that isn't there yet takes its first push, since a
/// change needs a branch to merge into.
pub(crate) fn moved_only_by_merges(
    ctx: &QueryCtx,
    name: &str,
    repo: &Repo,
    references: &[Vec<u8>],
) -> Result<BTreeSet<Vec<u8>>, Error> {
    let asks_review = REVIEW_REQUIRED.has(ctx, &name.to_owned());
    if !asks_review && !requires_statuses(ctx, name)? {
        return Ok(BTreeSet::new());
    }
    let hash = repo_hash(repo);
    let mut held = BTreeSet::new();
    for reference in references {
        let is_there = load_ref(ctx, name, reference, hash)?.is_some();
        if is_there && protected(ctx, name, repo, reference) {
            held.insert(reference.clone());
        }
    }
    Ok(held)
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
    let front = match front_of(ctx, &line)? {
        Some((seq, _)) => MERGE_TESTED.get(ctx, &place_at(&line, seq))?,
        None => None,
    };
    let staged = front.and_then(|front| front.staged().cloned());
    let page = MERGE_LINE
        .page_of(ctx, &line, listing)?
        .map(|(_, waiting)| waiting);
    Ok((staged, page))
}

pub(crate) fn tested(
    ctx: &QueryCtx,
    repo: &str,
    into: &[u8],
    listing: &Listing,
) -> Result<PageResponse<Open<MergeTested>>, Error> {
    load_repo(ctx, repo)?;
    let page = MERGE_TESTED.page_of(ctx, &line_of(repo, into), listing)?;
    Ok(page.map(|(_, tested)| tested.into()))
}
