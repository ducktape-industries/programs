//! What forge-ci reads of forge, by its contract alone: who may do what in a repository, a commit's
//! workflow files, a change and its target, branches compared, and the statuses asked of forge-ci.
use ::program::{Error, ProgramId, QueryCtx, unexpected_reply};
use forge_ci_contract::Event;
use forge_contract::{
    Change, ChangeState, CheckState, FileRead, FolderFile, MergeTested, Op, PageRequest, Principal,
    Query, Reply, Revision, Right,
};

use crate::hearing;
use crate::runs::Started;
use crate::state::Beside;
use crate::workflow::{WORKFLOWS, Workflow, is_a_workflow, parse, starts_on};

pub(crate) const EACH_PAGE: u64 = 50;

pub(crate) fn program(ctx: &QueryCtx) -> Result<ProgramId, Error> {
    Ok(ctx.env().role(forge_contract::ROLE)?.clone())
}

pub(crate) fn link(ctx: &QueryCtx, tail: &[String]) -> Result<Option<String>, Error> {
    let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
    Ok(ducklink::path(&program(ctx)?, &tail))
}

fn ask(ctx: &QueryCtx, query: &Query) -> Result<Reply, Error> {
    ctx.query::<Query, Reply>(program(ctx)?, query)
}

fn other<T>(ctx: &QueryCtx, asked: &str, reply: &Reply) -> Result<T, Error> {
    Err(unexpected_reply(&program(ctx)?, asked, reply))
}

fn every<T>(
    mut page_after: impl FnMut(PageRequest) -> Result<store::PageResponse<T>, Error>,
) -> Result<Vec<T>, Error> {
    let mut items = Vec::new();
    let mut after = None;
    loop {
        let page = page_after(PageRequest::resume(after, EACH_PAGE))?;
        items.extend(page.items);
        after = page.next;
        if after.is_none() {
            return Ok(items);
        }
    }
}

pub(crate) fn admits(
    ctx: &QueryCtx,
    repo: &str,
    account: u64,
    right: Right,
) -> Result<bool, Error> {
    let asked = Query::Admits {
        repo: repo.to_owned(),
        account,
        right,
    };
    match ask(ctx, &asked)? {
        Reply::Admits { admitted, .. } => Ok(admitted),
        reply => other(ctx, "Admits", &reply),
    }
}

pub(crate) struct File {
    pub(crate) name: String,
    pub(crate) workflow: Result<Workflow, String>,
}

impl File {
    pub(crate) fn starts_on(&self, event: &Event) -> bool {
        starts_on(&self.workflow, event)
    }
}

pub(crate) fn workflows(ctx: &QueryCtx, started: &Started) -> Result<Vec<File>, Error> {
    let of_a_change = matches!(started.event, Event::Opened { .. } | Event::Updated { .. });
    let into = started.target.as_ref().filter(|_| of_a_change);
    workflows_of(
        ctx,
        &started.repo,
        &started.commit,
        into.map(|target| target.commit.as_str()),
    )
}

pub(crate) fn workflows_of(
    ctx: &QueryCtx,
    repo: &str,
    at: &str,
    into: Option<&str>,
) -> Result<Vec<File>, Error> {
    let files = every(|page| {
        let asked = Query::Folder {
            repo: repo.to_owned(),
            at: at.to_owned(),
            into: into.map(str::to_owned),
            path: WORKFLOWS.as_bytes().to_vec(),
            page,
        };
        match ask(ctx, &asked)? {
            Reply::Folder { page, .. } => Ok(page),
            reply => other(ctx, "Folder", &reply),
        }
    })?;
    let read = files.into_iter().filter_map(|file| {
        let FolderFile { name, read } = file.read()?;
        let name = String::from_utf8(name).ok()?;
        is_a_workflow(&name).then(|| File {
            name,
            workflow: text(read.read()).and_then(|text| {
                let workflow = parse(&text)?;
                hearing::starts_no_loop(ctx, &workflow)?;
                Ok(workflow)
            }),
        })
    });
    Ok(read.collect())
}

fn text(read: Option<FileRead>) -> Result<String, String> {
    match read.ok_or("forge says of it what this forge-ci does not know: update forge-ci")? {
        FileRead::Text(text) => Ok(text),
        FileRead::Binary => Err("it is not UTF-8 text".to_owned()),
        FileRead::Oversize { size } => Err(format!(
            "it is {size} bytes, more than forge answers whole (its Bounds.blob_bytes)"
        )),
        FileRead::Unmerged => {
            Err("the change and its target both changed it, and the two do not merge".to_owned())
        }
    }
}

pub(crate) struct Heads {
    pub(crate) source: Option<String>,
    pub(crate) target: Option<String>,
}

pub(crate) fn change(ctx: &QueryCtx, repo: &str, n: u64) -> Result<(Change, Heads), Error> {
    let asked = Query::Change {
        repo: repo.to_owned(),
        n,
        page: PageRequest::first(1),
    };
    match ask(ctx, &asked)? {
        Reply::Change {
            change,
            source_head: source,
            target_head: target,
            ..
        } => Ok((change, Heads { source, target })),
        reply => other(ctx, "Change", &reply),
    }
}

pub(crate) fn target_of(
    ctx: &QueryCtx,
    repo: &str,
    n: u64,
    commit: &str,
) -> Result<Option<Beside>, Error> {
    let (change, heads) = change(ctx, repo, n)?;
    let open = change.state == ChangeState::Open;
    match heads.target.filter(|_| open) {
        Some(head) => beside(ctx, repo, commit, &change.into, head),
        None => Ok(None),
    }
}

pub(crate) fn beside(
    ctx: &QueryCtx,
    repo: &str,
    commit: &str,
    reference: &[u8],
    head: String,
) -> Result<Option<Beside>, Error> {
    let Some(branch) = branch_name(reference) else {
        return Ok(None);
    };
    let apart = compared(ctx, repo, commit, Revision::Oid(head.clone()))
        .ok()
        .flatten();
    let (ahead, behind) = apart.unwrap_or_default();
    Ok(Some(Beside {
        branch,
        commit: head,
        ahead,
        behind,
    }))
}

pub(crate) fn branch_name(reference: &[u8]) -> Option<String> {
    let branch = reference.strip_prefix(b"refs/heads/")?;
    String::from_utf8(branch.to_vec()).ok()
}

fn compared(
    ctx: &QueryCtx,
    repo: &str,
    commit: &str,
    into: Revision,
) -> Result<Option<(u64, u64)>, Error> {
    let asked = Query::Compare {
        repo: repo.to_owned(),
        from: Revision::Oid(commit.to_owned()),
        into,
    };
    match ask(ctx, &asked)? {
        Reply::Compare { comparison, .. } => Ok(comparison
            .base
            .is_some()
            .then_some((comparison.ahead, comparison.behind))),
        reply => other(ctx, "Compare", &reply),
    }
}

pub(crate) fn holds(ctx: &QueryCtx, repo: &str, commit: &str, reference: &[u8]) -> bool {
    let into = Revision::Ref(reference.to_vec());
    matches!(compared(ctx, repo, commit, into), Ok(Some((0, _))))
}

pub(crate) fn default_branch(ctx: &QueryCtx, repo: &str) -> Result<Vec<u8>, Error> {
    let asked = Query::Repo {
        repo: repo.to_owned(),
    };
    match ask(ctx, &asked)? {
        Reply::Repo { repo, .. } => Ok(repo.repo.settings.head),
        reply => other(ctx, "Repo", &reply),
    }
}

/// The newest commit of a repository's default branch, or none while it has no commit.
pub(crate) fn newest(ctx: &QueryCtx, repo: &str) -> Result<Option<String>, Error> {
    let asked = Query::RefsNamed {
        repo: repo.to_owned(),
        names: vec![default_branch(ctx, repo)?],
    };
    match ask(ctx, &asked)? {
        Reply::RefsNamed(found) => Ok(found.into_iter().next().map(|held| held.target)),
        reply => other(ctx, "RefsNamed", &reply),
    }
}

pub(crate) fn protected(ctx: &QueryCtx, repo: &str) -> Result<Vec<Vec<u8>>, Error> {
    let head = default_branch(ctx, repo)?;
    let mut branches = vec![head.clone()];
    let named = every(|page| {
        let asked = Query::Protected {
            repo: repo.to_owned(),
            page,
        };
        match ask(ctx, &asked)? {
            Reply::Protected { page, .. } => Ok(page),
            reply => other(ctx, "Protected", &reply),
        }
    })?;
    branches.extend(named.into_iter().filter(|branch| *branch != head));
    Ok(branches)
}

pub(crate) fn commit_at(ctx: &QueryCtx, repo: &str, rev: &str) -> Result<String, Error> {
    let is_an_id = matches!(rev.len(), 40 | 64) && rev.bytes().all(|b| b.is_ascii_hexdigit());
    let from = match rev {
        id if is_an_id => Revision::Oid(id.to_owned()),
        full if full.starts_with("refs/") => Revision::Ref(full.as_bytes().to_vec()),
        branch => Revision::Ref(format!("refs/heads/{branch}").into_bytes()),
    };
    let asked = Query::Log {
        repo: repo.to_owned(),
        from,
        exclude: None,
        page: PageRequest::first(1),
    };
    match ask(ctx, &asked)? {
        Reply::Log { tip, .. } => Ok(tip),
        reply => other(ctx, "Log", &reply),
    }
}

pub(crate) fn required_of(ctx: &QueryCtx, repo: &str, account: u64) -> Result<Vec<String>, Error> {
    let required = every(|page| {
        let asked = Query::StatusRequired {
            repo: repo.to_owned(),
            page,
        };
        match ask(ctx, &asked)? {
            Reply::StatusRequired { page, .. } => Ok(page),
            reply => other(ctx, "StatusRequired", &reply),
        }
    })?;
    Ok(required
        .into_iter()
        .filter(|(_, reporter)| *reporter == Principal::Account(account))
        .map(|(context, _)| context)
        .collect())
}

pub(crate) fn checked(ctx: &QueryCtx, repo: &str, commit: &str) -> Result<bool, Error> {
    let said = every(|page| {
        let asked = Query::Statuses {
            repo: repo.to_owned(),
            commit: commit.to_owned(),
            page,
        };
        match ask(ctx, &asked)? {
            Reply::Statuses { page, .. } => Ok(page),
            reply => other(ctx, "Statuses", &reply),
        }
    })?;
    Ok(said.iter().any(|status| {
        let file = status.context.split('#').next().unwrap_or_default();
        let gave_way = matches!(status.state, CheckState::Superseded { .. });
        is_a_workflow(file) && !gave_way
    }))
}

pub(crate) fn is_staged(
    ctx: &QueryCtx,
    repo: &str,
    into: &[u8],
    commit: &str,
) -> Result<bool, Error> {
    let tested = every(|page| {
        let asked = Query::MergeTested {
            repo: repo.to_owned(),
            into: into.to_vec(),
            page,
        };
        match ask(ctx, &asked)? {
            Reply::MergeTested { page, .. } => Ok(page),
            reply => other(ctx, "MergeTested", &reply),
        }
    })?;
    Ok(tested
        .iter()
        .filter_map(|tested| tested.read())
        .any(|tested| matches!(tested, MergeTested::Staged(staged) if staged.commit == commit)))
}

pub(crate) fn status(
    repo: &str,
    commit: &str,
    context: String,
    state: CheckState,
    url: Option<String>,
) -> Op {
    Op::Status {
        repo: repo.to_owned(),
        commit: commit.to_owned(),
        context,
        state,
        url,
    }
}
