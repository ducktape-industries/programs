//! What each op checks and writes: the network's rules, and each change event forge tells, posted
//! as one notice in the room its change was mirrored into when it opened, a check that ends on one
//! of its commits included.
use ::program::{Error, ExecCtx, Principal, QueryCtx, Reply as Wanted, invalid, unexpected_reply};
use conversations::message::Status;
use forge::{Change, CheckState, CommitStatus, Revision, Verdict, Watched};
use store::{PageRequest, PageResponse};

use crate::state::{COMMITS, REPORTERS, ROOMS, RULES, SOURCES, next_notice};
use crate::{Mirror, Rule};

const CAPTURE: &str = "{}";

struct Line {
    word: String,
    status: Status,
    detail: String,
    concerns: Vec<u64>,
    link: Option<String>,
}

pub(crate) fn set_rules(ctx: &ExecCtx, rules: Vec<Rule>) -> Result<(), Error> {
    ctx.sender()?;
    for rule in &rules {
        check(rule)?;
    }
    RULES.put(ctx, &rules);
    Ok(())
}

pub(crate) fn set_reporters(ctx: &ExecCtx, reporters: Vec<Principal>) -> Result<(), Error> {
    ctx.sender()?;
    let rules = RULES.get(ctx)?.unwrap_or_default();
    RULES.put(ctx, &rules);
    REPORTERS.put(ctx, &reporters);
    Ok(())
}

pub(crate) fn reporters_of(ctx: &QueryCtx) -> Result<Vec<Principal>, Error> {
    Ok(REPORTERS.get(ctx)?.unwrap_or_default())
}

fn check(rule: &Rule) -> Result<(), Error> {
    let names_both = !rule.branch.is_empty() && !rule.room.is_empty();
    if !names_both {
        return Err(invalid("a rule names a branch and a room"));
    }
    let captures = |text: &str| text.matches(CAPTURE).count();
    let fillable = captures(&rule.branch) <= 1 && captures(&rule.room) <= captures(&rule.branch);
    if !fillable {
        return Err(invalid(
            "a rule's branch holds {} at most once, and its room only where its branch does",
        ));
    }
    Ok(())
}

pub(crate) fn room_for(rules: &[Rule], branch: &str) -> Option<String> {
    rules.iter().find_map(|rule| matched(rule, branch))
}

pub(crate) fn branch_room(ctx: &QueryCtx, branch: &str) -> Result<Option<String>, Error> {
    let Some(room) = room_for(&rules_of(ctx)?, branch) else {
        return Ok(None);
    };
    Ok(open(ctx, &room)?.then_some(room))
}

fn matched(rule: &Rule, branch: &str) -> Option<String> {
    let Some((before, after)) = rule.branch.split_once(CAPTURE) else {
        return branch.starts_with(&rule.branch).then(|| rule.room.clone());
    };
    let rest = branch.strip_prefix(before)?;
    let segment = rest.split_once('/').map_or(rest, |(segment, _)| segment);
    let end = (1..=segment.len())
        .rev()
        .filter(|end| segment.is_char_boundary(*end))
        .find(|end| rest[*end..].starts_with(after))?;
    Some(rule.room.replacen(CAPTURE, &segment[..end], 1))
}

pub(crate) fn watched(ctx: &ExecCtx, event: Watched) -> Result<(), Error> {
    match event {
        Watched::Opened {
            repo,
            n,
            from,
            head,
            by,
            ..
        } => opened(ctx, &repo, n, &from, &head, &by),
        Watched::Reviewed {
            repo,
            n,
            id,
            verdict,
            by,
        } => {
            let (said, status) = match verdict {
                Verdict::Approve => ("approved", Status::Passed),
                Verdict::RequestChanges => ("changes requested", Status::Failed),
                Verdict::Comment => ("commented", Status::Note),
            };
            tell(ctx, &repo, n, |_| Line {
                word: format!("review {id}"),
                status,
                detail: format!("review {id}: {said} by {}", who(&by)),
                concerns: Vec::new(),
                link: None,
            })
        }
        Watched::Merged { repo, n, oid, by } => {
            tell(ctx, &repo, n, |change| Line {
                word: "merged".into(),
                status: Status::Passed,
                detail: format!("merged into {} by {}", branch(&change.into), who(&by)),
                concerns: Vec::new(),
                link: None,
            })?;
            if let Some(room) = ROOMS.get(ctx, &(repo.clone(), n))? {
                COMMITS.put(ctx, &(repo.clone(), oid), &(n, room));
            }
            forget(ctx, &repo, n)
        }
        Watched::Closed { repo, n, by } => {
            tell(ctx, &repo, n, |_| Line {
                word: "closed".into(),
                status: Status::Note,
                detail: format!("closed by {}", who(&by)),
                concerns: Vec::new(),
                link: None,
            })?;
            forget(ctx, &repo, n)
        }
        Watched::Moved {
            repo,
            reference,
            new: Some(oid),
            ..
        } => moved(ctx, &repo, &reference, &oid),
        Watched::Status {
            repo,
            commit,
            status,
        } => checked(ctx, &repo, &commit, &status),
        Watched::Left {
            repo, n, reason, ..
        } => tell(ctx, &repo, n, |change| Line {
            word: "left the merge line".into(),
            status: Status::Failed,
            detail: format!(
                "left the merge line into {}: {reason}",
                branch(&change.into)
            ),
            concerns: Vec::new(),
            link: None,
        }),
        Watched::Moved { .. }
        | Watched::Dispatched { .. }
        | Watched::Edited { .. }
        | Watched::Staged { .. }
        | Watched::Head { .. } => Ok(()),
    }
}

fn forget(ctx: &ExecCtx, repo: &str, n: u64) -> Result<(), Error> {
    let key = (repo.to_owned(), n);
    if ROOMS.get(ctx, &key)?.is_none() {
        return Ok(());
    }
    if let Revision::Ref(reference) = change(ctx, repo, n)?.from {
        SOURCES.remove(ctx, &(repo.to_owned(), reference));
    }
    ROOMS.remove(ctx, &key);
    Ok(())
}

fn moved(ctx: &ExecCtx, repo: &str, reference: &[u8], oid: &str) -> Result<(), Error> {
    let Some(n) = SOURCES.get(ctx, &(repo.to_owned(), reference.to_vec()))? else {
        return Ok(());
    };
    let Some(room) = ROOMS.get(ctx, &(repo.to_owned(), n))? else {
        return Ok(());
    };
    COMMITS.put(ctx, &(repo.to_owned(), oid.to_owned()), &(n, room));
    Ok(())
}

fn checked(ctx: &ExecCtx, repo: &str, commit: &str, status: &CommitStatus) -> Result<(), Error> {
    let (word, state) = match status.state {
        CheckState::Pending => return Ok(()),
        CheckState::Passed => ("passed", Status::Passed),
        CheckState::Failed => ("failed", Status::Failed),
        CheckState::Errored => ("errored", Status::Failed),
    };
    let Some((n, room)) = told_at(ctx, repo, commit, &status.reporter)? else {
        return Ok(());
    };
    let change = change(ctx, repo, n)?;
    let short = commit.get(..12).unwrap_or(commit);
    let context = &status.context;
    post(ctx, &room, repo, &change, |change| Line {
        word: format!("check {context}"),
        status: state,
        detail: format!(
            "{context} {word} at {short}, reported by {}",
            who(&status.reporter)
        ),
        concerns: change.author.account().into_iter().collect(),
        link: status.url.clone(),
    })
}

pub(crate) fn status_room(
    ctx: &QueryCtx,
    repo: &str,
    commit: &str,
    reporter: &Principal,
) -> Result<Option<String>, Error> {
    Ok(told_at(ctx, repo, commit, reporter)?.map(|(_, room)| room))
}

fn told_at(
    ctx: &QueryCtx,
    repo: &str,
    commit: &str,
    reporter: &Principal,
) -> Result<Option<(u64, String)>, Error> {
    if !reporters_of(ctx)?.contains(reporter) {
        return Ok(None);
    }
    let Some((n, room)) = COMMITS.get(ctx, &(repo.to_owned(), commit.to_owned()))? else {
        return Ok(None);
    };
    Ok(open(ctx, &room)?.then_some((n, room)))
}

fn opened(
    ctx: &ExecCtx,
    repo: &str,
    n: u64,
    from: &Revision,
    head: &str,
    by: &Principal,
) -> Result<(), Error> {
    let Revision::Ref(reference) = from else {
        return Ok(());
    };
    let Some(name) = reference
        .strip_prefix(b"refs/heads/")
        .and_then(|name| std::str::from_utf8(name).ok())
    else {
        return Ok(());
    };
    let rules = RULES.get(ctx)?.unwrap_or_default();
    let Some(room) = room_for(&rules, name) else {
        return Ok(());
    };
    if !open(ctx, &room)? {
        return Ok(());
    }
    ROOMS.put(ctx, &(repo.to_owned(), n), &room);
    crate::rooms::kept(ctx, &room, repo, n);
    SOURCES.put(ctx, &(repo.to_owned(), reference.clone()), &n);
    COMMITS.put(ctx, &(repo.to_owned(), head.to_owned()), &(n, room.clone()));
    let change = change(ctx, repo, n)?;
    let own = crate::own::room(ctx, repo, n)?;
    post(ctx, &room, repo, &change, |_| Line {
        word: "opened".into(),
        status: Status::Running,
        detail: format!(
            "opened by {} from {name}; its conversation is in {}",
            who(by),
            own
        ),
        concerns: Vec::new(),
        link: None,
    })
}

fn tell(
    ctx: &ExecCtx,
    repo: &str,
    n: u64,
    line: impl FnOnce(&Change) -> Line,
) -> Result<(), Error> {
    let Some(room) = ROOMS.get(ctx, &(repo.to_owned(), n))? else {
        return Ok(());
    };
    let change = change(ctx, repo, n)?;
    post(ctx, &room, repo, &change, line)
}

fn post(
    ctx: &ExecCtx,
    room: &str,
    repo: &str,
    change: &Change,
    line: impl FnOnce(&Change) -> Line,
) -> Result<(), Error> {
    let line = line(change);
    let notify = conversations::Op::Notify {
        at: conversations::Address::of(chat::room(room)),
        message_id: next_notice(ctx)?,
        notice: conversations::Notice {
            kind: crate::NOTICE.into(),
            group: format!("{} {repo} {}", line.word, change.n),
            subject: format!("{repo} #{}: {}", change.n, change.title),
            link: line.link.or_else(|| crate::notice_link(repo, change.n)),
            status: line.status,
            detail: line.detail,
            concerns: line.concerns,
        },
        by: None,
        text: None,
    };
    ctx.emit(conversations::PROGRAM, &notify, Wanted::Wanted);
    Ok(())
}

fn open(ctx: &QueryCtx, room: &str) -> Result<bool, Error> {
    let query = chat::Query::Channel {
        channel_id: room.to_owned(),
    };
    match ctx.query::<chat::Query, chat::Reply>(chat::PROGRAM, &query)? {
        chat::Reply::Channel(info) => {
            Ok(info.is_some_and(|info| !info.channel.archived && !info.channel.members_only()))
        }
        other => Err(unexpected_reply(chat::PROGRAM, "Channel", &other)),
    }
}

pub(crate) fn change(ctx: &QueryCtx, repo: &str, n: u64) -> Result<Change, Error> {
    let query = forge::Query::Change {
        repo: repo.to_owned(),
        n,
        page: PageRequest::first(1),
    };
    match ctx.query::<forge::Query, forge::Reply>(forge::PROGRAM, &query)? {
        forge::Reply::Change { change, .. } => Ok(change),
        other => Err(unexpected_reply(forge::PROGRAM, "Change", &other)),
    }
}

fn who(by: &Principal) -> String {
    match by {
        Principal::Account(number) => format!("account {number}"),
        Principal::Root => "the chain".into(),
    }
}

pub(crate) fn branch(name: &[u8]) -> String {
    let name = name.strip_prefix(b"refs/heads/").unwrap_or(name);
    String::from_utf8_lossy(name).into_owned()
}

pub(crate) fn rules_of(ctx: &QueryCtx) -> Result<Vec<Rule>, Error> {
    Ok(RULES.get(ctx)?.unwrap_or_default())
}

pub(crate) fn room_of(ctx: &QueryCtx, repo: String, n: u64) -> Result<Option<String>, Error> {
    ROOMS.get(ctx, &(repo, n))
}

pub(crate) fn mirrored(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Mirror>, Error> {
    Ok(ROOMS
        .range(ctx, page)?
        .map(|((repo, n), room)| Mirror { repo, n, room }))
}
