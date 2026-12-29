//! What forge announces at the subscriptions role for each event it tells: at a change's, a ref's,
//! a check's or a repository's own duck:// path, whether it ends something one waits on and whether
//! the change's people should look; a check names the changes its commit headed as related. A change's
//! approval, which no single event decides, is announced as it moves (`approval.rs`), and the ask to
//! merge it as it enters its target's merge line (`line.rs`).
use ::program::{Error, ExecCtx, Principal, ProgramId, QueryCtx, Reply};
use subscriptions_contract::Announced;

use crate::state::HEADED;
use crate::{ChangeState, CheckState, Verdict, Watched};

pub(crate) const REF: &str = "ref";

struct Said {
    tail: Vec<String>,
    kind: &'static str,
    by: Option<Principal>,
    text: String,
    settles: bool,
    asks: bool,
    related: Vec<Vec<String>>,
}

pub(crate) fn announce(ctx: &ExecCtx, event: &Watched) -> Result<(), Error> {
    keep_heads(ctx, event);
    let Some(subscriptions) = subscriptions_contract::seated(ctx.env()) else {
        return Ok(());
    };
    let Some(said) = said(ctx, event)? else {
        return Ok(());
    };
    let (closed, event) = (closed(ctx, event), abi::encode(event));
    send(ctx, subscriptions, said, closed, event);
    Ok(())
}

pub(crate) fn approval(ctx: &ExecCtx, repo: &str, n: u64, approved: bool) {
    let (kind, text) = match approved {
        true => ("approved", format!("change {n} in {repo} is approved")),
        false => (
            "unapproved",
            format!("change {n} in {repo} is approved no more"),
        ),
    };
    by_itself(ctx, on_change(repo, n, kind, None, text, NEITHER));
}

pub(crate) fn merge_asked(ctx: &ExecCtx, repo: &str, n: u64, by: &Principal) {
    let text = format!("change {n} in {repo} is asked to merge");
    let by = Some(by.clone());
    by_itself(ctx, on_change(repo, n, "merge_asked", by, text, NEITHER));
}

fn by_itself(ctx: &ExecCtx, said: Option<Said>) {
    if let Some((subscriptions, said)) = subscriptions_contract::seated(ctx.env()).zip(said) {
        send(ctx, subscriptions, said, false, Vec::new());
    }
}

fn send(ctx: &ExecCtx, subscriptions: ProgramId, said: Said, closed: bool, event: Vec<u8>) {
    let program = ctx.env().program.clone();
    let path = |tail: &[String]| {
        let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
        ducklink::path(&program, &tail)
    };
    let Some(address) = path(&said.tail) else {
        return;
    };
    let announced = Announced {
        addresses: vec![address],
        kind: said.kind.to_owned(),
        by: account_of(said.by.as_ref()),
        text: said.text,
        settles: said.settles,
        asks: said.asks,
        closed,
        related: said.related.iter().filter_map(|tail| path(tail)).collect(),
        event,
    };
    let announce = subscriptions_contract::Op::Announce(announced);
    ctx.emit(subscriptions, &announce, Reply::Wanted);
}

fn account_of(by: Option<&Principal>) -> Option<u64> {
    match by {
        Some(Principal::Account(account)) => Some(*account),
        _ => None,
    }
}

fn closed(ctx: &QueryCtx, event: &Watched) -> bool {
    let change = match event {
        Watched::Opened { repo, n, .. }
        | Watched::Head { repo, n, .. }
        | Watched::Edited { repo, n, .. }
        | Watched::Reviewed { repo, n, .. }
        | Watched::Merged { repo, n, .. }
        | Watched::Closed { repo, n, .. }
        | Watched::Staged { repo, n, .. }
        | Watched::Left { repo, n, .. } => crate::state::load_change(ctx, repo, *n),
        Watched::Status { status, .. } => return !matches!(status.state, CheckState::Pending),
        Watched::Moved { .. } | Watched::Dispatched { .. } => return false,
    };
    change.is_ok_and(|change| matches!(change.state, ChangeState::Merged | ChangeState::Closed))
}

fn keep_heads(ctx: &ExecCtx, event: &Watched) {
    let headed = match event {
        Watched::Opened { repo, n, head, .. } | Watched::Head { repo, n, head, .. } => {
            Some((repo, head, n))
        }
        Watched::Merged { repo, n, oid, .. } => Some((repo, oid, n)),
        Watched::Staged {
            repo, n, commit, ..
        } => Some((repo, commit, n)),
        _ => None,
    };
    if let Some((repo, commit, n)) = headed {
        HEADED.insert(ctx, &(repo.clone(), commit.clone(), *n));
    }
}

fn repo_tail(repo: &str) -> Vec<String> {
    crate::repo_segments(repo)
        .into_iter()
        .map(str::to_owned)
        .collect()
}

fn below(repo: &str, words: &[&str]) -> Vec<String> {
    let mut tail = repo_tail(repo);
    tail.extend(words.iter().map(|word| (*word).to_owned()));
    tail
}

fn split(name: &str) -> impl Iterator<Item = &str> {
    name.split('/').filter(|segment| !segment.is_empty())
}

fn change(repo: &str, n: u64) -> Vec<String> {
    crate::change_path(repo, n)
}

pub(crate) fn changes_headed_by(
    ctx: &QueryCtx,
    repo: &str,
    commit: &str,
) -> Result<Vec<u64>, Error> {
    let key = (repo.to_owned(), commit.to_owned());
    let rows = HEADED.scan(ctx, HEADED.prefix_of(&key))?;
    Ok(rows.into_iter().map(|(_, _, n)| n).collect())
}

fn headed_changes(ctx: &QueryCtx, repo: &str, commit: &str) -> Result<Vec<Vec<String>>, Error> {
    let headed = changes_headed_by(ctx, repo, commit)?.into_iter();
    Ok(headed.map(|n| change(repo, n)).collect())
}

fn verdict_word(verdict: &Verdict) -> &'static str {
    match verdict {
        Verdict::Approve => "approve",
        Verdict::Comment => "comment",
        Verdict::RequestChanges => "request changes",
    }
}

const NEITHER: (bool, bool) = (false, false);
const ASKS: (bool, bool) = (false, true);
const SETTLES_AND_ASKS: (bool, bool) = (true, true);

fn on_change(
    repo: &str,
    n: u64,
    kind: &'static str,
    by: Option<Principal>,
    text: String,
    (settles, asks): (bool, bool),
) -> Option<Said> {
    Some(Said {
        tail: change(repo, n),
        kind,
        by,
        text,
        settles,
        asks,
        related: Vec::new(),
    })
}

fn said(ctx: &QueryCtx, event: &Watched) -> Result<Option<Said>, Error> {
    Ok(match event {
        Watched::Moved {
            repo,
            reference,
            new,
            by,
            ..
        } => {
            let reference = String::from_utf8_lossy(reference).into_owned();
            let mut tail = below(repo, &[REF]);
            tail.extend(split(&reference).map(str::to_owned));
            let moved = match new {
                Some(new) => format!("moved to {new}"),
                None => "was deleted".to_owned(),
            };
            Some(Said {
                tail,
                kind: "moved",
                by: by.clone(),
                text: format!("{reference} in {repo} {moved}"),
                settles: true,
                asks: false,
                related: Vec::new(),
            })
        }
        Watched::Opened {
            repo, n, head, by, ..
        } => on_change(
            repo,
            *n,
            "opened",
            Some(by.clone()),
            format!("change {n} opened in {repo} at {head}"),
            NEITHER,
        ),
        Watched::Head { repo, n, head, by } => on_change(
            repo,
            *n,
            "pushed",
            by.clone(),
            format!("change {n} in {repo} moved to {head}"),
            NEITHER,
        ),
        Watched::Edited { repo, n, by, .. } => on_change(
            repo,
            *n,
            "edited",
            by.clone(),
            format!("change {n} in {repo} edited"),
            NEITHER,
        ),
        Watched::Reviewed {
            repo,
            n,
            verdict,
            by,
            ..
        } => on_change(
            repo,
            *n,
            "reviewed",
            Some(by.clone()),
            format!("change {n} in {repo} reviewed: {}", verdict_word(verdict)),
            ASKS,
        ),
        Watched::Merged { repo, n, oid, by } => on_change(
            repo,
            *n,
            "merged",
            Some(by.clone()),
            format!("change {n} in {repo} merged as {oid}"),
            SETTLES_AND_ASKS,
        ),
        Watched::Closed { repo, n, by } => on_change(
            repo,
            *n,
            "closed",
            Some(by.clone()),
            format!("change {n} in {repo} closed"),
            SETTLES_AND_ASKS,
        ),
        Watched::Staged {
            repo, n, commit, ..
        } => on_change(
            repo,
            *n,
            "staged",
            None,
            format!("change {n} in {repo} staged in its merge line as {commit}"),
            NEITHER,
        ),
        Watched::Left {
            repo, n, reason, ..
        } => on_change(
            repo,
            *n,
            "left",
            None,
            format!("change {n} in {repo} left its merge line: {reason}"),
            ASKS,
        ),
        Watched::Dispatched {
            repo,
            event_type,
            commit,
            by,
            ..
        } => Some(Said {
            tail: repo_tail(repo),
            kind: "dispatched",
            by: Some(by.clone()),
            text: format!("{event_type} dispatched in {repo} at {commit}"),
            settles: false,
            asks: false,
            related: Vec::new(),
        }),
        Watched::Status {
            repo,
            commit,
            status,
        } => {
            let (settles, asks) = match status.state {
                CheckState::Pending => return Ok(None),
                CheckState::Passed | CheckState::Superseded { .. } => (true, false),
                CheckState::Failed | CheckState::Errored => {
                    let may_be_anothers_fault =
                        crate::line::is_tested_behind_another(ctx, repo, commit)?;
                    (true, !may_be_anothers_fault)
                }
            };
            Some(Said {
                tail: crate::check_path(repo, commit, &status.context),
                kind: status.state.word(),
                by: Some(status.reporter.clone()),
                text: format!(
                    "{} on {commit} in {repo}: {}",
                    status.context,
                    status.state.word()
                ),
                settles,
                asks,
                related: headed_changes(ctx, repo, commit)?,
            })
        }
    })
}
