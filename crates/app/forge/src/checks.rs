//! Exact-commit statuses reported by their senders, and each repository's required ones, which
//! its merge lines read on the commit they land.
use ::program::{
    Error, ExecCtx, ProgramId, QueryCtx, capacity, invalid, unexpected_reply, wrong_state,
};
use store::Listing;

use crate::state::{STATUS_REQUIRED, STATUSES, load_bounds, load_repo, parse_oid, repo_hash};
use crate::{CheckState, CommitStatus, OpReply, PageResponse, Principal, Watched};

pub(crate) struct Report {
    pub commit: String,
    pub context: String,
    pub state: CheckState,
    pub url: Option<String>,
}

pub(crate) fn status(
    ctx: &ExecCtx,
    actor: &Principal,
    repo: &str,
    report: Report,
) -> Result<(), Error> {
    let hash = repo_hash(&load_repo(ctx, repo)?);
    let commit = parse_oid(hash, &report.commit)?.to_hex();
    let state = match report.state {
        CheckState::Superseded {
            by: Some(superseding_commit),
        } => CheckState::Superseded {
            by: Some(parse_oid(hash, &superseding_commit)?.to_hex()),
        },
        state => state,
    };
    if report.context.trim().is_empty() {
        return Err(invalid("a status names its context"));
    }
    let row = CommitStatus {
        reporter: actor.clone(),
        context: report.context,
        state,
        url: report.url,
        height: ctx.env().height,
    };
    let bound = load_bounds(ctx)?.record_bytes;
    if abi::encode(&row).len() as u64 > bound {
        return Err(capacity(format!(
            "a status is at most {bound} bytes (Bounds.record_bytes)"
        )));
    }
    record(ctx, repo.to_owned(), commit, row)
}

pub(crate) fn record(
    ctx: &ExecCtx,
    repo: String,
    commit: String,
    status: CommitStatus,
) -> Result<(), Error> {
    let of = (
        repo,
        commit,
        status.reporter.clone(),
        status.context.clone(),
    );
    STATUSES.put(ctx, &of, &status);
    let (repo, commit, _, _) = of;
    let event = Watched::Status {
        repo: repo.clone(),
        commit: commit.clone(),
        status,
    };
    crate::watchers::tell(ctx, &event)?;
    crate::line::status_reported(ctx, &repo, &commit)
}

pub(crate) fn statuses(
    ctx: &QueryCtx,
    repo: &str,
    commit: &str,
    listing: &Listing,
) -> Result<PageResponse<CommitStatus>, Error> {
    let hash = repo_hash(&load_repo(ctx, repo)?);
    let commit = parse_oid(hash, commit)?.to_hex();
    Ok(STATUSES
        .page_of(ctx, &(repo.to_owned(), commit), listing)?
        .map(|(_, status)| status))
}

fn account_of(ctx: &QueryCtx, program: &ProgramId) -> Result<Option<Principal>, Error> {
    let account = identity_role::account_of(ctx, program)?;
    Ok(account.map(Principal::Account))
}

pub(crate) fn itself(ctx: &QueryCtx) -> Result<Option<Principal>, Error> {
    account_of(ctx, &ctx.env().program)
}

fn whose_word_counts(
    ctx: &QueryCtx,
    mut required: Vec<(String, Principal)>,
) -> Result<Vec<(String, Principal)>, Error> {
    if required.is_empty() {
        return Ok(required);
    }
    let env = ctx.env();
    let Some(runs_checks) = env.roles.get(forge_ci_contract::ROLE) else {
        return Ok(required);
    };
    let (Some(forge), Some(ci)) = (itself(ctx)?, account_of(ctx, runs_checks)?) else {
        return Ok(required);
    };
    for (_, reporter) in &mut required {
        if *reporter == forge {
            *reporter = ci.clone();
        }
    }
    Ok(required)
}

pub(crate) fn required(ctx: &QueryCtx, repo: &str) -> Result<Vec<(String, Principal)>, Error> {
    let rows = STATUS_REQUIRED.scan(ctx, STATUS_REQUIRED.prefix_of(&repo.to_owned()))?;
    let required = rows
        .into_iter()
        .map(|((_, context), reporter)| (context, reporter));
    whose_word_counts(ctx, required.collect())
}

pub(crate) struct Required {
    pub context: String,
    pub reporter: Principal,
    pub said: Option<CheckState>,
}

pub(crate) fn required_on(
    ctx: &QueryCtx,
    repo: &str,
    commit: &str,
) -> Result<Vec<Required>, Error> {
    let on_commit = |(context, reporter): (String, Principal)| -> Result<Required, Error> {
        let of = (
            repo.to_owned(),
            commit.to_owned(),
            reporter.clone(),
            context.clone(),
        );
        let said = STATUSES.get(ctx, &of)?.map(|status| status.state);
        Ok(Required {
            context,
            reporter,
            said,
        })
    };
    required(ctx, repo)?.into_iter().map(on_commit).collect()
}

/// The checks of a merge line's squash that ci runs nothing for there, since they wait for what its
/// change's head says. A program in that role that has no such answer runs each of them itself.
fn wait_for_the_head(
    ctx: &QueryCtx,
    repo: &str,
    commit: &str,
) -> Result<Vec<(String, Principal)>, Error> {
    use forge_ci_contract::{Query, Reply};
    let Some(ci) = ctx.env().roles.get(forge_ci_contract::ROLE).cloned() else {
        return Ok(Vec::new());
    };
    let Some(reporter) = account_of(ctx, &ci)? else {
        return Ok(Vec::new());
    };
    let asked = Query::WaitForHead {
        repo: repo.to_owned(),
        commit: commit.to_owned(),
    };
    let Ok(Reply::WaitForHead(contexts)) = ctx.query::<Query, Reply>(ci, &asked) else {
        return Ok(Vec::new());
    };
    let of_ci = contexts.into_iter().map(|said| (said, reporter.clone()));
    Ok(of_ci.collect())
}

/// Whether a required check still runs at a merge line's squash, or has yet to start there.
pub(crate) fn one_runs_at(ctx: &QueryCtx, repo: &str, commit: &str) -> Result<bool, Error> {
    let mut to_end = required_on(ctx, repo, commit)?;
    to_end.retain(|check| matches!(check.said, None | Some(CheckState::Pending)));
    if to_end.is_empty() {
        return Ok(false);
    }
    let elsewhere = wait_for_the_head(ctx, repo, commit)?;
    let mut to_end = to_end.into_iter();
    Ok(to_end.any(|check| !elsewhere.contains(&(check.context, check.reporter))))
}

/// Whether the test of a merge line's squash is over: a required check failed there, or each that runs there
/// passed. What waits for the change's head is no test of the squash.
pub(crate) fn have_judged(ctx: &QueryCtx, repo: &str, commit: &str) -> Result<bool, Error> {
    let required = required_on(ctx, repo, commit)?.into_iter();
    let said: Vec<CheckState> = required.filter_map(|check| check.said).collect();
    if said.contains(&CheckState::Failed) {
        return Ok(true);
    }
    let one_broke = said
        .iter()
        .any(|said| matches!(said, CheckState::Errored | CheckState::Superseded { .. }));
    Ok(!one_broke && !one_runs_at(ctx, repo, commit)?)
}

pub(crate) fn waits_for_ci(ctx: &QueryCtx, repo: &str, commit: &str) -> Result<bool, Error> {
    let Some(ci) = ctx.env().roles.get(forge_ci_contract::ROLE).cloned() else {
        return Ok(false);
    };
    let Some(reporter) = account_of(ctx, &ci)? else {
        return Ok(false);
    };
    let is_required = required(ctx, repo)?
        .iter()
        .any(|(_, named)| *named == reporter);
    if !is_required {
        return Ok(false);
    }
    let of = (repo.to_owned(), commit.to_owned(), reporter);
    let said = STATUSES.scan(ctx, STATUSES.prefix_of(&of).limit(1))?;
    Ok(said.is_empty())
}

pub(crate) fn never_comes(
    ctx: &QueryCtx,
    context: &str,
    reporter: &Principal,
) -> Result<Option<String>, Error> {
    let nobody_runs_checks = itself(ctx)?.as_ref() == Some(reporter);
    Ok(nobody_runs_checks.then(|| {
        format!(
            "{context} is required of the program that runs this network's checks, and none fills the role {} here",
            forge_ci_contract::ROLE
        )
    }))
}

pub(crate) fn required_statuses(
    ctx: &QueryCtx,
    repo: &str,
    listing: &Listing,
) -> Result<PageResponse<(String, Principal)>, Error> {
    load_repo(ctx, repo)?;
    let mut page = STATUS_REQUIRED
        .page_of(ctx, &repo.to_owned(), listing)?
        .map(|((_, context), reporter)| (context, reporter));
    page.items = whose_word_counts(ctx, page.items)?;
    Ok(page)
}

fn runs_in(ctx: &QueryCtx, ci: &ProgramId, repo: &str) -> Result<bool, Error> {
    use forge_ci_contract::{Query, Reply};
    let asked = Query::Enrolled {
        repo: repo.to_owned(),
    };
    match ctx.query::<Query, Reply>(ci.clone(), &asked)? {
        Reply::Enrolled(enrolled) => Ok(enrolled.is_some()),
        other => Err(unexpected_reply(ci, "Enrolled", &other)),
    }
}

fn turns_it_on(repo: &str, change: Option<u64>) -> String {
    let change = change.map_or("null".to_owned(), |n| n.to_string());
    format!(r#"{{"enroll": {{"repo": "{repo}", "change": {change}}}}}"#)
}

/// What whoever commits a workflow file is told where nothing starts it.
pub(crate) fn unstarted(ctx: &QueryCtx, repo: &str) -> Result<Option<String>, Error> {
    let Ok(ci) = ctx.env().role(forge_ci_contract::ROLE).cloned() else {
        return Ok(None);
    };
    if runs_in(ctx, &ci, repo)? {
        return Ok(None);
    }
    Ok(Some(format!(
        "none ran, and none will: {ci} runs no workflow file of {repo} until its op {} turns it on, which also says whether each file reads",
        turns_it_on(repo, None)
    )))
}

/// What an open change with workflow files and no check says of why, whether or not the program that
/// runs checks answers. It is asked for its own rows alone: forge answers a query here, and a program
/// that asked it back would be refused.
pub(crate) fn none_ran(ctx: &QueryCtx, repo: &str, n: u64) -> Option<String> {
    let ci = ctx.env().role(forge_ci_contract::ROLE).cloned().ok()?;
    let folder = forge_ci_contract::WORKFLOWS;
    Some(match runs_in(ctx, &ci, repo) {
        Ok(false) => format!(
            "{ci} runs nothing in {repo}, so no file in {folder} starts: its op {} turns it on and starts this change's checks. Whoever may change the repository's settings sends it",
            turns_it_on(repo, Some(n))
        ),
        Ok(true) => format!(
            r#"{ci} is on in {repo}, and no check stands at this change's head: its query {{"unstarted": {{"repo": "{repo}", "change": {n}}}}} says whether a file in {folder} was missed, and its op {{"start": {{"repo": "{repo}", "change": {n}}}}} then starts it"#
        ),
        Err(why) => format!("{ci} did not say whether it runs anything in {repo}: {why}"),
    })
}

fn ci_that_reports_as(ctx: &QueryCtx, reporter: &Principal) -> Result<Option<ProgramId>, Error> {
    let Ok(ci) = ctx.env().role(forge_ci_contract::ROLE).cloned() else {
        return Ok(None);
    };
    let is_its_word = account_of(ctx, &ci)?.as_ref() == Some(reporter);
    let says_forge = itself(ctx)?.as_ref() == Some(reporter);
    Ok((is_its_word || says_forge).then_some(ci))
}

fn would_be_reported(
    ctx: &ExecCtx,
    repo: &str,
    context: &str,
    reporter: &Principal,
) -> Result<(), Error> {
    let Some(ci) = ci_that_reports_as(ctx, reporter)? else {
        return Ok(());
    };
    if runs_in(ctx, &ci, repo)? {
        return Ok(());
    }
    Err(wrong_state(format!(
        "{ci} runs nothing in {repo} yet, so nothing would report {context} and nothing could merge: turn it on there first, with its op {}, and require this then",
        turns_it_on(repo, None)
    )))
}

pub(crate) fn is_required(
    ctx: &QueryCtx,
    repo: &str,
    context: &str,
    required: bool,
) -> Result<OpReply, Error> {
    let ci = ctx.env().role(forge_ci_contract::ROLE).cloned().ok();
    let still_runs = match ci.filter(|_| !required) {
        Some(ci) if runs_in(ctx, &ci, repo)? => Some(format!(
            r#"{ci} runs the checks of {repo} as before, though no merge waits for this one now: its op {{"withdraw": {{"repo": "{repo}"}}}} stops them all"#
        )),
        _ => None,
    };
    Ok(OpReply::Required {
        height: ctx.env().height,
        context: context.to_owned(),
        required,
        still_runs,
    })
}

pub(crate) fn set_required(
    ctx: &ExecCtx,
    repo: &str,
    context: String,
    reporter: Principal,
    required: bool,
) -> Result<OpReply, Error> {
    load_repo(ctx, repo)?;
    if context.trim().is_empty() {
        return Err(invalid("a required status names its context"));
    }
    let nobody_ever_reports_it = required && reporter == Principal::Root;
    if nobody_ever_reports_it {
        return Err(invalid(format!(
            "an account reports a status, root never does, so nothing could merge: give reporter as {{\"account\": <number>}}, {}'s own account (identity's Who) for what the program in the role ci reports",
            ctx.env().program
        )));
    }
    if required {
        would_be_reported(ctx, repo, &context, &reporter)?;
    }
    let key = (repo.to_owned(), context);
    match required {
        true => STATUS_REQUIRED.put(ctx, &key, &reporter),
        false => STATUS_REQUIRED.remove(ctx, &key),
    }
    crate::line::restage_repo(ctx, repo)?;
    is_required(ctx, repo, &key.1, required)
}
