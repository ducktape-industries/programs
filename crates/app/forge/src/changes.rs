//! The change ops: open, edit, close, review and merge. Acceptance reads
//! refs and records, and the commit a merge lands or a rebase rewrites.

use awaits_role::WorkWent;
use identity_role::{CallsAccount as _, RequireAccount as _};
use std::collections::BTreeSet;

use ::program::Env;
use ::program::{
    AccountNumber, Error, ExecCtx, QueryCtx, capacity, invalid, not_found, stale, wrong_state,
};
use gitcore::merge::{Base, Merge, Reach};
use gitcore::walk::{ReadOnce, Verdict as Reached, is_ancestor};
use gitcore::{Commit, Hash, Kind, Link, Object, Objects, Oid, Signature};

use crate::held::oid_from;
use crate::made_from::{Landing, ThroughSquashes};
use crate::objects::{ObjectStore, ObjectWriter, object_not_held, stored};
use crate::ops::{cap, reach, refusal_of, require_named};
use crate::spine::{Reads, Shortened};
use crate::stages::Upload;
use crate::state::{
    AUTHORSHIP, Authorship, MADE_FROM, MERGE_ASKED_AT, MERGE_LINE, MadeFrom,
    OPEN_CHANGES_BY_TARGET, delete_ref, load_bounds, load_change, load_ref, load_repo, next,
    next_number, open_changes_using, parse_oid, protected, repo_hash, resolve, save_change,
    save_repo, save_review, set_ref,
};
use crate::*;

pub(crate) struct Draft {
    pub from: Revision,
    pub into: Vec<u8>,
    pub title: String,
    pub body: String,
    pub reviewers: Vec<Principal>,
}

pub(crate) fn open(
    ctx: &ExecCtx,
    actor: &Principal,
    repo: &str,
    mut draft: Draft,
) -> Result<OpReply, Error> {
    let env = ctx.env();
    let record = load_repo(ctx, repo)?;
    crate::copies::takes_changes(ctx, repo)?;
    check_title(&draft.title)?;
    check_reviewers(ctx, &draft.reviewers)?;
    check_endpoints(&draft.into, &draft.from)?;
    let hash = repo_hash(&record);
    let source = source_of(ctx, repo, &draft.from, hash)?;
    let target = resolve(ctx, repo, &Revision::Ref(draft.into.clone()), hash)?;
    if source == target {
        return Err(wrong_state(
            "source and target already agree: choose a source with changes absent from the target",
        ));
    }
    if matches!(draft.from, Revision::Oid(_)) {
        draft.from = Revision::Oid(source.to_hex());
    }
    let n = next_number(ctx, repo)?;
    let change = Change {
        n,
        from: draft.from,
        into: draft.into,
        title: draft.title,
        body: draft.body,
        author: actor.clone(),
        state: ChangeState::Open,
        reviewers: draft.reviewers,
        created_height: env.height,
        updated_height: env.height,
        created_time: env.time,
        updated_time: env.time,
        review_count: 0,
        comment_count: 0,
        verdicts: ReviewCounts::default(),
        merge_oid: None,
        closed_by: None,
        merged_by: None,
        merged_heads: None,
    };
    enforce_record_size(ctx, &change)?;
    save_change(ctx, repo, &change)?;
    let authorship = Authorship {
        author: actor.clone(),
        rev: 0,
    };
    AUTHORSHIP.put(ctx, &(repo.to_owned(), n), &authorship);
    let opened = Watched::Opened {
        repo: repo.to_owned(),
        n,
        from: change.from.clone(),
        into: change.into.clone(),
        head: source.to_hex(),
        by: actor.clone(),
    };
    crate::watchers::tell(ctx, &opened)?;
    Ok(OpReply::Change {
        height: env.height,
        n,
    })
}

pub(crate) struct Edit {
    pub title: Option<String>,
    pub body: Option<String>,
    pub reviewers: Option<Vec<Principal>>,
}

pub(crate) fn edit(ctx: &ExecCtx, repo: &str, n: u64, fields: Edit) -> Result<OpReply, Error> {
    let change = to_edit(ctx, repo, n)?;
    put_edit(ctx, repo, change, fields)
}

pub(crate) struct Amend {
    pub title: Option<String>,
    pub body: Option<Rewrite>,
    pub add: Vec<Principal>,
    pub remove: Vec<Principal>,
}

impl Amend {
    fn asks_for_nothing(&self) -> bool {
        let rewrites = self
            .body
            .as_ref()
            .is_some_and(|body| body.over != body.text);
        let asks = [
            self.title.is_some(),
            rewrites,
            !self.add.is_empty(),
            !self.remove.is_empty(),
        ];
        !asks.contains(&true)
    }
}

pub(crate) fn amend(ctx: &ExecCtx, repo: &str, n: u64, fields: Amend) -> Result<OpReply, Error> {
    let change = to_edit(ctx, repo, n)?;
    if fields.asks_for_nothing() {
        return Err(invalid(format!(
            r#"this asks to change nothing of {repo} change {n}: title is null, body is null or says what it is over, and add and remove are empty. add names who is to review it and remove who is to review it no more, each as {{"account": <its number>}}"#
        )));
    }
    let title = fields.title.filter(|title| *title != change.title);
    let body = fields
        .body
        .map(|body| both_edits::both(&body.over, &change.body, &body.text));
    let body = body.filter(|body| *body != change.body);
    let mut asked = change.reviewers.clone();
    asked.retain(|reviewer| !fields.remove.contains(reviewer));
    for reviewer in fields.add {
        if !asked.contains(&reviewer) {
            asked.push(reviewer);
        }
    }
    let reviewers = (asked != change.reviewers).then_some(asked);
    let edit = Edit {
        title,
        body,
        reviewers,
    };
    if matches!(
        edit,
        Edit {
            title: None,
            body: None,
            reviewers: None,
        }
    ) {
        return Ok(OpReply::Change {
            height: ctx.env().height,
            n,
        });
    }
    put_edit(ctx, repo, change, edit)
}

fn to_edit(ctx: &ExecCtx, repo: &str, n: u64) -> Result<Change, Error> {
    load_repo(ctx, repo)?;
    let change = load_change(ctx, repo, n)?;
    require_open(ctx, &change)?;
    Ok(change)
}

fn put_edit(ctx: &ExecCtx, repo: &str, mut change: Change, fields: Edit) -> Result<OpReply, Error> {
    let env = ctx.env();
    let n = change.n;
    if let Some(title) = fields.title {
        check_title(&title)?;
        change.title = title;
    }
    if let Some(body) = fields.body {
        change.body = body;
    }
    let mut asked = Vec::new();
    if let Some(reviewers) = fields.reviewers {
        check_reviewers(ctx, &reviewers)?;
        asked = reviewers
            .iter()
            .filter(|reviewer| !change.reviewers.contains(reviewer))
            .cloned()
            .collect();
        change.reviewers = reviewers;
    }
    touched(&mut change, &env);
    enforce_record_size(ctx, &change)?;
    save_change(ctx, repo, &change)?;
    crate::state::reshaped(ctx, repo, n)?;
    let edited = Watched::Edited {
        repo: repo.to_owned(),
        n,
        asked,
        by: env.sender.clone(),
    };
    crate::watchers::tell(ctx, &edited)?;
    Ok(OpReply::Change {
        height: env.height,
        n,
    })
}

pub(crate) fn close(
    ctx: &ExecCtx,
    actor: &Principal,
    repo: &str,
    n: u64,
) -> Result<OpReply, Error> {
    let env = ctx.env();
    let mut change = load_change(ctx, repo, n)?;
    require_open(ctx, &change)?;
    let heads = crate::change_heads::load(ctx, repo, &change)?;
    let place = (repo.to_owned(), n);
    crate::state::CLOSED_HEADS.put(ctx, &place, &heads);
    crate::state::CLOSED_AT.put(ctx, &place, &env.height);
    change.state = ChangeState::Closed;
    change.closed_by = Some(actor.clone());
    touched(&mut change, &env);
    save_change(ctx, repo, &change)?;
    let closed = Watched::Closed {
        repo: repo.to_owned(),
        n,
        by: actor.clone(),
    };
    crate::watchers::tell(ctx, &closed)?;
    crate::line::given_up(ctx, repo, n, "it was closed")?;
    Ok(OpReply::Change {
        height: env.height,
        n,
    })
}

pub(crate) fn as_kept(hash: Hash, mut draft: ReviewDraft) -> Result<ReviewDraft, Error> {
    draft.commit_oid = parse_oid(hash, &draft.commit_oid)?.to_hex();
    draft.base_oid = draft
        .base_oid
        .map(|hex| parse_oid(hash, &hex).map(|oid| oid.to_hex()))
        .transpose()?;
    Ok(draft)
}

pub(crate) fn submit_review(
    ctx: &ExecCtx,
    actor: &Principal,
    repo: &str,
    n: u64,
    draft: ReviewDraft,
) -> Result<OpReply, Error> {
    let env = ctx.env();
    let record = load_repo(ctx, repo)?;
    let mut change = load_change(ctx, repo, n)?;
    let draft = as_kept(repo_hash(&record), draft)?;
    check_comments(&draft)?;
    let id = next(change.review_count)?;
    let review = Review {
        id,
        author: actor.clone(),
        height: env.height,
        time: env.time,
        draft,
    };
    enforce_record_size(ctx, &review)?;
    change.review_count = id;
    change.comment_count = change
        .comment_count
        .checked_add(review.draft.comments.len() as u64)
        .ok_or_else(|| capacity("comment counter exhausted"))?;
    count_verdict(&mut change.verdicts, review.draft.verdict)?;
    touched(&mut change, &env);
    enforce_record_size(ctx, &change)?;
    save_review(ctx, repo, &change, &review)?;
    save_change(ctx, repo, &change)?;
    let told = Watched::Reviewed {
        repo: repo.to_owned(),
        n,
        id,
        verdict: review.draft.verdict,
        by: actor.clone(),
    };
    crate::watchers::tell(ctx, &told)?;
    Ok(OpReply::Review {
        height: env.height,
        n,
        id,
    })
}

const NOTHING_TO_MERGE: &str = "the target already holds everything the source has, so there is nothing to merge. What it took from the source and undid since stays undone: to land that again, undo the undoing on the source";

fn shown(revision: &Revision) -> String {
    match revision {
        Revision::Ref(name) => String::from_utf8_lossy(name).into_owned(),
        Revision::Oid(oid) => oid.clone(),
    }
}

fn conflicting(target: &str, source: Option<&Revision>, then: &str) -> String {
    let files = "(the forge_commit tool's merge) that mends each file named here by an edit of the clash alone, from its <<<<<<< ours line to its >>>>>>> theirs line: a file written whole from this refusal loses the lines it does not show";
    let merge = match source {
        None => format!("on top of the source {files}"),
        Some(Revision::Oid(commit)) => {
            format!("on top of {commit} {files} and point the change at it with ChangeRepoint")
        }
        Some(branch) => format!("into {} {files}", shown(branch)),
    };
    format!(
        "both sides changed the same place, so nothing was written: commit a merge of {target} {merge}, and {then}"
    )
}

pub(crate) struct MergeRequest {
    pub into: Vec<u8>,
    pub from: Revision,
    pub expected_into: String,
    pub expected_from: String,
    pub result: String,
    pub change: Option<u64>,
}

pub(crate) fn merge_heads(
    ctx: &ExecCtx,
    actor: &Principal,
    repo: &str,
    merge: MergeRequest,
) -> Result<OpReply, Error> {
    let env = ctx.env();
    let record = load_repo(ctx, repo)?;
    check_endpoints(&merge.into, &merge.from)?;
    let hash = repo_hash(&record);
    let expected_into = parse_oid(hash, &merge.expected_into)?;
    let expected_from = parse_oid(hash, &merge.expected_from)?;
    let result = parse_oid(hash, &merge.result)?;
    root_tree(&ObjectStore::new(ctx), &result)?;
    let ends = (merge.into.as_slice(), &merge.from);
    let change = merge
        .change
        .map(|n| open_change_on_endpoints(ctx, repo, hash, n, ends))
        .transpose()?;
    heads_still_at_merge_inputs(ctx, repo, hash, ends, (expected_into, expected_from))?;
    if result == expected_into || expected_from == expected_into {
        return Err(wrong_state(NOTHING_TO_MERGE));
    }
    reaches_the_target(ctx, repo, &merge.into, (result, expected_into))?;
    require_review(ctx, repo, change.as_ref(), expected_from)?;
    lands_what_was_reviewed(ctx, repo, result, expected_from)?;
    crate::line::refuse_outside_the_line(ctx, repo)?;
    if let Some(change) = change {
        let heads = MergedHeads {
            source: expected_from.to_hex(),
            target: expected_into.to_hex(),
        };
        MERGE_ASKED_AT.put(ctx, &(repo.to_owned(), change.n), &env.height);
        merged(ctx, actor, repo, change, heads, &result)?;
    }
    set_ref(ctx, repo, &merge.into, &result)?;
    let upload = Upload { by: actor, repo };
    upload.takes_a_ref(ctx, &result)?;
    Ok(OpReply::Merged {
        height: env.height,
        oid: result.to_hex(),
        change: merge.change,
    })
}

fn reaches_the_target(
    ctx: &QueryCtx,
    repo: &str,
    into: &[u8],
    (result, target): (Oid, Oid),
) -> Result<(), Error> {
    let walk = cap(load_bounds(ctx)?.log_walk);
    match goes_on_from(ctx, (result, target), walk)? {
        Reached::Yes => Ok(()),
        Reached::No => Err(wrong_state(format!(
            "result {} does not hold {} of {repo} as it is, {}, so merging it would drop what is there: SquashMerge builds the merge itself, or push a merge of the two and give that commit",
            result.to_hex(),
            String::from_utf8_lossy(into),
            target.to_hex()
        ))),
        Reached::CapReached => Err(capacity(format!(
            "whether result {} holds {} could not be told within {walk} commits (Bounds.log_walk): merge it with SquashMerge",
            result.to_hex(),
            String::from_utf8_lossy(into)
        ))),
    }
}

pub(crate) fn goes_on_from(
    ctx: &QueryCtx,
    (result, target): (Oid, Oid),
    walk: usize,
) -> Result<Reached, Error> {
    let store = ObjectStore::new(ctx);
    let history = Shortened::between(store, Reads::AsGit, &[result], &[target], walk);
    let history = ReadOnce::of(history.map_err(refusal_of)?);
    is_ancestor(&history, &target, &result, walk).map_err(refusal_of)
}

pub(crate) fn require_review(
    ctx: &QueryCtx,
    repo: &str,
    change: Option<&Change>,
    source: Oid,
) -> Result<(), Error> {
    if !crate::state::REVIEW_REQUIRED.has(ctx, &repo.to_owned()) {
        return Ok(());
    }
    let change = change.ok_or_else(|| {
        wrong_state(format!(
            "{repo} merges only what a reviewer approved: open a change from this source (ChangeOpen) naming one, and merge it by its number once they approve"
        ))
    })?;
    if reviewed(ctx, repo, change, &source)? {
        return Ok(());
    }
    Err(wrong_state(unapproved(ctx, repo, change, &source)))
}

fn lands_what_was_reviewed(
    ctx: &QueryCtx,
    repo: &str,
    result: Oid,
    source: Oid,
) -> Result<(), Error> {
    if result == source || !crate::state::REVIEW_REQUIRED.has(ctx, &repo.to_owned()) {
        return Ok(());
    }
    Err(wrong_state(format!(
        "{repo} merges only what a reviewer approved, and result {} is not the source they approved, {}: MergeAsk has forge build the merge of it",
        result.to_hex(),
        source.to_hex()
    )))
}

fn unapproved(ctx: &QueryCtx, repo: &str, change: &Change, source: &Oid) -> String {
    let asked: Vec<String> = change
        .reviewers
        .iter()
        .filter(|reviewer| **reviewer != change.author)
        .filter_map(|reviewer| Some(format!("account {}", reviewer.account()?)))
        .collect();
    let n = change.n;
    if asked.is_empty() {
        return format!(
            "{repo} merges only what a reviewer approved, and change {n} names none but its author: name one with ChangeEdit, who then approves it with ReviewSubmit"
        );
    }
    let reviewer = asked.join(" or ");
    let source = source.to_hex();
    let approve = format!(
        r#"{}'s op {{"review_submit": {{"repo": "{repo}", "n": {n}, "review": {{"commit_oid": "{source}", "base_oid": null, "verdict": "approve", "body": "", "comments": []}}}}}}"#,
        ctx.env().program
    );
    format!(
        "{repo} merges only what a reviewer approved, and change {n} waits for an Approve of its source as it is now from {reviewer}: a review counts as its sender's, so one that another account submits for them does not. {}",
        ctx.env().ask_to_sign(&reviewer, &approve)
    )
}

pub(crate) fn reviewed(
    ctx: &QueryCtx,
    repo: &str,
    change: &Change,
    source: &Oid,
) -> Result<bool, Error> {
    use crate::state::{AUTHORED, load_review};
    let mut approved = BTreeSet::new();
    for reviewer in &change.reviewers {
        if reviewer == &change.author {
            continue;
        }
        let mut scan = AUTHORED
            .prefix_of(&(repo.to_owned(), change.n, reviewer.clone()))
            .reverse()
            .limit(1);
        while let Some(key) = AUTHORED.scan(ctx, scan.clone())?.pop() {
            scan.end = Some(AUTHORED.key(&key));
            let review = load_review(ctx, repo, change.n, key.3)?;
            match review.draft.verdict {
                Verdict::Comment => {}
                Verdict::RequestChanges => break,
                Verdict::Approve => {
                    let at = parse_oid(source.hash(), &review.draft.commit_oid)?;
                    if at == *source {
                        return Ok(true);
                    }
                    approved.insert(at);
                }
            }
        }
    }
    crate::covers::one_covers(ctx, repo, &change.into, &approved, source)
}

fn heads_still_at_merge_inputs(
    ctx: &QueryCtx,
    repo: &str,
    hash: Hash,
    (into, from): (&[u8], &Revision),
    (expected_into, expected_from): (Oid, Oid),
) -> Result<(), Error> {
    let target = String::from_utf8_lossy(into);
    let Some(into_head) = load_ref(ctx, repo, into, hash)? else {
        return Err(not_found(format!("repository {repo} has no ref {target}")));
    };
    let from_head = resolve(ctx, repo, from, hash)?;
    if into_head != expected_into {
        return Err(stale(format!(
            "{target} is at {}, not expected_into {}: it moved, so ask MergeStanding again for the op and heads that merge it now",
            into_head.to_hex(),
            expected_into.to_hex()
        )));
    }
    if from_head != expected_from {
        return Err(stale(format!(
            "the source is at {}, not expected_from {}: it moved, so read what is new there, then ask MergeStanding again for the op and heads that merge it now",
            from_head.to_hex(),
            expected_from.to_hex()
        )));
    }
    Ok(())
}

fn open_change_on_endpoints(
    ctx: &QueryCtx,
    repo: &str,
    hash: Hash,
    n: u64,
    (into, from): (&[u8], &Revision),
) -> Result<Change, Error> {
    let change = load_change(ctx, repo, n)?;
    require_open(ctx, &change)?;
    if change.into != into || !same_source(hash, &change.from, from)? {
        return Err(invalid(format!(
            "change {n} merges {} into {}: give those as from and into, as Change answers them",
            shown(&change.from),
            String::from_utf8_lossy(&change.into)
        )));
    }
    Ok(change)
}

pub(crate) fn same_source(hash: Hash, kept: &Revision, asked: &Revision) -> Result<bool, Error> {
    Ok(match (kept, asked) {
        (Revision::Oid(a), Revision::Oid(b)) => parse_oid(hash, a)? == parse_oid(hash, b)?,
        (a, b) => a == b,
    })
}

pub(crate) fn merged(
    ctx: &ExecCtx,
    actor: &Principal,
    repo: &str,
    mut change: Change,
    heads: MergedHeads,
    result: &Oid,
) -> Result<(), Error> {
    let env = ctx.env();
    change.state = ChangeState::Merged;
    change.merge_oid = Some(result.to_hex());
    change.merged_by = Some(actor.clone());
    change.merged_heads = Some(heads);
    touched(&mut change, &env);
    enforce_record_size(ctx, &change)?;
    save_change(ctx, repo, &change)?;
    let merged = Watched::Merged {
        repo: repo.to_owned(),
        n: change.n,
        oid: result.to_hex(),
        by: actor.clone(),
    };
    crate::watchers::tell(ctx, &merged)?;
    let said = format!("{repo} change {} merged as {}", change.n, result.to_hex());
    crate::ends::merge_ended(ctx, repo, change.n, WorkWent::Done, said)?;
    crate::line::left(
        ctx,
        repo,
        change.n,
        "it merged outside the line",
        crate::line::Turn::Over,
    )?;
    delete_merged_source(ctx, repo, &change)
}

fn delete_merged_source(ctx: &ExecCtx, repo: &str, change: &Change) -> Result<(), Error> {
    let (Revision::Ref(branch), Some(heads)) = (&change.from, &change.merged_heads) else {
        return Ok(());
    };
    let mut record = load_repo(ctx, repo)?;
    let hash = repo_hash(&record);
    let landed = parse_oid(hash, &heads.source)?;
    let still_at_landed = load_ref(ctx, repo, branch, hash)? == Some(landed);
    let in_use = protected(ctx, repo, &record, branch)
        || !open_changes_using(ctx, repo, branch, 1)?.is_empty();
    let deleted = still_at_landed && !in_use;
    if !deleted {
        return Ok(());
    }
    delete_ref(ctx, repo, branch)?;
    record.refs_count -= 1;
    save_repo(ctx, repo, &record)
}

pub(crate) struct SquashRequest {
    pub into: Vec<u8>,
    pub from: Revision,
    pub expected_into: String,
    pub expected_from: String,
    pub message: Option<String>,
    pub change: Option<u64>,
}

pub(crate) fn squash(
    ctx: &ExecCtx,
    actor: &Principal,
    repo: &str,
    squash: SquashRequest,
) -> Result<OpReply, Error> {
    let env = ctx.env();
    let record = load_repo(ctx, repo)?;
    check_endpoints(&squash.into, &squash.from)?;
    let hash = repo_hash(&record);
    let expected_into = parse_oid(hash, &squash.expected_into)?;
    let expected_from = parse_oid(hash, &squash.expected_from)?;
    let ends = (squash.into.as_slice(), &squash.from);
    let change = match squash.change {
        Some(n) => Some(open_change_on_endpoints(ctx, repo, hash, n, ends)?),
        None => None,
    };
    heads_still_at_merge_inputs(ctx, repo, hash, ends, (expected_into, expected_from))?;
    if expected_from == expected_into {
        return Err(wrong_state(NOTHING_TO_MERGE));
    }
    require_review(ctx, repo, change.as_ref(), expected_from)?;
    crate::line::refuse_outside_the_line(ctx, repo)?;
    let of = SquashOf {
        change: change.as_ref(),
        message: squash.message,
        committer: actor,
        source: expected_from,
        target: expected_into,
    };
    let id = build_squash(ctx, repo, hash, of)?;
    if let Some(change) = change {
        let heads = MergedHeads {
            source: expected_from.to_hex(),
            target: expected_into.to_hex(),
        };
        MERGE_ASKED_AT.put(ctx, &(repo.to_owned(), change.n), &env.height);
        merged(ctx, actor, repo, change, heads, &id)?;
    }
    set_ref(ctx, repo, &squash.into, &id)?;
    Ok(OpReply::Merged {
        height: env.height,
        oid: id.to_hex(),
        change: squash.change,
    })
}

struct SquashOf<'a> {
    change: Option<&'a Change>,
    message: Option<String>,
    committer: &'a Principal,
    source: Oid,
    target: Oid,
}

/// A source to put as one commit on another, read through the squashes forge made.
struct Joining<'a> {
    objects: ThroughSquashes<'a>,
    reach: Reach,
    blob_bytes: usize,
    source: Oid,
    onto: Oid,
}

impl<'a> Joining<'a> {
    fn of(ctx: &'a QueryCtx, source: Oid, onto: Oid) -> Result<Joining<'a>, Error> {
        let bounds = load_bounds(ctx)?;
        let reach = reach(&bounds);
        let store = ObjectStore::new(ctx);
        let objects = ThroughSquashes::between(store, &[source], &[onto], reach.walk);
        Ok(Joining {
            objects: objects.map_err(refusal_of)?,
            reach,
            blob_bytes: cap(bounds.blob_bytes),
            source,
            onto,
        })
    }

    fn bases(&self) -> Result<Vec<Oid>, Error> {
        gitcore::walk::squash_bases(&self.objects, &self.source, &self.onto, self.reach.walk)
            .map_err(refusal_of)
    }

    fn merged(
        &self,
        bases: &[Oid],
        unrelated: &str,
        conflict: impl FnOnce() -> String,
    ) -> Result<Merge, Error> {
        let base = Base::of(&self.objects, bases, self.reach)
            .map_err(refusal_of)?
            .ok_or_else(|| wrong_state(unrelated))?;
        let onto = root_tree(&self.objects, &self.onto)?;
        let source = root_tree(&self.objects, &self.source)?;
        let merge = base.merge(&onto, &source, self.reach).map_err(refusal_of)?;
        if merge.conflicts.is_empty() {
            return Ok(merge);
        }
        Err(wrong_state(crate::merge_conflict_message(
            &conflict(),
            &merge.conflicts,
            self.blob_bytes,
        )))
    }

    fn squashed(&self, change: Option<&Change>) -> Result<Merge, Error> {
        let bases = self.bases()?;
        if bases == [self.source] {
            return Err(wrong_state(NOTHING_TO_MERGE));
        }
        let unrelated = "the branches share no history, so what the source changed cannot be told: make its changes again on a branch started from the target";
        self.merged(&bases, unrelated, || {
            let source = change.map(|change| &change.from);
            let then = match source {
                Some(_) => "MergeStanding gives the op and heads that merge the change then",
                None => "merge that commit",
            };
            conflicting("the target", source, then)
        })
    }

    fn brought(&self, landing: &Landing) -> Result<Vec<Vec<u8>>, Error> {
        self.objects
            .brought(landing, self.source, self.onto, self.reach.walk)
    }
}

pub(crate) fn squash_merge(
    ctx: &QueryCtx,
    change: Option<&Change>,
    (source, target): (Oid, Oid),
) -> Result<Merge, Error> {
    Joining::of(ctx, source, target)?.squashed(change)
}

fn build_squash(ctx: &ExecCtx, repo: &str, hash: Hash, of: SquashOf) -> Result<Oid, Error> {
    let message = squash_message(of.message, of.change)?;
    let joining = Joining::of(ctx, of.source, of.target)?;
    let merge = joining.squashed(of.change)?;
    let committer = squash_signature_at_block_time(ctx, require_named(of.committer)?)?;
    let author = match of.change.and_then(|change| change.author.account()) {
        Some(author) => squash_signature_at_block_time(ctx, author)?,
        None => committer.clone(),
    };
    let commit = Commit {
        tree: merge.tree,
        parents: vec![of.target],
        author,
        committer,
        extra: Vec::new(),
        message,
    };
    let landing = Landing::of(ctx, repo, &of.source, of.change.map(|change| change.n))?;
    let made_from = MadeFrom {
        rebased: None,
        commits: joining.brought(&landing)?,
    };
    write_made(ctx, hash, merge, commit, made_from)
}

pub(crate) fn squash_for_line(
    ctx: &ExecCtx,
    repo: &str,
    hash: Hash,
    waiting: &MergeWaiting,
    target: Oid,
) -> Result<Oid, Error> {
    let change = load_change(ctx, repo, waiting.n)?;
    require_open(ctx, &change)?;
    let of = SquashOf {
        change: Some(&change),
        message: None,
        committer: &waiting.by,
        source: parse_oid(hash, &waiting.source)?,
        target,
    };
    build_squash(ctx, repo, hash, of)
}

fn write_made(
    ctx: &ExecCtx,
    hash: Hash,
    merge: Merge,
    commit: Commit,
    made_from: MadeFrom,
) -> Result<Oid, Error> {
    let bounds = load_bounds(ctx)?;
    let mut objects = ObjectWriter::new(ctx, hash);
    let body = commit.serialize();
    let id = gitcore::oid_of(hash, Kind::Commit, &body).map_err(refusal_of)?;
    let is_new = !stored(ctx, &id)?;
    let mut made = merge.objects;
    made.insert(id, Object::new(Kind::Commit, body));
    if let Some(object) =
        (made.values()).find(|made| made.body.len() as u64 > bounds.max_object_size)
    {
        return Err(capacity(format!(
            "the squash makes an object of {} bytes; forge takes at most {} (Bounds.max_object_size)",
            object.body.len(),
            bounds.max_object_size
        )));
    }
    objects.make(made).map_err(refusal_of)?;
    let made = id.as_bytes().to_vec();
    let is_made_here = is_new && !made_from.commits.contains(&made);
    if let Some(rebased) = made_from.rebased.as_deref().and_then(oid_from) {
        objects.has(&rebased).map_err(refusal_of)?;
        if is_made_here {
            objects.also_names(id, rebased);
        }
    }
    objects.flush(None, false)?;
    if is_made_here {
        MADE_FROM.put(ctx, &made, &made_from);
    }
    crate::placing::queue(ctx, &id)?;
    Ok(id)
}

pub(crate) struct RebaseRequest {
    pub n: u64,
    pub onto: Revision,
    pub expected_head: String,
}

pub(crate) fn rebase(
    ctx: &ExecCtx,
    actor: &Principal,
    repo: &str,
    request: RebaseRequest,
) -> Result<OpReply, Error> {
    let env = ctx.env();
    let record = load_repo(ctx, repo)?;
    let hash = repo_hash(&record);
    let mut change = load_change(ctx, repo, request.n)?;
    require_open(ctx, &change)?;
    let head = parse_oid(hash, &request.expected_head)?;
    if resolve(ctx, repo, &change.from, hash)? != head {
        return Err(stale(
            "the change is no longer at expected_head: read what is new there with forge_change, and send its source_head",
        ));
    }
    let moves_protected = match &change.from {
        Revision::Ref(branch) => protected(ctx, repo, &record, branch),
        Revision::Oid(_) => false,
    };
    if moves_protected {
        return Err(wrong_state(
            "the change's source is a protected branch, which no rebase moves: choose an unprotected source branch",
        ));
    }
    let onto = resolve(ctx, repo, &request.onto, hash)?;
    let joining = Joining::of(ctx, head, onto)?;
    let bases = joining.bases()?;
    if bases == [head] {
        return Err(wrong_state(
            "onto already holds the change: nothing to rebase",
        ));
    }
    if bases == [onto] {
        return Err(wrong_state(
            "the change already sits on onto: nothing to rebase",
        ));
    }
    let unrelated = "the change and onto share no history, so what it changed cannot be told: make its changes again on a branch started from onto";
    let merge = joining.merged(&bases, unrelated, || {
        let then = "the change holds onto then and needs no rebase";
        conflicting("onto", Some(&change.from), then)
    })?;
    let committer = squash_signature_at_block_time(ctx, require_named(actor)?)?;
    let author = match change.author.account() {
        Some(author) => squash_signature_at_block_time(ctx, author)?,
        None => committer.clone(),
    };
    let commit = Commit {
        tree: merge.tree,
        parents: vec![onto],
        author,
        committer,
        extra: Vec::new(),
        message: rebase_title_and_body(&change),
    };
    let landing = Landing::of(ctx, repo, &head, Some(request.n))?;
    let made_from = MadeFrom {
        rebased: Some(head.as_bytes().to_vec()),
        commits: joining.brought(&landing)?,
    };
    let id = write_made(ctx, hash, merge, commit, made_from)?;
    match &change.from {
        Revision::Ref(branch) => set_ref(ctx, repo, branch, &id)?,
        Revision::Oid(_) => change.from = Revision::Oid(id.to_hex()),
    }
    touched(&mut change, &env);
    enforce_record_size(ctx, &change)?;
    save_change(ctx, repo, &change)?;
    crate::state::reshaped(ctx, repo, request.n)?;
    if let Revision::Oid(_) = &change.from {
        crate::watchers::head_moved(ctx, repo, request.n, &id.to_hex())?;
    }
    Ok(OpReply::Rebased {
        height: env.height,
        n: request.n,
        oid: id.to_hex(),
    })
}

fn rebase_title_and_body(change: &Change) -> Vec<u8> {
    let message = match change.body.trim() {
        "" => change.title.trim().to_owned(),
        body => format!("{}\n\n{body}", change.title.trim()),
    };
    let mut message = message.into_bytes();
    message.push(b'\n');
    message
}

pub(crate) fn repoint(ctx: &ExecCtx, repo: &str, n: u64, from: Revision) -> Result<OpReply, Error> {
    let env = ctx.env();
    let record = load_repo(ctx, repo)?;
    let mut change = load_change(ctx, repo, n)?;
    require_open(ctx, &change)?;
    check_endpoints(&change.into, &from)?;
    let hash = repo_hash(&record);
    let source = source_of(ctx, repo, &from, hash)?;
    let target = resolve(ctx, repo, &Revision::Ref(change.into.clone()), hash)?;
    if source == target {
        return Err(wrong_state(
            "source and target already agree: choose a source with changes absent from the target",
        ));
    }
    let old_head = resolve(ctx, repo, &change.from, hash).ok();
    change.from = match from {
        Revision::Oid(_) => Revision::Oid(source.to_hex()),
        from => from,
    };
    touched(&mut change, &env);
    enforce_record_size(ctx, &change)?;
    save_change(ctx, repo, &change)?;
    crate::state::reshaped(ctx, repo, n)?;
    if old_head.as_ref() != Some(&source) {
        crate::watchers::head_moved(ctx, repo, n, &source.to_hex())?;
    }
    Ok(OpReply::Change {
        height: env.height,
        n,
    })
}

fn has_a_target(ctx: &QueryCtx, repo: &str, into: &[u8]) -> Result<(), Error> {
    let record = load_repo(ctx, repo)?;
    check_branch(into)?;
    match load_ref(ctx, repo, into, repo_hash(&record))? {
        Some(_) => Ok(()),
        None => Err(not_found(format!(
            "no branch {}",
            String::from_utf8_lossy(into)
        ))),
    }
}

fn goes_into(ctx: &ExecCtx, repo: &str, mut change: Change, into: &[u8]) -> Result<OpReply, Error> {
    let env = ctx.env();
    change.into = into.to_vec();
    check_endpoints(&change.into, &change.from)?;
    touched(&mut change, &env);
    save_change(ctx, repo, &change)?;
    crate::approval::judge_apart(ctx, repo, &change);
    Ok(OpReply::Change {
        height: env.height,
        n: change.n,
    })
}

pub(crate) fn retarget_one(
    ctx: &ExecCtx,
    repo: &str,
    n: u64,
    into: Vec<u8>,
) -> Result<OpReply, Error> {
    has_a_target(ctx, repo, &into)?;
    let change = to_edit(ctx, repo, n)?;
    if crate::line::waiting_of(ctx, repo, n)?.is_some() {
        return Err(wrong_state(format!(
            "change {n} waits in the merge line of {}: take it out with MergeLeave, or let it land, before it goes into another branch",
            String::from_utf8_lossy(&change.into)
        )));
    }
    let answer = goes_into(ctx, repo, change, &into)?;
    crate::state::reshaped(ctx, repo, n)?;
    Ok(answer)
}

pub(crate) fn retarget(
    ctx: &ExecCtx,
    repo: &str,
    from: &[u8],
    into: &[u8],
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    has_a_target(ctx, repo, into)?;
    if from == into {
        return Err(invalid(
            "from and into are one branch: name another as into",
        ));
    }
    let line = MERGE_LINE.prefix_of(&(repo.to_owned(), from.to_vec()));
    let line_waiting = !MERGE_LINE.scan(ctx, line.limit(1))?.is_empty();
    if line_waiting {
        let shown = String::from_utf8_lossy(from);
        return Err(wrong_state(format!(
            "{shown}'s merge line holds a change: let it land or leave before retargeting"
        )));
    }
    let limit = crate::state::bounded(ctx, limit)?;
    crate::state::index_open_changes_by_target_once(ctx, repo)?;
    let aimed_at_from = OPEN_CHANGES_BY_TARGET.prefix_of(&(repo.to_owned(), from.to_vec()));
    let rows = OPEN_CHANGES_BY_TARGET.scan(ctx, aimed_at_from.limit(limit))?;
    let next = match rows.last() {
        Some(last) if rows.len() as u64 == limit => Some(OPEN_CHANGES_BY_TARGET.key(last)),
        _ => None,
    };
    for (_, _, n) in rows {
        let change = load_change(ctx, repo, n)?;
        goes_into(ctx, repo, change, into)?;
    }
    if next.is_some() {
        let again = Op::Retarget {
            repo: repo.to_owned(),
            from: from.to_vec(),
            into: into.to_vec(),
            after: next.clone(),
            limit,
        };
        scheduler_role::again_next_block(ctx, &again)?;
    }
    Ok(next)
}

fn root_tree(objects: &impl Objects, id: &Oid) -> Result<Oid, Error> {
    let link = objects.link(id).map_err(refusal_of)?;
    match link.ok_or_else(|| object_not_held(id))? {
        Link::Commit(commit) => Ok(commit.tree),
        _ => Err(invalid(format!("{id} is not a commit"))),
    }
}

fn squash_message(given: Option<String>, change: Option<&Change>) -> Result<Vec<u8>, Error> {
    let message = match (given, change) {
        (Some(given), _) if given.trim().is_empty() => {
            return Err(invalid("a squash's message is nonblank"));
        }
        (Some(given), _) => given,
        (None, Some(change)) => match change.body.trim() {
            "" => format!("{} (change {})", change.title.trim(), change.n),
            body => format!("{} (change {})\n\n{body}", change.title.trim(), change.n),
        },
        (None, None) => {
            return Err(invalid(
                "a squash without a change needs a message to name it by",
            ));
        }
    };
    let mut message = message.into_bytes();
    if !message.ends_with(b"\n") {
        message.push(b'\n');
    }
    Ok(message)
}

fn squash_signature_at_block_time(
    ctx: &QueryCtx,
    account: AccountNumber,
) -> Result<Signature, Error> {
    let name: String = (ctx.called(account)?)
        .chars()
        .filter(|c| !matches!(c, '<' | '>') && !c.is_control())
        .collect();
    let name = match name.trim() {
        "" => format!("account {account}"),
        name => name.to_owned(),
    };
    let env = ctx.env();
    Ok(Signature {
        name: name.into_bytes(),
        email: format!("{account}@{}", String::from_utf8_lossy(&env.chain_id)).into_bytes(),
        time: (env.time / 1000) as i64,
        offset_minutes: 0,
    })
}

fn touched(change: &mut Change, env: &Env) {
    change.updated_height = env.height;
    change.updated_time = env.time;
}

fn count_verdict(counts: &mut ReviewCounts, verdict: Verdict) -> Result<(), Error> {
    let count = match verdict {
        Verdict::Approve => &mut counts.approve,
        Verdict::RequestChanges => &mut counts.request_changes,
        Verdict::Comment => &mut counts.comment,
    };
    *count = next(*count)?;
    Ok(())
}

pub(crate) fn require_open(ctx: &QueryCtx, change: &Change) -> Result<(), Error> {
    let (ended, who) = match change.state {
        ChangeState::Open => return Ok(()),
        ChangeState::Merged => ("merged", &change.merged_by),
        ChangeState::Closed => ("closed", &change.closed_by),
    };
    let by = match who.as_ref().and_then(Principal::account) {
        Some(account) => format!(" by {}", ctx.called(account)?),
        None => String::new(),
    };
    Err(wrong_state(format!(
        "change {} was {ended}{by} already: open a new change for further work",
        change.n
    )))
}

pub(crate) fn enforce_record_size(
    ctx: &QueryCtx,
    record: &impl borsh::BorshSerialize,
) -> Result<(), Error> {
    let bound = load_bounds(ctx)?.record_bytes;
    if abi::encode(record).len() as u64 > bound {
        return Err(capacity(format!(
            "a record is at most {bound} bytes (Bounds.record_bytes)"
        )));
    }
    Ok(())
}

fn check_title(title: &str) -> Result<(), Error> {
    if title.trim().is_empty() {
        return Err(invalid("a title is nonblank"));
    }
    Ok(())
}

fn check_reviewers(ctx: &QueryCtx, reviewers: &[Principal]) -> Result<(), Error> {
    let mut seen = BTreeSet::new();
    for reviewer in reviewers {
        ctx.require_account(require_named(reviewer)?)?;
        if !seen.insert(reviewer) {
            return Err(invalid("each reviewer is asked once"));
        }
    }
    Ok(())
}

// A ref stands at a commit forge holds. An id may name one that only another network's forge has.
fn source_of(ctx: &QueryCtx, repo: &str, from: &Revision, hash: Hash) -> Result<Oid, Error> {
    let source = resolve(ctx, repo, from, hash)?;
    if let Revision::Ref(_) = from {
        return Ok(source);
    }
    match ObjectStore::new(ctx).link(&source).map_err(refusal_of)? {
        Some(Link::Commit(_)) => Ok(source),
        Some(_) => Err(invalid(format!("{source} is not a commit"))),
        None => Err(not_found(format!(
            "this forge holds no commit {source}: commit or push it to a repository here first, one of your own where you may not push to {repo}, and give the id that answers"
        ))),
    }
}

fn check_endpoints(into: &[u8], from: &Revision) -> Result<(), Error> {
    check_branch(into)?;
    if let Revision::Ref(name) = from {
        check_branch(name)?;
    }
    Ok(())
}

pub(crate) fn check_branch(name: &[u8]) -> Result<(), Error> {
    if !name.starts_with(b"refs/heads/") || !gitcore::server::valid_ref_name(name) {
        return Err(invalid(format!(
            "a branch is named whole here, like refs/heads/main, not {:?}",
            String::from_utf8_lossy(name)
        )));
    }
    Ok(())
}

fn check_comments(draft: &ReviewDraft) -> Result<(), Error> {
    let mut anchors = BTreeSet::new();
    for comment in &draft.comments {
        check_path(&comment.path, false)?;
        let anchored = comment.line > 0
            && !comment.body.trim().is_empty()
            && (comment.side == Side::New || draft.base_oid.is_some());
        if !anchored {
            return Err(invalid(
                "a line comment needs a line from 1 up and words, and on the old side the review needs base_oid too",
            ));
        }
        if !anchors.insert((&comment.path, comment.side, comment.line)) {
            return Err(invalid(
                "duplicate line anchor in one review: combine comments at the same line anchor",
            ));
        }
    }
    let says_nothing = draft.verdict == Verdict::Comment
        && draft.body.trim().is_empty()
        && draft.comments.is_empty();
    if says_nothing {
        return Err(invalid("a comment review needs text or line comments"));
    }
    Ok(())
}

/// A relative git path with no empty, `.` or `..` component; `root` admits
/// the empty path (a tree's root).
pub fn check_path(path: &[u8], root: bool) -> Result<(), Error> {
    if root && path.is_empty() {
        return Ok(());
    }
    let well_formed = !path.contains(&0)
        && path
            .split(|b| *b == b'/')
            .all(|part| !part.is_empty() && part != b"." && part != b"..");
    if !well_formed {
        return Err(invalid(
            "path must be a relative Git path without empty, dot or dot-dot components",
        ));
    }
    Ok(())
}
