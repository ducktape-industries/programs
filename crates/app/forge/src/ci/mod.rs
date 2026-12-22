//! forge's CI: its own events start a commit's workflows, each job one check; forge asks compute
//! for a check's run itself, or the accounts its job names claim and report it, and each check's
//! state is its commit's status, reported by forge.
pub(crate) mod workflow;

use std::collections::BTreeMap;

use ::program::{
    BlobId, Cause, Ctx, Error, ExecCtx, QueryCtx, Reply, code, corrupt, invalid, not_found,
    unauthorized, unexpected_reply, wrong_state,
};
use serde_json::{Value, json};
use store::{Item, Listing};

use crate::checks::Report;
use crate::state::{
    CI_ASKING, CI_BY_COMMIT, CI_BY_EVENT, CI_BY_RUN, CI_CHECKS, CI_COMPUTE_RUNS, CI_FORGE_INPUTS,
    CI_HOLDING, CI_KEEP_STARTED, CI_LAST_CHECK, CI_LAST_RUN, CI_LINES, CI_MET, CI_OUTPUTS,
    CI_QUEUED_FOR, CI_RUNS, CI_TARGETS, PROTECTED, STATUS_REQUIRED, load_bounds, load_repo,
};
use crate::{ChangeState, CheckState, Content, Op, PageResponse, Principal, Revision, Watched};
use crate::{
    CiCheck, CiEvent, CiForgeInput, CiJob, CiNeed, CiOutput, CiOutputs, CiRun, CiState, CiTarget,
};
use workflow::WORKFLOWS;

const DISPATCH_PAYLOAD: &str = "DISPATCH_PAYLOAD";
const RUN_OUTPUT_LINE: &[u8] = b"ci-run/";
const LABEL_OF_THE_OLD_RUNNER: &str = "pods";

pub(crate) const HEARD_TAG: u8 = 44;

struct Started<'a> {
    repo: &'a str,
    commit: &'a str,
    event: CiEvent,
    by: Option<Principal>,
    payload: Option<Vec<u8>>,
    target: Option<CiTarget>,
}

fn started<'a>(
    repo: &'a str,
    commit: &'a str,
    event: CiEvent,
    by: Option<Principal>,
) -> Started<'a> {
    Started {
        repo,
        commit,
        event,
        by,
        payload: None,
        target: None,
    }
}

pub(crate) fn heard(ctx: &ExecCtx, event: &Watched) -> Result<(), Error> {
    match event {
        Watched::Moved {
            repo,
            reference,
            old,
            new: Some(commit),
            by,
            ..
        } => {
            let why = format!(
                "superseded by a push of {} to {}",
                short(commit),
                branch(reference)
            );
            let event = CiEvent::Push {
                reference: reference.clone(),
            };
            let started = Started {
                target: branch_target(reference, old.clone()),
                ..started(repo, commit, event, by.clone())
            };
            replace(ctx, &started, reference, &why)?;
            withdraw_what_targets_left(ctx, repo, reference)
        }
        Watched::Dispatched {
            repo,
            event_type,
            payload,
            commit,
            by,
        } => {
            let why = format!(
                "superseded by a dispatch of {event_type} at {}",
                short(commit)
            );
            let event = CiEvent::Dispatch {
                event_type: event_type.clone(),
            };
            let started = Started {
                payload: Some(payload.clone()),
                ..started(repo, commit, event, Some(by.clone()))
            };
            replace(ctx, &started, &dispatch_line(event_type), &why)
        }
        Watched::Opened {
            repo, n, head, by, ..
        } => changed(
            ctx,
            repo,
            *n,
            head,
            CiEvent::Opened { n: *n },
            Some(by.clone()),
        ),
        Watched::Head { repo, n, head, by } => {
            changed(ctx, repo, *n, head, CiEvent::Updated { n: *n }, by.clone())
        }
        Watched::Staged {
            repo, n, commit, ..
        } => merge(ctx, repo, *n, commit),
        Watched::Left {
            repo, n, reason, ..
        } => {
            let why = format!("superseded: change {n} left its merge line: {reason}");
            supersede(ctx, repo, &merge_line(*n), &why, None)
        }
        Watched::Closed { repo, n, .. } => {
            let why = format!("superseded: change {n} closed");
            supersede(ctx, repo, &change_line(*n), &why, None)?;
            keep_merge_outputs(ctx, repo, *n)
        }
        Watched::Merged { repo, n, .. } => {
            let why = format!("superseded: change {n} merged");
            supersede(ctx, repo, &change_line(*n), &why, None)?;
            keep_merge_outputs(ctx, repo, *n)
        }
        _ => Ok(()),
    }
}

fn changed(
    ctx: &ExecCtx,
    repo: &str,
    n: u64,
    head: &str,
    event: CiEvent,
    by: Option<Principal>,
) -> Result<(), Error> {
    let why = format!("superseded by change {n}'s head {}", short(head));
    supersede(ctx, repo, &change_line(n), &why, Some(head))?;
    let started = Started {
        target: change_target(ctx, repo, n)?,
        ..started(repo, head, event, by)
    };
    start(ctx, &started).map(drop)
}

fn change_target(ctx: &QueryCtx, repo: &str, n: u64) -> Result<Option<CiTarget>, Error> {
    let Some(change) = crate::state::CHANGES.get(ctx, &(repo.to_owned(), n))? else {
        return Ok(None);
    };
    let hash = crate::state::repo_hash(&load_repo(ctx, repo)?);
    let head = crate::state::load_ref(ctx, repo, &change.into, hash)?;
    Ok(branch_target(&change.into, head.map(|oid| oid.to_hex())))
}

fn branch_target(reference: &[u8], commit: Option<String>) -> Option<CiTarget> {
    let branch = reference.strip_prefix(b"refs/heads/")?;
    Some(CiTarget {
        branch: String::from_utf8(branch.to_vec()).ok()?,
        commit: commit?,
    })
}

type PinnedForgeInputs = Vec<(String, Vec<CiForgeInput>)>;

fn pinned_forge_inputs(
    ctx: &QueryCtx,
    parsed: &workflow::Workflow,
) -> Result<PinnedForgeInputs, String> {
    let mut pinned = Vec::new();
    for (job, inputs) in &parsed.forge_inputs {
        let mut placed = Vec::new();
        for input in inputs {
            let commit = pinned_commit(ctx, &input.repo, &input.rev).map_err(|refused| {
                format!(
                    "job {job:?}: input {:?} names {} at {}, which forge cannot read: {}",
                    input.path, input.repo, input.rev, refused.message
                )
            })?;
            placed.push(CiForgeInput {
                path: input.path.clone(),
                repo: input.repo.clone(),
                commit,
            });
        }
        pinned.push((job.clone(), placed));
    }
    Ok(pinned)
}

fn pinned_commit(ctx: &QueryCtx, repo: &str, rev: &str) -> Result<String, Error> {
    let hash = crate::state::repo_hash(&load_repo(ctx, repo)?);
    let revision = match crate::state::parse_oid(hash, rev) {
        Ok(oid) => return Ok(oid.to_hex()),
        Err(_) if rev.starts_with("refs/") => Revision::Ref(rev.as_bytes().to_vec()),
        Err(_) => Revision::Ref(format!("refs/heads/{rev}").into_bytes()),
    };
    Ok(crate::state::resolve(ctx, repo, &revision, hash)?.to_hex())
}

fn keep_forge_inputs(ctx: &ExecCtx, run: u64, pinned: PinnedForgeInputs) {
    for (job, inputs) in pinned {
        CI_FORGE_INPUTS.put(ctx, &(run, job), &inputs);
    }
}

fn keep_output_kinds(ctx: &ExecCtx, run: u64, kinds: &BTreeMap<String, String>) {
    for (job, kind) in kinds {
        crate::state::CI_KEEPS_OUTPUTS_AS.put(ctx, &(run, job.clone()), kind);
    }
}

fn keep_outputs_in_files(ctx: &ExecCtx, run: u64, jobs: &std::collections::BTreeSet<String>) {
    for job in jobs {
        crate::state::CI_KEEPS_OUTPUTS_IN_FILES.insert(ctx, &(run, job.clone()));
    }
}

pub(crate) fn trigger(ctx: &ExecCtx, repo: &str, commit: &str) -> Result<(), Error> {
    load_repo(ctx, repo)?;
    let by = Principal::Account(ctx.sender_account()?);
    start(ctx, &started(repo, commit, CiEvent::Manual, Some(by))).map(drop)
}

fn replace(ctx: &ExecCtx, started: &Started, line: &[u8], why: &str) -> Result<(), Error> {
    let on = (started.repo.to_owned(), line.to_vec());
    let previous = CI_LINES.scan(ctx, CI_LINES.prefix_of(&on))?;
    let latest = start(ctx, started)?;
    for (_, _, id) in previous {
        let run = load_run(ctx, id)?;
        match latest.get(&run.workflow) {
            Some(winner) if *winner == id => continue,
            Some(_) => {}
            None if CI_KEEP_STARTED.has(ctx, &id) => {
                let checks = of_run(ctx, id)?;
                let active = !ended_all(&checks) && checks.iter().any(|c| c.started.is_some());
                if active {
                    continue;
                }
            }
            None => {}
        }
        end_on_line(ctx, started.repo, line, id, why, Some(started.commit))?;
    }
    Ok(())
}

fn start(ctx: &ExecCtx, started: &Started) -> Result<BTreeMap<String, u64>, Error> {
    let mut latest = BTreeMap::new();
    let files = match workflows_of(ctx, started) {
        Ok(files) => files,
        Err(refused) => {
            record(
                ctx,
                started,
                WORKFLOWS,
                Named::default(),
                Some(refused.message),
            )?;
            return Ok(latest);
        }
    };
    for (file, text) in files {
        let parsed = match text.and_then(|text| workflow::parse(&text)) {
            Ok(parsed) => parsed,
            Err(error) => {
                record(ctx, started, &file, Named::default(), Some(error))?;
                continue;
            }
        };
        if !parsed.starts_on(&started.event) {
            continue;
        }
        let named = Named::from(&parsed);
        let handed = match &started.payload {
            None => Ok(None),
            Some(payload) => String::from_utf8(payload.clone()).map(Some),
        };
        let Ok(handed) = handed else {
            let why = format!(
                "the dispatch's payload is not UTF-8 text, which {DISPATCH_PAYLOAD} hands its jobs"
            );
            record(ctx, started, &file, named, Some(why))?;
            continue;
        };
        let pinned = match pinned_forge_inputs(ctx, &parsed) {
            Ok(pinned) => pinned,
            Err(why) => {
                record(ctx, started, &file, named, Some(why))?;
                continue;
            }
        };
        if let Some(answering) = answering_run(ctx, started, &file, handed.as_deref(), &pinned)? {
            let why = format!(
                "run {answering} already answers this dispatch at {}",
                short(started.commit)
            );
            if parsed.latest {
                latest.insert(file.clone(), answering);
            }
            stored(ctx, started, &file, named, Some(why))?;
            continue;
        }
        let run = record(ctx, started, &file, named, None)?;
        if parsed.latest {
            latest.insert(file, run.id);
        }
        keep_forge_inputs(ctx, run.id, pinned);
        keep_output_kinds(ctx, run.id, &parsed.kinds);
        keep_outputs_in_files(ctx, run.id, &parsed.in_files);
        for mut job in parsed.jobs {
            if let Some(text) = &handed {
                job.env.retain(|(name, _)| name != DISPATCH_PAYLOAD);
                job.env.push((DISPATCH_PAYLOAD.to_owned(), text.clone()));
            }
            queue(ctx, &run, job, 1)?;
        }
    }
    Ok(latest)
}

fn merge(ctx: &ExecCtx, repo: &str, n: u64, commit: &str) -> Result<(), Error> {
    let why = format!("superseded by change {n}'s squash {}", short(commit));
    supersede(ctx, repo, &merge_line(n), &why, Some(commit))?;
    let forge = own(ctx)?;
    let mut wanted: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for ((_, context), reporter) in
        STATUS_REQUIRED.scan(ctx, STATUS_REQUIRED.prefix_of(&repo.to_owned()))?
    {
        if reporter != forge {
            continue;
        }
        let (file, job) = context.split_once('#').unwrap_or((context.as_str(), ""));
        wanted
            .entry(file.to_owned())
            .or_default()
            .push(job.to_owned());
    }
    if wanted.is_empty() {
        return Ok(());
    }
    let event = CiEvent::Merge { n };
    let started = Started {
        target: change_target(ctx, repo, n)?,
        ..started(repo, commit, event, None)
    };
    let files: BTreeMap<String, Result<String, String>> = match workflow_files(ctx, repo, commit) {
        Ok(files) => files.into_iter().collect(),
        Err(refused) => {
            for (file, jobs) in &wanted {
                unrunnable(ctx, &started, file, jobs, &refused.message)?;
            }
            return Ok(());
        }
    };
    for (file, jobs) in wanted {
        let parsed = match files.get(&file) {
            None => Err(format!("{WORKFLOWS}/{file} is not at this commit")),
            Some(text) => text.clone().and_then(|text| workflow::parse(&text)),
        };
        let parsed = match parsed {
            Ok(parsed) => parsed,
            Err(why) => {
                unrunnable(ctx, &started, &file, &jobs, &why)?;
                continue;
            }
        };
        let missing: Vec<&String> = jobs
            .iter()
            .filter(|job| !parsed.jobs.iter().any(|planned| &planned.id == *job))
            .collect();
        if !missing.is_empty() {
            let names: Vec<&str> = missing.iter().map(|job| job.as_str()).collect();
            let why = format!("{file} has no job {}", names.join(", "));
            unrunnable(ctx, &started, &file, &jobs, &why)?;
            continue;
        }
        let named = Named::from(&parsed);
        let pinned = match pinned_forge_inputs(ctx, &parsed) {
            Ok(pinned) => pinned,
            Err(why) => {
                unrunnable(ctx, &started, &file, &jobs, &why)?;
                continue;
            }
        };
        let run = record(ctx, &started, &file, named, None)?;
        keep_forge_inputs(ctx, run.id, pinned);
        keep_output_kinds(ctx, run.id, &parsed.kinds);
        keep_outputs_in_files(ctx, run.id, &parsed.in_files);
        for job in parsed.only(&jobs) {
            queue(ctx, &run, job, 1)?;
        }
    }
    Ok(())
}

fn unrunnable(
    ctx: &ExecCtx,
    started: &Started,
    file: &str,
    jobs: &[String],
    why: &str,
) -> Result<(), Error> {
    let run = record(ctx, started, file, Named::default(), Some(why.to_owned()))?;
    for job in jobs {
        let report = Report {
            commit: run.commit.clone(),
            context: format!("{file}#{job}"),
            state: CheckState::Errored,
            url: None,
        };
        crate::checks::status(ctx, &own(ctx)?, &run.repo, report)?;
    }
    Ok(())
}

type Files = Vec<(String, Result<String, String>)>;

const UNMERGED: &str = "the change and its target both changed it, and the two do not merge";

fn workflow_files(ctx: &QueryCtx, repo: &str, commit: &str) -> Result<Files, Error> {
    let bounds = load_bounds(ctx)?;
    let reading = crate::reads::reading(ctx, repo, &bounds, bounds.tree_walk)?;
    let folder = workflow_folder(&reading, commit)?;
    folder_files(&reading, folder)
}

fn workflows_of(ctx: &QueryCtx, started: &Started) -> Result<Files, Error> {
    let of_a_change = matches!(
        started.event,
        CiEvent::Opened { .. } | CiEvent::Updated { .. }
    );
    match &started.target {
        Some(target) if of_a_change => {
            change_workflow_files(ctx, started.repo, started.commit, &target.commit)
        }
        _ => workflow_files(ctx, started.repo, started.commit),
    }
}

fn change_workflow_files(
    ctx: &QueryCtx,
    repo: &str,
    head: &str,
    target: &str,
) -> Result<Files, Error> {
    let bounds = load_bounds(ctx)?;
    let reading = crate::reads::reading(ctx, repo, &bounds, bounds.tree_walk)?;
    let ours = workflow_folder(&reading, head)?;
    let theirs = workflow_folder(&reading, target)?;
    if ours == theirs {
        return folder_files(&reading, ours);
    }
    let base = reading.result(gitcore::walk::merge_base(
        &reading.store,
        &reading.oid(head)?,
        &reading.oid(target)?,
        crate::ops::cap(bounds.log_walk),
    ))?;
    let Some(base) = base else {
        return folder_files(&reading, ours);
    };
    let at_base = workflow_folder(&reading, &base.to_hex())?;
    if at_base == ours {
        return folder_files(&reading, theirs);
    }
    if at_base == theirs {
        return folder_files(&reading, ours);
    }
    let (Some(ours), Some(theirs)) = (ours, theirs) else {
        return Err(wrong_state(format!(
            "the change and its target both changed {WORKFLOWS}, and one of them removed it"
        )));
    };
    let merge = reading.result(gitcore::merge::trees(
        &reading.store,
        at_base.as_ref(),
        &ours,
        &theirs,
        crate::ops::cap(bounds.merge_cost),
    ))?;
    merged_files(&reading, &merge)
}

fn workflow_folder(
    reading: &crate::reads::Reading<'_>,
    at: &str,
) -> Result<Option<gitcore::Oid>, Error> {
    let root = reading.tree_id(at)?;
    let found = reading.result(gitcore::walk::tree_at_path(
        &reading.store,
        &root,
        WORKFLOWS.as_bytes(),
    ))?;
    let Some(folder) = found.filter(|entry| entry.mode == gitcore::Mode::Directory) else {
        return Ok(None);
    };
    Ok(Some(folder.id))
}

fn folder_files(
    reading: &crate::reads::Reading<'_>,
    folder: Option<gitcore::Oid>,
) -> Result<Files, Error> {
    let Some(folder) = folder else {
        return Ok(Vec::new());
    };
    let mut files = Vec::new();
    for entry in reading.tree(&folder)?.entries {
        if let Some(name) = workflow_name(entry.mode, &entry.name) {
            files.push((name, blob_text(reading, &entry.id)?));
        }
    }
    Ok(files)
}

fn merged_files(
    reading: &crate::reads::Reading<'_>,
    merge: &gitcore::merge::Merge,
) -> Result<Files, Error> {
    let tree = match merge.objects.get(&merge.tree) {
        Some(object) => reading.result(gitcore::Tree::parse(&object.body, reading.hash))?,
        None => reading.tree(&merge.tree)?,
    };
    let clash = |name: &[u8]| merge.conflicts.iter().any(|conflict| conflict.path == name);
    let mut files = Vec::new();
    for entry in tree.entries {
        let Some(name) = workflow_name(entry.mode, &entry.name) else {
            continue;
        };
        let text = match merge.objects.get(&entry.id) {
            _ if clash(&entry.name) => Err(UNMERGED.to_owned()),
            Some(object) => utf8(object.body.clone()),
            None => blob_text(reading, &entry.id)?,
        };
        files.push((name, text));
    }
    for conflict in &merge.conflicts {
        let name = String::from_utf8_lossy(&conflict.path).into_owned();
        let named = files.iter().any(|(file, _)| *file == name);
        if !named && name.ends_with(".toml") {
            files.push((name, Err(UNMERGED.to_owned())));
        }
    }
    Ok(files)
}

fn workflow_name(mode: gitcore::Mode, name: &[u8]) -> Option<String> {
    let name = String::from_utf8_lossy(name).into_owned();
    let file = matches!(mode, gitcore::Mode::Regular | gitcore::Mode::Executable);
    (file && name.ends_with(".toml")).then_some(name)
}

fn blob_text(
    reading: &crate::reads::Reading<'_>,
    id: &gitcore::Oid,
) -> Result<Result<String, String>, Error> {
    let blob = reading.blob(id, None)?;
    Ok(match blob.content {
        Content::Text => utf8(blob.bytes),
        Content::Oversize => Err(format!(
            "it is {} bytes, more than forge answers whole (its Bounds.blob_bytes)",
            blob.size
        )),
        Content::Binary | Content::Gitlink => Err("it is not text".to_owned()),
    })
}

fn utf8(bytes: Vec<u8>) -> Result<String, String> {
    String::from_utf8(bytes).map_err(|_| "it is not UTF-8".to_owned())
}

#[derive(Default)]
struct Named {
    name: Option<String>,
    notify: Option<String>,
    latest: bool,
}

impl From<&workflow::Workflow> for Named {
    fn from(parsed: &workflow::Workflow) -> Self {
        Self {
            name: parsed.name.clone(),
            notify: parsed.notify.clone(),
            latest: parsed.latest,
        }
    }
}

fn stored(
    ctx: &ExecCtx,
    started: &Started,
    workflow: &str,
    named: Named,
    error: Option<String>,
) -> Result<CiRun, Error> {
    let id = next(ctx, &CI_LAST_RUN)?;
    let run = CiRun {
        id,
        repo: started.repo.to_owned(),
        commit: started.commit.to_owned(),
        workflow: workflow.to_owned(),
        name: named.name,
        event: started.event.clone(),
        by: started.by.clone(),
        height: ctx.env().height,
        error,
        notify: named.notify,
    };
    CI_RUNS.put(ctx, &id, &run);
    if let Some(target) = &started.target {
        CI_TARGETS.put(ctx, &id, target);
    }
    CI_BY_EVENT.insert(ctx, &(run.repo.clone(), abi::encode(&run.event), id));
    if let Some(line) = superseding_line(&run.event) {
        CI_LINES.insert(ctx, &(run.repo.clone(), line, id));
        let keep_started = push_or_dispatch(&run.event) && !named.latest;
        if keep_started {
            CI_KEEP_STARTED.insert(ctx, &id);
        }
    }
    Ok(run)
}

fn record(
    ctx: &ExecCtx,
    started: &Started,
    workflow: &str,
    named: Named,
    error: Option<String>,
) -> Result<CiRun, Error> {
    let run = stored(ctx, started, workflow, named, error)?;
    if let Some(error) = &run.error {
        let report = Report {
            commit: run.commit.clone(),
            context: run.workflow.clone(),
            state: CheckState::Errored,
            url: None,
        };
        crate::checks::status(ctx, &own(ctx)?, &run.repo, report)?;
        let red = Red {
            word: CiState::Errored.word(),
            about: format!("run {}, before it queued a check", run.id),
            summary: error,
            log: None,
            message_id: format!("forge-run-{}", run.id),
            group: format!("run {}", run.id),
        };
        tell_red(ctx, &run, red);
    }
    Ok(run)
}

fn next(ctx: &ExecCtx, counter: &Item<u64>) -> Result<u64, Error> {
    let n = counter
        .get(ctx)?
        .unwrap_or(0)
        .checked_add(1)
        .ok_or_else(|| Error::new(code::EXHAUSTED, "counter exhausted"))?;
    counter.put(ctx, &n);
    Ok(n)
}

fn queue(ctx: &ExecCtx, run: &CiRun, job: CiJob, attempt: u32) -> Result<(), Error> {
    let id = next(ctx, &CI_LAST_CHECK)?;
    let waits = !job.needs.is_empty();
    let check = CiCheck {
        id,
        run: run.id,
        repo: run.repo.clone(),
        commit: run.commit.clone(),
        workflow: run.workflow.clone(),
        attempt,
        job,
        state: match waits {
            true => CiState::Waiting,
            false => CiState::Queued,
        },
        claimant: None,
        reporter: None,
        queued: ctx.env().height,
        started: None,
        finished: None,
        summary: String::new(),
        log: None,
        run_at: None,
    };
    CI_CHECKS.put(ctx, &id, &check);
    CI_BY_COMMIT.insert(ctx, &(check.repo.clone(), check.commit.clone(), id));
    CI_BY_RUN.insert(ctx, &(run.id, id));
    report_status(ctx, &check, None)?;
    match waits {
        true => release(ctx, run.id),
        false => offer(ctx, &check),
    }
}

fn offer(ctx: &ExecCtx, check: &CiCheck) -> Result<(), Error> {
    if !check.job.runners.is_empty() {
        for account in &check.job.runners {
            CI_QUEUED_FOR.insert(ctx, &(*account, check.id));
        }
        return Ok(());
    }
    CI_ASKING.put(ctx, &check.id, &ctx.env().time);
    let scheduler = ctx.env().role(abi::role::SCHEDULER)?.clone();
    let schedule = scheduler_contract::Op::Schedule {
        height: ctx.env().height + 1,
        target: ctx.env().program.clone(),
        payload: abi::encode(&Op::Ask { check: check.id }),
    };
    ctx.emit(scheduler, &schedule, Reply::Wanted);
    Ok(())
}

pub(crate) async fn ask(awaiting: &Ctx, id: u64) -> Result<(), Error> {
    let ctx: &ExecCtx = awaiting;
    let own_program = ctx.env().program.clone();
    let scheduled = matches!(ctx.env().cause, Cause::Scheduled { .. });
    let by_self = ctx.env().sending_program()? == own_program;
    let in_its_own_scheduled_run = scheduled && by_self;
    if !in_its_own_scheduled_run {
        return Err(unauthorized(
            "a check asks compute in forge's own scheduled run",
        ));
    }
    let Some(queued_at) = CI_ASKING.get(ctx, &id)? else {
        return Ok(());
    };
    CI_ASKING.remove(ctx, &id);
    let mut check = load(ctx, id)?;
    if check.state != CiState::Queued {
        return Ok(());
    }
    let block_ms = ctx.env().time.saturating_sub(queued_at);
    let asked = alive_every(block_ms).and_then(|every| compute_run(ctx, &check, every));
    let run = match asked {
        Ok(run) => run,
        Err(why) => return finish(ctx, check, Ending::errored(why)),
    };
    check.state = CiState::Running;
    check.started = Some(ctx.env().height);
    CI_CHECKS.put(ctx, &id, &check);
    report_status(ctx, &check, None)?;
    let ran = awaiting.call_raw(compute::PROGRAM, abi::encode(&run)).await;
    let Err(refused) = ran else {
        return Ok(());
    };
    let row = load(ctx, id)?;
    if row.state != CiState::Running {
        return Ok(());
    }
    let why = format!("its compute run ended unheard: {}", refused.message);
    finish(ctx, row, Ending::errored(why))
}

fn alive_every(block_ms: u64) -> Result<u64, String> {
    let wait = compute::DEFAULT_WAIT;
    let lasts = wait.saturating_mul(block_ms);
    if lasts < 2000 {
        return Err(format!(
            "a run's wait lasts {lasts} ms ({wait} blocks of {block_ms} ms), under the 2 s two whole-second beats need"
        ));
    }
    Ok(lasts / 2 / 1000)
}

fn compute_run(ctx: &ExecCtx, check: &CiCheck, every: u64) -> Result<compute::Op, String> {
    let mut inputs = vec![checkout(ctx, check)?];
    inputs.extend(placed_forge_inputs(ctx, check)?);
    let needed = needed(ctx, check.id)?;
    let run = load_run(ctx, check.run).map_err(|refused| refused.message)?;
    let cache = cache_line(ctx, check, &run).map_err(|refused| refused.message)?;
    let job = (check.run, check.job.id.clone());
    let in_files = crate::state::CI_KEEPS_OUTPUTS_IN_FILES.has(ctx, &job);
    let kept_as = crate::state::CI_KEEPS_OUTPUTS_AS
        .get(ctx, &job)
        .map_err(|refused| refused.message)?;
    let mut body = run_body(
        check,
        inputs,
        needed,
        cache,
        compute_keep(in_files, kept_as),
    );
    let every_change_behind_waits_on_it = matches!(run.event, CiEvent::Merge { .. });
    body["ahead"] = json!(every_change_behind_waits_on_it);
    let body = serde_json::to_vec(&body).map_err(|error| error.to_string())?;
    let labels = check
        .job
        .runs_on
        .iter()
        .filter(|label| label.as_str() != LABEL_OF_THE_OLD_RUNNER)
        .cloned()
        .collect();
    Ok(compute::Op::Run {
        body,
        want: compute::Want { labels },
        every: every.saturating_mul(1000),
        keep: kept_at(ctx, check),
        deliver: heard_as(check.id),
        wait: None,
        unclaimed: None,
    })
}

pub(crate) fn heard_as(check: u64) -> Vec<u8> {
    [vec![HEARD_TAG], check.to_le_bytes().to_vec()].concat()
}

fn checkout(ctx: &ExecCtx, check: &CiCheck) -> Result<Value, String> {
    let target = CI_TARGETS
        .get(ctx, &check.run)
        .map_err(|refused| refused.message)?;
    let mut forge = json!({"repo": check.repo, "commit": check.commit, "depth": 1});
    if let Some(target) = target {
        let (ahead, behind) = commits_apart(ctx, &check.repo, &check.commit, &target.commit)?;
        forge["depth"] = json!(ahead.saturating_add(1));
        forge["target"] = json!({
            "branch": target.branch,
            "commit": target.commit,
            "depth": behind.saturating_add(1),
        });
    }
    Ok(json!({"path": check.repo, "forge": forge}))
}

fn commits_apart(
    ctx: &ExecCtx,
    repo: &str,
    commit: &str,
    target: &str,
) -> Result<(u64, u64), String> {
    let bounds = load_bounds(ctx).map_err(|refused| refused.message)?;
    let compared = crate::reads::comparison(
        ctx,
        ctx.env().height,
        &bounds,
        repo,
        &Revision::Oid(commit.to_owned()),
        &Revision::Oid(target.to_owned()),
    );
    let Ok(crate::Reply::Compare { comparison, .. }) = compared else {
        return Ok((0, 0));
    };
    match comparison.base {
        Some(_) => Ok((comparison.ahead, comparison.behind)),
        None => Ok((0, 0)),
    }
}

fn placed_forge_inputs(ctx: &ExecCtx, check: &CiCheck) -> Result<Vec<Value>, String> {
    let pinned = CI_FORGE_INPUTS
        .get(ctx, &(check.run, check.job.id.clone()))
        .map_err(|refused| refused.message)?;
    let placed = pinned.unwrap_or_default().into_iter().map(|input| {
        json!({
            "path": input.path,
            "forge": {"repo": input.repo, "commit": input.commit, "depth": 1},
        })
    });
    Ok(placed.collect())
}

fn run_body(
    check: &CiCheck,
    mut inputs: Vec<Value>,
    needed: Vec<Value>,
    cache: Value,
    keep: Value,
) -> Value {
    for input in &check.job.inputs {
        inputs.push(json!({"path": input.path, "files": {"path": input.files}}));
    }
    inputs.extend(needed);
    let mut env = serde_json::Map::new();
    for (name, value) in &check.job.env {
        env.insert(name.clone(), Value::from(value.as_str()));
    }
    let toolchain = (!check.job.image.is_empty()).then_some(check.job.image.as_str());
    json!({
        "toolchain": toolchain,
        "command": ["sh", "-c", script(&check.repo, &check.job.steps)],
        "env": env,
        "inputs": inputs,
        "keep": keep,
        "label": label(check),
        "cache": cache,
    })
}

fn compute_keep(in_files: bool, kept_as: Option<String>) -> Value {
    match (in_files, kept_as) {
        (true, _) => json!({"outputs": "files"}),
        (false, Some(kind)) => json!({"outputs": "blobs", "kind": kind}),
        (false, None) => json!({"outputs": "blobs"}),
    }
}

fn cache_line(ctx: &ExecCtx, check: &CiCheck, run: &CiRun) -> Result<Value, Error> {
    let repo = load_repo(ctx, &check.repo)?;
    let line = |branch: &[u8], writes: bool| {
        let branch = String::from_utf8_lossy(branch).into_owned();
        json!({"line": format!("{} {branch}", job_name(check)), "writes": writes})
    };
    let target = match &run.event {
        CiEvent::Merge { n } | CiEvent::Opened { n } | CiEvent::Updated { n } => {
            crate::state::CHANGES
                .get(ctx, &(check.repo.clone(), *n))?
                .map(|change| change.into.clone())
        }
        _ => None,
    };
    if let (CiEvent::Merge { .. }, Some(into)) = (&run.event, &target) {
        let protected = crate::state::protected(ctx, &check.repo, &repo, into);
        return Ok(line(into, protected));
    }
    let mut branches = vec![repo.settings.head.clone()];
    let rows = PROTECTED.scan(ctx, PROTECTED.prefix_of(&check.repo))?;
    branches.extend(rows.into_iter().map(|(_, branch)| branch));
    for branch in &branches {
        if holds(ctx, &check.repo, &check.commit, branch) {
            return Ok(line(branch, true));
        }
    }
    let read = target.unwrap_or(repo.settings.head);
    Ok(line(&read, false))
}

fn holds(ctx: &ExecCtx, repo: &str, commit: &str, branch: &[u8]) -> bool {
    let Ok(bounds) = load_bounds(ctx) else {
        return false;
    };
    let compared = crate::reads::comparison(
        ctx,
        ctx.env().height,
        &bounds,
        repo,
        &Revision::Oid(commit.to_owned()),
        &Revision::Ref(branch.to_vec()),
    );
    matches!(compared, Ok(crate::Reply::Compare { comparison, .. }) if comparison.ahead == 0)
}

fn label(check: &CiCheck) -> String {
    format!("check {} {}", check.id, job_name(check))
}

fn job_name(check: &CiCheck) -> String {
    let workflow = check.workflow.trim_end_matches(".toml");
    format!("{}/{workflow}/{}", check.repo, check.job.id)
}

fn script(repo: &str, steps: &[String]) -> String {
    let work = format!("\"$WORK\"/{}", quoted(repo));
    let mut script = format!("set -e\nexport NEEDS=\"$WORK/needs\"\ncd {work}\n");
    for step in steps {
        let shown = quoted(&format!("$ {step}"));
        script.push_str(&format!("printf '%s\\n' {shown}\n{step}\n"));
    }
    script
}

fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

fn kept_at(ctx: &QueryCtx, check: &CiCheck) -> String {
    let workflow = check.workflow.trim_end_matches(".toml");
    format!(
        "/home/{}/checks/{}/{}/{workflow}/{}-{}",
        ctx.env().program,
        check.repo,
        check.commit,
        check.job.id,
        check.attempt
    )
}

fn needed(ctx: &QueryCtx, id: u64) -> Result<Vec<Value>, String> {
    let met = CI_MET
        .get(ctx, &id)
        .map_err(|refused| refused.message)?
        .unwrap_or_default();
    let mut inputs = Vec::new();
    for need in met {
        let Some(check) = need.check else {
            return Err(format!("needs `{}`, which no passed check met", need.job));
        };
        let met_by = CI_CHECKS
            .get(ctx, &check)
            .map_err(|refused| refused.message)?;
        let kept_in_files = met_by.is_some_and(|met_by| {
            crate::state::CI_KEEPS_OUTPUTS_IN_FILES.has(ctx, &(met_by.run, met_by.job.id))
        });
        if kept_in_files {
            return Err(format!(
                "needs `{}`, which keeps its outputs in files, not as the blobs a need places",
                need.job
            ));
        }
        let files = CI_OUTPUTS
            .get(ctx, &check)
            .map_err(|refused| refused.message)?
            .map(|outputs| outputs.files)
            .unwrap_or_default();
        for file in files {
            let path = placed(&need.job, &file.path)?;
            inputs.push(json!({"path": path, "blob": blob_value(&file.blob)}));
        }
    }
    Ok(inputs)
}

fn placed(job: &str, path: &str) -> Result<String, String> {
    let plain = |part: &str| !part.is_empty() && part != "." && part != "..";
    let job_is_plain = plain(job) && !job.contains('/');
    let path_is_plain = path.split('/').all(plain);
    match job_is_plain && path_is_plain {
        true => Ok(format!("needs/{job}/{path}")),
        false => Err(format!(
            "check output {path:?} of `{job}` would land outside needs/{job}"
        )),
    }
}

fn blob_value(blob: &BlobId) -> Value {
    match blob {
        BlobId::Sha256(digest) => json!({"sha256": abi::hex(digest)}),
        BlobId::Sha1(digest) => json!({"sha1": abi::hex(digest)}),
    }
}

fn blob_of(hex: &str) -> Option<BlobId> {
    let is_sha256_hex = hex.len() == 64 && hex.bytes().all(|byte| byte.is_ascii_hexdigit());
    if !is_sha256_hex {
        return None;
    }
    let mut digest = [0; 32];
    for (byte, pair) in digest.iter_mut().zip(hex.as_bytes().chunks(2)) {
        *byte = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(BlobId::Sha256(digest))
}

pub(crate) fn heard_event(ctx: &ExecCtx, id: u64, event: compute::Event) -> Result<(), Error> {
    ctx.sent_by(compute::PROGRAM)?;
    let (name, data) = said(&event.data);
    let mut check = load(ctx, id)?;
    if check.state != CiState::Running {
        let terminal = matches!(name.as_str(), "ended" | "refused");
        if !terminal {
            cancel(ctx, event.id);
        }
        return Ok(());
    }
    let known = CI_COMPUTE_RUNS.get(ctx, &id)?;
    if known.is_some_and(|run| run != event.id) {
        cancel(ctx, event.id);
        return Ok(());
    }
    if known.is_none() {
        CI_COMPUTE_RUNS.put(ctx, &id, &event.id);
        let run = event.id.to_string();
        check.run_at = ducklink::path(compute::PROGRAM, &["run", run.as_str()]);
        CI_CHECKS.put(ctx, &id, &check);
    }
    match name.as_str() {
        "ended" => {
            let ending = ended(ctx, &check, &data)?;
            finish(ctx, check, ending)
        }
        "refused" => {
            let why = data["error"].as_str().unwrap_or("its run was refused");
            finish(ctx, check, Ending::errored(why.to_owned()))
        }
        _ => Ok(()),
    }
}

fn said(raw: &[u8]) -> (String, Value) {
    let text = String::from_utf8_lossy(raw);
    let name = text
        .lines()
        .find_map(|line| line.strip_prefix("event:"))
        .map(|name| name.trim().to_owned())
        .unwrap_or_default();
    let data = text
        .lines()
        .find_map(data_field)
        .and_then(|data| serde_json::from_str(data).ok())
        .unwrap_or(Value::Null);
    (name, data)
}

fn data_field(line: &str) -> Option<&str> {
    let value = line.strip_prefix("data:")?;
    Some(value.strip_prefix(' ').unwrap_or(value))
}

fn ended(ctx: &ExecCtx, check: &CiCheck, data: &Value) -> Result<Ending, Error> {
    let mut state = match data["outcome"].as_str() {
        Some("passed") => CiState::Passed,
        Some("failed") => CiState::Failed,
        _ => CiState::Errored,
    };
    let mut summary = data["line"].as_str().unwrap_or_default().to_owned();
    let log = (!data["kept"].is_null()).then(|| format!("{}/log", kept_at(ctx, check)));
    let unkept_pass = log.is_none() && state == CiState::Passed;
    if unkept_pass {
        state = CiState::Errored;
        summary.push_str("; its log and outputs were not kept");
    }
    let outputs = data["outputs"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let recorded = match outputs.is_empty() {
        true => Ok(()),
        false => record_outputs(ctx, check, outputs),
    };
    if let Err(why) = recorded {
        summary.push_str(&format!("; the outputs were not recorded: {why}"));
        if state == CiState::Passed {
            state = CiState::Errored;
        }
    }
    Ok(Ending {
        state,
        summary,
        log,
        reporter: own(ctx)?,
        superseding_commit: None,
    })
}

fn record_outputs(ctx: &ExecCtx, check: &CiCheck, outputs: &[Value]) -> Result<(), String> {
    let mut files = Vec::new();
    for output in outputs {
        let path = output["path"].as_str();
        let id = output["blob"]["sha256"].as_str().and_then(blob_of);
        let (Some(path), Some(blob), Some(size)) = (path, id, output["size"].as_u64()) else {
            return Err(format!("the run answered {output} for an output"));
        };
        files.push(CiOutput {
            path: path.to_owned(),
            blob,
            size,
        });
    }
    let by = own(ctx).map_err(|refused| refused.message)?;
    hold_outputs(ctx, check, by, files).map_err(|refused| refused.message)
}

fn hold_outputs(
    ctx: &ExecCtx,
    check: &CiCheck,
    by: Principal,
    files: Vec<CiOutput>,
) -> Result<(), Error> {
    let run = load_run(ctx, check.run)?;
    if let Some(lane) = holding_lane(ctx, &run)? {
        for output in &files {
            ctx.blob_hold_on(
                output.blob,
                output_line(run.id, &check.job.id, &output.path),
            )?;
        }
        CI_HOLDING.insert(ctx, &(lane, run.id));
    }
    CI_OUTPUTS.put(ctx, &check.id, &CiOutputs { by, files });
    Ok(())
}

fn hold_met(ctx: &ExecCtx, check: &CiCheck, met: &[CiNeed]) -> Result<(), Error> {
    let run = load_run(ctx, check.run)?;
    let Some(lane) = holding_lane(ctx, &run)? else {
        return Ok(());
    };
    let mut held = false;
    for need in met.iter().filter(|need| need.job.contains('#')) {
        let Some(id) = need.check else {
            continue;
        };
        let files = CI_OUTPUTS
            .get(ctx, &id)?
            .map(|outputs| outputs.files)
            .unwrap_or_default();
        for file in files {
            ctx.blob_hold_on(file.blob, output_line(run.id, &need.job, &file.path))?;
            held = true;
        }
    }
    if held {
        CI_HOLDING.insert(ctx, &(lane, run.id));
    }
    Ok(())
}

fn cancel(ctx: &ExecCtx, run: u64) {
    ctx.emit(
        compute::PROGRAM,
        &compute::Op::Cancel { id: run },
        Reply::Wanted,
    );
}

struct Ending {
    state: CiState,
    summary: String,
    log: Option<String>,
    reporter: Principal,
    superseding_commit: Option<String>,
}

impl Ending {
    fn errored(summary: String) -> Ending {
        Ending {
            state: CiState::Errored,
            summary,
            log: None,
            reporter: Principal::Root,
            superseding_commit: None,
        }
    }
}

fn finish(ctx: &ExecCtx, mut check: CiCheck, ending: Ending) -> Result<(), Error> {
    let reporter = match ending.reporter {
        Principal::Root => own(ctx)?,
        reporter => reporter,
    };
    check.state = ending.state;
    check.reporter = Some(reporter);
    check.finished = Some(ctx.env().height);
    check.summary = ending.summary;
    check.log = ending.log;
    let_go(ctx, &check);
    CI_CHECKS.put(ctx, &check.id, &check);
    report_status(ctx, &check, ending.superseding_commit)?;
    if check.state == CiState::Passed {
        bring_back_skipped(ctx, &check)?;
    }
    release(ctx, check.run)?;
    if passed_all(&of_run(ctx, check.run)?) {
        overtake(ctx, &load_run(ctx, check.run)?)?;
    }
    if matches!(check.state, CiState::Failed | CiState::Errored) {
        let run = load_run(ctx, check.run)?;
        let red = Red {
            word: check.state.word(),
            about: format!(
                "check {} (job {}, attempt {})",
                check.id, check.job.id, check.attempt
            ),
            summary: &check.summary,
            log: check.log.as_deref(),
            message_id: format!("forge-check-{}", check.id),
            group: format!("check {}", check.id),
        };
        tell_red(ctx, &run, red);
    }
    Ok(())
}

fn let_go(ctx: &ExecCtx, check: &CiCheck) {
    for account in &check.job.runners {
        CI_QUEUED_FOR.remove(ctx, &(*account, check.id));
    }
    CI_ASKING.remove(ctx, &check.id);
    if let Ok(Some(run)) = CI_COMPUTE_RUNS.get(ctx, &check.id) {
        CI_COMPUTE_RUNS.remove(ctx, &check.id);
        let still_running = !matches!(
            check.state,
            CiState::Passed | CiState::Failed | CiState::Errored
        );
        if still_running {
            cancel(ctx, run);
        }
    }
}

fn report_status(
    ctx: &ExecCtx,
    check: &CiCheck,
    superseding_commit: Option<String>,
) -> Result<(), Error> {
    let superseded = check.state == CiState::Superseded;
    let by_its_own_commit = superseding_commit.as_deref() == Some(check.commit.as_str());
    let newer_run_owns_the_status = superseded && by_its_own_commit;
    if newer_run_owns_the_status {
        return Ok(());
    }
    let state = match check.state {
        CiState::Queued | CiState::Running | CiState::Waiting => CheckState::Pending,
        CiState::Passed => CheckState::Passed,
        CiState::Failed => CheckState::Failed,
        CiState::Superseded => CheckState::Superseded {
            by: superseding_commit,
        },
        CiState::Errored | CiState::Skipped => CheckState::Errored,
    };
    let report = Report {
        commit: check.commit.clone(),
        context: format!("{}#{}", check.workflow, check.job.id),
        state,
        url: check.log.clone(),
    };
    crate::checks::status(ctx, &own(ctx)?, &check.repo, report)
}

fn release(ctx: &ExecCtx, run: u64) -> Result<(), Error> {
    loop {
        let checks = of_run(ctx, run)?;
        let mut moved = false;
        for waiting in checks
            .iter()
            .filter(|check| check.state == CiState::Waiting)
        {
            let mut check = waiting.clone();
            let elsewhere = elsewhere_of(ctx, &check)?;
            match settled(&checks, &elsewhere, &check.job.needs) {
                Settled::Waiting => continue,
                Settled::Passed(met) => {
                    check.state = CiState::Queued;
                    CI_CHECKS.put(ctx, &check.id, &check);
                    CI_MET.put(ctx, &check.id, &met);
                    hold_met(ctx, &check, &met)?;
                    offer(ctx, &check)?;
                }
                Settled::Blocked(why) => {
                    check.state = CiState::Skipped;
                    check.finished = Some(ctx.env().height);
                    check.summary = why;
                    CI_CHECKS.put(ctx, &check.id, &check);
                    report_status(ctx, &check, None)?;
                }
            }
            moved = true;
        }
        if !moved {
            return keep_newest_passed_outputs(ctx, run, &checks);
        }
    }
}

fn ended_all(checks: &[CiCheck]) -> bool {
    checks.iter().all(|check| !check.state.going())
}

fn passed_all(checks: &[CiCheck]) -> bool {
    !checks.is_empty()
        && checks.iter().all(|check| {
            let retried = checks
                .iter()
                .any(|other| other.job.id == check.job.id && other.attempt > check.attempt);
            retried || check.state == CiState::Passed
        })
}

fn elsewhere_of(ctx: &QueryCtx, check: &CiCheck) -> Result<Vec<CiCheck>, Error> {
    let needs_another_run = check.job.needs.iter().any(|need| need.contains('#'));
    if !needs_another_run {
        return Ok(Vec::new());
    }
    let commit = (check.repo.clone(), check.commit.clone());
    let mut checks = Vec::new();
    for (_, _, id) in CI_BY_COMMIT.scan(ctx, CI_BY_COMMIT.prefix_of(&commit))? {
        let other = load(ctx, id)?;
        if other.run != check.run && still_kept(ctx, &other)? {
            checks.push(other);
        }
    }
    Ok(checks)
}

fn still_kept(ctx: &QueryCtx, check: &CiCheck) -> Result<bool, Error> {
    let kept_nothing = CI_OUTPUTS
        .get(ctx, &check.id)?
        .is_none_or(|outputs| outputs.files.is_empty());
    if kept_nothing {
        return Ok(true);
    }
    let run = load_run(ctx, check.run)?;
    let Some(lane) = holding_lane(ctx, &run)? else {
        return Ok(false);
    };
    Ok(CI_HOLDING.has(ctx, &(lane, run.id)))
}

fn keep_newest_passed_outputs(ctx: &ExecCtx, run: u64, checks: &[CiCheck]) -> Result<(), Error> {
    if !ended_all(checks) {
        return Ok(());
    }
    let row = load_run(ctx, run)?;
    match holding_lane(ctx, &row)? {
        Some(lane) => keep_newest_passed_on(ctx, lane, run, checks),
        None => Ok(()),
    }
}

fn keep_newest_passed_on(
    ctx: &ExecCtx,
    lane: Vec<u8>,
    run: u64,
    checks: &[CiCheck],
) -> Result<(), Error> {
    let mut ended_runs = vec![(run, passed_all(checks))];
    for (_, holding) in CI_HOLDING.scan(ctx, CI_HOLDING.prefix_of(&lane))? {
        if holding == run {
            continue;
        }
        let holding_checks = of_run(ctx, holding)?;
        if ended_all(&holding_checks) {
            ended_runs.push((holding, passed_all(&holding_checks)));
        }
    }
    let newest_passed = ended_runs
        .iter()
        .filter(|(_, passed)| *passed)
        .map(|(id, _)| *id)
        .max();
    let Some(newest_passed) = newest_passed else {
        return Ok(());
    };
    for (ended_run, _) in ended_runs {
        if ended_run >= newest_passed {
            continue;
        }
        ctx.blob_release_lines(lines_of_run(ended_run));
        CI_HOLDING.remove(ctx, &(lane.clone(), ended_run));
    }
    Ok(())
}

fn lane(run: &CiRun) -> Vec<u8> {
    abi::encode(&(run.repo.as_str(), run.workflow.as_str(), &run.event))
}

fn holding_lane(ctx: &QueryCtx, run: &CiRun) -> Result<Option<Vec<u8>>, Error> {
    let CiEvent::Merge { n } = &run.event else {
        return Ok(Some(lane(run)));
    };
    let Some(change) = crate::state::CHANGES.get(ctx, &(run.repo.clone(), *n))? else {
        return Ok(None);
    };
    let landed = change.merge_oid.as_deref() == Some(run.commit.as_str());
    Ok(match change.state {
        ChangeState::Open => Some(lane(run)),
        ChangeState::Merged if landed => Some(branch_lane(run, &change.into)),
        ChangeState::Merged | ChangeState::Closed => None,
    })
}

fn keep_merge_outputs(ctx: &ExecCtx, repo: &str, n: u64) -> Result<(), Error> {
    let event = (repo.to_owned(), abi::encode(&CiEvent::Merge { n }));
    for (_, _, id) in CI_BY_EVENT.scan(ctx, CI_BY_EVENT.prefix_of(&event))? {
        let run = load_run(ctx, id)?;
        let held = (lane(&run), id);
        if !CI_HOLDING.has(ctx, &held) {
            continue;
        }
        CI_HOLDING.remove(ctx, &held);
        let Some(kept) = holding_lane(ctx, &run)? else {
            ctx.blob_release_lines(lines_of_run(id));
            continue;
        };
        CI_HOLDING.insert(ctx, &(kept, id));
        keep_newest_passed_outputs(ctx, id, &of_run(ctx, id)?)?;
    }
    Ok(())
}

fn branch_lane(run: &CiRun, into: &[u8]) -> Vec<u8> {
    let pushed = CiEvent::Push {
        reference: into.to_vec(),
    };
    abi::encode(&(run.repo.as_str(), run.workflow.as_str(), &pushed))
}

fn lines_of_run(run: u64) -> Vec<u8> {
    [RUN_OUTPUT_LINE, &run.to_be_bytes()].concat()
}

fn output_line(run: u64, job: &str, path: &str) -> Vec<u8> {
    [lines_of_run(run), abi::encode(&(job, path))].concat()
}

fn of_run(ctx: &QueryCtx, run: u64) -> Result<Vec<CiCheck>, Error> {
    let mut checks = Vec::new();
    for (_, id) in CI_BY_RUN.scan(ctx, CI_BY_RUN.prefix_of(&run))? {
        checks.push(load(ctx, id)?);
    }
    Ok(checks)
}

enum Settled {
    Waiting,
    Passed(Vec<CiNeed>),
    Blocked(String),
}

fn settled(checks: &[CiCheck], elsewhere: &[CiCheck], needs: &[String]) -> Settled {
    let mut met = Vec::new();
    let mut waiting = false;
    for need in needs {
        if let Some((workflow, job)) = need.split_once('#') {
            let passed = elsewhere
                .iter()
                .filter(|check| check.workflow == workflow && check.job.id == job)
                .filter(|check| check.state == CiState::Passed)
                .max_by_key(|check| check.id);
            let Some(check) = passed else {
                return Settled::Blocked(format!(
                    "needs `{need}`, which no other run of this commit passed and still keeps"
                ));
            };
            met.push(CiNeed {
                job: need.clone(),
                check: Some(check.id),
            });
            continue;
        }
        let newest = checks
            .iter()
            .filter(|check| &check.job.id == need)
            .max_by_key(|check| check.attempt);
        let Some(check) = newest else {
            waiting = true;
            continue;
        };
        if check.state == CiState::Passed {
            met.push(CiNeed {
                job: need.clone(),
                check: Some(check.id),
            });
            continue;
        }
        if !check.state.going() {
            return Settled::Blocked(format!(
                "needs `{need}`, whose check {} ended {}",
                check.id,
                check.state.word()
            ));
        }
        waiting = true;
    }
    match waiting {
        true => Settled::Waiting,
        false => Settled::Passed(met),
    }
}

fn named_runner(check: &CiCheck, account: u64) -> Result<(), Error> {
    if check.job.runners.is_empty() {
        return Err(unauthorized(format!(
            "check {}'s job names no runners: forge runs it as a compute run",
            check.id
        )));
    }
    if !check.job.runners.contains(&account) {
        return Err(unauthorized(format!(
            "check {}'s job names its runners in its workflow, and this account is not one",
            check.id
        )));
    }
    Ok(())
}

pub(crate) fn claim(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    let account = ctx.sender_account()?;
    let mut check = load(ctx, id)?;
    named_runner(&check, account)?;
    if check.state != CiState::Queued {
        return Err(wrong_state(format!(
            "check {id} is {}, not queued: read the check again and claim a queued check",
            check.state.word()
        )));
    }
    check.state = CiState::Running;
    check.claimant = Some(account);
    check.started = Some(ctx.env().height);
    for runner in &check.job.runners {
        CI_QUEUED_FOR.remove(ctx, &(*runner, id));
    }
    CI_CHECKS.put(ctx, &id, &check);
    report_status(ctx, &check, None)
}

pub(crate) fn report(
    ctx: &ExecCtx,
    id: u64,
    state: CiState,
    summary: String,
    log: Option<String>,
) -> Result<(), Error> {
    let account = ctx.sender_account()?;
    let check = load(ctx, id)?;
    named_runner(&check, account)?;
    if state.going() {
        return Err(invalid(
            "a report says how a check ended: passed, failed, errored or superseded",
        ));
    }
    let moot = matches!(state, CiState::Errored | CiState::Superseded);
    let unclaimed = check.state == CiState::Queued && moot;
    let reportable = check.state == CiState::Running || unclaimed;
    if !reportable {
        return Err(wrong_state(format!(
            "check {id} is {}, not running: read the check again and report only its current running attempt",
            check.state.word()
        )));
    }
    let claimed_by_another = check.state == CiState::Running && check.claimant != Some(account);
    if claimed_by_another {
        return Err(unauthorized(format!(
            "only the account that claimed check {id} reports how it ended"
        )));
    }
    let ending = Ending {
        state,
        summary,
        log,
        reporter: Principal::Account(account),
        superseding_commit: None,
    };
    finish(ctx, check, ending)
}

pub(crate) fn outputs(ctx: &ExecCtx, id: u64, files: Vec<CiOutput>) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    let check = load(ctx, id)?;
    if check.state != CiState::Running {
        return Err(wrong_state(format!(
            "check {id} is {}, not running: read the check again and report only its current running attempt",
            check.state.word()
        )));
    }
    if check.claimant != Some(by) {
        return Err(unauthorized(format!(
            "only the account that claimed check {id} records its outputs"
        )));
    }
    hold_outputs(ctx, &check, Principal::Account(by), files)
}

fn retired(ctx: &QueryCtx, run: &CiRun) -> Result<bool, Error> {
    if !push_or_dispatch(&run.event) {
        return Ok(false);
    }
    let Some(line) = superseding_line(&run.event) else {
        return Ok(false);
    };
    let on = (run.repo.clone(), line);
    for (_, _, id) in CI_LINES.scan(ctx, CI_LINES.prefix_of(&on))? {
        if id == run.id {
            return Ok(false);
        }
        let latest = id > run.id && !CI_KEEP_STARTED.has(ctx, &id);
        if latest {
            let successor = load_run(ctx, id)?;
            let replaces = successor.workflow == run.workflow && successor.error.is_none();
            if replaces {
                return Ok(true);
            }
        }
    }
    let files = workflow_files(ctx, &run.repo, &run.commit)?;
    let file = files.into_iter().find(|(file, _)| *file == run.workflow);
    Ok(file.is_some_and(|(_, text)| {
        text.and_then(|text| workflow::parse(&text))
            .is_ok_and(|workflow| workflow.latest)
    }))
}

pub(crate) fn rerun(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    ctx.sender_account()?;
    let check = load(ctx, id)?;
    if matches!(check.state, CiState::Queued | CiState::Waiting) {
        return Err(wrong_state(format!(
            "check {id} is still {}: wait for it to end before rerunning it",
            check.state.word()
        )));
    }
    let run = load_run(ctx, check.run)?;
    if retired(ctx, &run)? {
        return Err(wrong_state(format!(
            "run {} was superseded: rerun the current workflow instead",
            run.id
        )));
    }
    let left = target_jobs(ctx, &run)?.filter(|(_, jobs)| !jobs.contains(&check.job.id));
    if let Some((target, _)) = left {
        return Err(wrong_state(left_job(&run, &target, &check.job.id)));
    }
    let checks = of_run(ctx, check.run)?;
    queue_again(ctx, &run, &checks, &check)
}

fn queue_again(
    ctx: &ExecCtx,
    run: &CiRun,
    checks: &[CiCheck],
    check: &CiCheck,
) -> Result<(), Error> {
    let newest_attempt_of_job = checks
        .iter()
        .filter(|other| other.job.id == check.job.id)
        .map(|other| other.attempt)
        .fold(check.attempt, u32::max);
    let attempt = newest_attempt_of_job
        .checked_add(1)
        .ok_or_else(|| Error::new(code::EXHAUSTED, "attempts exhausted"))?;
    let superseded = checks
        .iter()
        .filter(|other| other.job.id == check.job.id)
        .filter(|other| other.state == CiState::Running);
    for running in superseded {
        let ending = Ending {
            state: CiState::Superseded,
            summary: format!("superseded by attempt {attempt}"),
            log: running.log.clone(),
            reporter: Principal::Root,
            superseding_commit: Some(running.commit.clone()),
        };
        finish(ctx, running.clone(), ending)?;
    }
    queue(ctx, run, check.job.clone(), attempt)
}

fn bring_back_skipped(ctx: &ExecCtx, passed: &CiCheck) -> Result<(), Error> {
    let checks = of_run(ctx, passed.run)?;
    let newest = |check: &CiCheck| {
        checks
            .iter()
            .all(|other| other.job.id != check.job.id || other.attempt <= check.attempt)
    };
    let skipped: Vec<&CiCheck> = checks
        .iter()
        .filter(|check| check.state == CiState::Skipped)
        .filter(|check| newest(check) && check.job.needs.contains(&passed.job.id))
        .collect();
    if skipped.is_empty() {
        return Ok(());
    }
    let run = load_run(ctx, passed.run)?;
    for check in skipped {
        queue_again(ctx, &run, &checks, check)?;
    }
    Ok(())
}

fn supersede(
    ctx: &ExecCtx,
    repo: &str,
    line: &[u8],
    why: &str,
    superseding_commit: Option<&str>,
) -> Result<(), Error> {
    let on = (repo.to_owned(), line.to_vec());
    for (_, _, run) in CI_LINES.scan(ctx, CI_LINES.prefix_of(&on))? {
        end_on_line(ctx, repo, line, run, why, superseding_commit)?;
    }
    Ok(())
}

fn end_on_line(
    ctx: &ExecCtx,
    repo: &str,
    line: &[u8],
    run: u64,
    why: &str,
    superseding_commit: Option<&str>,
) -> Result<(), Error> {
    for check in of_run(ctx, run)? {
        if check.state.going() {
            end_superseded(ctx, check, why, superseding_commit)?;
        }
    }
    keep_newest_passed_outputs(ctx, run, &of_run(ctx, run)?)?;
    CI_LINES.remove(ctx, &(repo.to_owned(), line.to_vec(), run));
    CI_KEEP_STARTED.remove(ctx, &run);
    Ok(())
}

fn end_superseded(
    ctx: &ExecCtx,
    mut check: CiCheck,
    why: &str,
    superseding_commit: Option<&str>,
) -> Result<(), Error> {
    check.state = CiState::Superseded;
    check.finished = Some(ctx.env().height);
    check.summary = why.to_owned();
    check.reporter = Some(own(ctx)?);
    let_go(ctx, &check);
    CI_CHECKS.put(ctx, &check.id, &check);
    report_status(ctx, &check, superseding_commit.map(str::to_owned))
}

fn withdraw_what_targets_left(ctx: &ExecCtx, repo: &str, reference: &[u8]) -> Result<(), Error> {
    crate::state::index_open_changes_by_target_once(ctx, repo)?;
    let open = crate::state::OPEN_CHANGES_BY_TARGET;
    let into = open.prefix_of(&(repo.to_owned(), reference.to_vec()));
    for (_, _, n) in open.scan(ctx, into)? {
        let on = (repo.to_owned(), change_line(n));
        for (_, _, run) in CI_LINES.scan(ctx, CI_LINES.prefix_of(&on))? {
            withdraw_left_jobs(ctx, run)?;
        }
    }
    Ok(())
}

fn withdraw_left_jobs(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    let checks = of_run(ctx, id)?;
    if ended_all(&checks) {
        return Ok(());
    }
    let run = load_run(ctx, id)?;
    let Ok(Some((target, jobs))) = target_jobs(ctx, &run) else {
        return Ok(());
    };
    let left: Vec<CiCheck> = checks
        .into_iter()
        .filter(|check| check.state.going() && !jobs.contains(&check.job.id))
        .collect();
    if left.is_empty() {
        return Ok(());
    }
    for check in left {
        let why = left_job(&run, &target, &check.job.id);
        end_superseded(ctx, check, &why, None)?;
    }
    release(ctx, id)
}

fn target_jobs(ctx: &QueryCtx, run: &CiRun) -> Result<Option<(CiTarget, Vec<String>)>, Error> {
    let n = match run.event {
        CiEvent::Opened { n } | CiEvent::Updated { n } => n,
        _ => return Ok(None),
    };
    let Some(target) = change_target(ctx, &run.repo, n)? else {
        return Ok(None);
    };
    let files = change_workflow_files(ctx, &run.repo, &run.commit, &target.commit)?;
    let Some((_, text)) = files.into_iter().find(|(name, _)| *name == run.workflow) else {
        return Ok(Some((target, Vec::new())));
    };
    let Ok(parsed) = text.and_then(|text| workflow::parse(&text)) else {
        return Ok(None);
    };
    let jobs = match parsed.starts_on(&run.event) {
        true => parsed.jobs.into_iter().map(|job| job.id).collect(),
        false => Vec::new(),
    };
    Ok(Some((target, jobs)))
}

fn left_job(run: &CiRun, target: &CiTarget, job: &str) -> String {
    format!(
        "superseded: {} on {} at {} defines no job {job}",
        run.workflow,
        target.branch,
        short(&target.commit)
    )
}

fn overtake(ctx: &ExecCtx, passed: &CiRun) -> Result<(), Error> {
    let Some(line) = superseding_line(&passed.event) else {
        return Ok(());
    };
    let on = (passed.repo.clone(), line.clone());
    let why = format!(
        "superseded: {} passed whole on {}",
        passed.workflow,
        short(&passed.commit)
    );
    for (_, _, run) in CI_LINES.scan(ctx, CI_LINES.prefix_of(&on))? {
        let older = run < passed.id;
        let same_file = load_run(ctx, run)?.workflow == passed.workflow;
        let overtaken = older && same_file;
        if overtaken {
            end_on_line(ctx, &passed.repo, &line, run, &why, Some(&passed.commit))?;
        }
    }
    Ok(())
}

fn superseding_line(event: &CiEvent) -> Option<Vec<u8>> {
    match event {
        CiEvent::Push { reference } => Some(reference.clone()),
        CiEvent::Dispatch { event_type } => Some(dispatch_line(event_type)),
        CiEvent::Opened { n } | CiEvent::Updated { n } => Some(change_line(*n)),
        CiEvent::Merge { n } => Some(merge_line(*n)),
        CiEvent::Manual => None,
    }
}

fn push_or_dispatch(event: &CiEvent) -> bool {
    match event {
        CiEvent::Push { .. } | CiEvent::Dispatch { .. } => true,
        CiEvent::Opened { .. }
        | CiEvent::Updated { .. }
        | CiEvent::Merge { .. }
        | CiEvent::Manual => false,
    }
}

fn change_line(n: u64) -> Vec<u8> {
    format!("change/{n}").into_bytes()
}

fn merge_line(n: u64) -> Vec<u8> {
    format!("merge/{n}").into_bytes()
}

fn dispatch_line(event_type: &str) -> Vec<u8> {
    format!("dispatch/{event_type}").into_bytes()
}

fn short(commit: &str) -> &str {
    commit.get(..12).unwrap_or(commit)
}

fn branch(reference: &[u8]) -> String {
    let branch = String::from_utf8_lossy(reference);
    branch
        .strip_prefix("refs/heads/")
        .unwrap_or(&branch)
        .to_owned()
}

fn answering_run(
    ctx: &ExecCtx,
    started: &Started,
    workflow: &str,
    payload: Option<&str>,
    pinned: &PinnedForgeInputs,
) -> Result<Option<u64>, Error> {
    let Some(payload) = payload else {
        return Ok(None);
    };
    let at = (started.repo.to_owned(), started.commit.to_owned());
    let mut newest_attempt: BTreeMap<(u64, String), (u32, CiState)> = BTreeMap::new();
    for (_, _, id) in CI_BY_COMMIT.scan(ctx, CI_BY_COMMIT.prefix_of(&at))? {
        let check = load(ctx, id)?;
        let handed = check
            .job
            .env
            .iter()
            .find(|(name, _)| name == DISPATCH_PAYLOAD)
            .map(|(_, text)| text.as_str());
        let same = check.workflow == workflow && handed == Some(payload);
        if !same {
            continue;
        }
        let newest = newest_attempt
            .entry((check.run, check.job.id.clone()))
            .or_insert((check.attempt, check.state));
        if check.attempt > newest.0 {
            *newest = (check.attempt, check.state);
        }
    }
    let mut answers: BTreeMap<u64, bool> = BTreeMap::new();
    for ((run, _), (_, state)) in newest_attempt {
        let still_answers = state.going() || state == CiState::Passed;
        *answers.entry(run).or_insert(true) &= still_answers;
    }
    'candidate: for (run, still_answers) in answers {
        if !still_answers {
            continue;
        }
        if CI_KEEP_STARTED.has(ctx, &run) {
            let started_any = of_run(ctx, run)?.iter().any(|c| c.started.is_some());
            if !started_any {
                continue;
            }
        }
        if load_run(ctx, run)?.event != started.event {
            continue;
        }
        for (job, inputs) in pinned {
            let held = CI_FORGE_INPUTS.get(ctx, &(run, job.clone()))?;
            if held.as_ref() != Some(inputs) {
                continue 'candidate;
            }
        }
        return Ok(Some(run));
    }
    Ok(None)
}

struct Red<'a> {
    word: &'a str,
    about: String,
    summary: &'a str,
    log: Option<&'a str>,
    message_id: String,
    group: String,
}

fn tell_red(ctx: &ExecCtx, run: &CiRun, red: Red) {
    let Some(channel) = &run.notify else {
        return;
    };
    let place = match &run.event {
        CiEvent::Push { reference } => branch(reference),
        CiEvent::Dispatch { event_type } => format!("dispatch {event_type}"),
        CiEvent::Opened { .. }
        | CiEvent::Updated { .. }
        | CiEvent::Merge { .. }
        | CiEvent::Manual => {
            return;
        }
    };
    let workflow = run.name.as_deref().unwrap_or(&run.workflow);
    let mut detail = format!("{} at {}: {}", red.word, short(&run.commit), red.about);
    if !red.summary.is_empty() {
        detail.push_str(&format!(". {}", red.summary));
    }
    let concerns = match &run.by {
        Some(Principal::Account(account)) => vec![*account],
        _ => Vec::new(),
    };
    let post = conversations::Op::Notify {
        at: conversations::Address::of(chat::room(channel)),
        message_id: red.message_id,
        notice: conversations::Notice {
            kind: "check".into(),
            group: red.group,
            subject: format!("{workflow} on {} {place}", run.repo),
            link: red.log.and_then(log_link),
            status: conversations::message::Status::Failed,
            detail,
            concerns,
        },
        by: None,
        text: None,
    };
    ctx.emit(conversations::PROGRAM, &post, Reply::Wanted);
}

fn log_link(log: &str) -> Option<String> {
    if log.contains("://") {
        return Some(log.to_owned());
    }
    let path: Vec<&str> = log.split('/').filter(|part| !part.is_empty()).collect();
    ducklink::path(files::PROGRAM, &path)
}

pub(crate) fn own(ctx: &QueryCtx) -> Result<Principal, Error> {
    use identity_contract::{Query, Reply};
    let role = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = Query::OfProgram {
        program: ctx.env().program.clone(),
    };
    match ctx.query::<Query, Reply>(role.clone(), &asked)? {
        Reply::Number(Some(account)) => Ok(Principal::Account(account)),
        Reply::Number(None) => Err(not_found("forge holds no account to report its checks as")),
        other => Err(unexpected_reply(&role, "Number", &other)),
    }
}

pub(crate) fn account_of(ctx: &QueryCtx, program: &str) -> Result<Option<u64>, Error> {
    use identity_contract::{Query, Reply};
    let role = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = Query::OfProgram {
        program: program.into(),
    };
    match ctx.query::<Query, Reply>(role.clone(), &asked)? {
        Reply::Number(account) => Ok(account),
        other => Err(unexpected_reply(&role, "Number", &other)),
    }
}

pub(crate) fn adopt_required(
    ctx: &ExecCtx,
    from: &str,
    after: Option<(String, String)>,
    limit: u64,
) -> Result<(), Error> {
    if !ownership::by_itself(ctx)? {
        programs::by_the_vote_or_the_names_holder(
            ctx,
            "moves a repository's required statuses to forge's checks",
        )?;
    }
    let Some(account) = account_of(ctx, from)? else {
        return Err(not_found(format!("{from} holds no account")));
    };
    let old = Principal::Account(account);
    let forge = own(ctx)?;
    let mut range = STATUS_REQUIRED.prefix_of(&());
    if let Some(after) = &after {
        range.start = [STATUS_REQUIRED.key(after), vec![0]].concat();
    }
    let rows = STATUS_REQUIRED.scan(ctx, range.limit(limit.saturating_add(1)))?;
    let more = rows.len() > limit as usize;
    let mut last = None;
    for (key, reporter) in rows.into_iter().take(limit as usize) {
        if reporter == old {
            STATUS_REQUIRED.put(ctx, &key, &forge);
            crate::line::restage_repo(ctx, &key.0)?;
        }
        last = Some(key);
    }
    if more {
        let next = Op::AdoptRequired {
            from: from.to_owned(),
            after: last,
            limit,
        };
        ctx.emit(ctx.env().program.clone(), &next, Reply::Wanted);
    }
    Ok(())
}

fn load(ctx: &QueryCtx, id: u64) -> Result<CiCheck, Error> {
    CI_CHECKS
        .get(ctx, &id)?
        .ok_or_else(|| not_found(format!("no check {id}")))
}

fn load_run(ctx: &QueryCtx, id: u64) -> Result<CiRun, Error> {
    CI_RUNS
        .get(ctx, &id)?
        .ok_or_else(|| corrupt("ci-runs/", &id.to_be_bytes(), "a check's run is missing"))
}

pub(crate) fn check(ctx: &QueryCtx, id: u64) -> Result<Option<CiCheck>, Error> {
    CI_CHECKS.get(ctx, &id)
}

pub(crate) fn run(ctx: &QueryCtx, id: u64) -> Result<Option<CiRun>, Error> {
    CI_RUNS.get(ctx, &id)
}

pub(crate) fn checks(
    ctx: &QueryCtx,
    repo: &str,
    commit: &str,
    listing: &Listing,
) -> Result<PageResponse<CiCheck>, Error> {
    let at = (repo.to_owned(), commit.to_owned());
    let page = CI_BY_COMMIT.page_of(ctx, &at, listing)?;
    let items = page
        .items
        .iter()
        .map(|(_, _, id)| load(ctx, *id))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(PageResponse {
        height: page.height,
        items,
        next: page.next,
    })
}

pub(crate) fn runs(
    ctx: &QueryCtx,
    repo: &str,
    event: &CiEvent,
    listing: &Listing,
) -> Result<PageResponse<CiRun>, Error> {
    let at = (repo.to_owned(), abi::encode(event));
    let page = CI_BY_EVENT.page_of(ctx, &at, listing)?;
    let items = page
        .items
        .iter()
        .map(|(_, _, id)| load_run(ctx, *id))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(PageResponse {
        height: page.height,
        items,
        next: page.next,
    })
}

pub(crate) fn queued(
    ctx: &QueryCtx,
    account: u64,
    listing: &Listing,
) -> Result<PageResponse<CiCheck>, Error> {
    let page = CI_QUEUED_FOR.page_of(ctx, &account, listing)?;
    let items = page
        .items
        .iter()
        .map(|(_, id)| load(ctx, *id))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(PageResponse {
        height: page.height,
        items,
        next: page.next,
    })
}

pub(crate) fn needs(ctx: &QueryCtx, id: u64) -> Result<Vec<CiNeed>, Error> {
    let check = load(ctx, id)?;
    if let Some(met) = CI_MET.get(ctx, &id)? {
        return Ok(met);
    }
    Ok(check
        .job
        .needs
        .into_iter()
        .map(|job| CiNeed { job, check: None })
        .collect())
}

pub(crate) fn outputs_of(ctx: &QueryCtx, id: u64) -> Result<Option<CiOutputs>, Error> {
    CI_OUTPUTS.get(ctx, &id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_deliver_tag_is_the_heard_ops_prefix() {
        let event = compute::Event {
            id: 9,
            seq: 1,
            data: b"event: alive".to_vec(),
        };
        let whole = abi::encode(&Op::Heard {
            check: 7,
            event: event.clone(),
        });
        let delivered = [heard_as(7), abi::encode(&event)].concat();
        assert_eq!(whole, delivered);
    }

    #[test]
    fn a_merge_run_holds_the_wanted_jobs_and_what_they_need() {
        let text = r#"
[on]
push = ["dev"]
[[jobs]]
id = "build"
runs-on = ["trusted"]
steps = ["true"]
[[jobs]]
id = "test"
runs-on = []
needs = ["build"]
steps = ["true"]
[[jobs]]
id = "lint"
runs-on = []
steps = ["true"]
"#;
        let parsed = workflow::parse(text).expect("parses");
        let ids: Vec<String> = parsed
            .only(&["test".to_owned()])
            .into_iter()
            .map(|job| job.id)
            .collect();
        assert_eq!(ids, ["build", "test"]);
    }

    #[test]
    fn a_needed_output_never_leaves_its_folder() {
        assert_eq!(
            placed("build", "bin/app").as_deref(),
            Ok("needs/build/bin/app")
        );
        assert!(placed("build", "../escape").is_err());
        assert!(placed("a/b", "file").is_err());
    }

    #[test]
    fn a_job_names_the_kind_its_outputs_are_kept_as_and_may_need_another_workflows_job() {
        let text = r#"
[on]
push = ["main"]
[[jobs]]
id = "pack"
runs-on = []
outputs = "program"
needs = ["gates.toml#wasm"]
steps = ["true"]
"#;
        let parsed = workflow::parse(text).expect("parses");
        assert_eq!(
            parsed.kinds.get("pack").map(String::as_str),
            Some("program")
        );
        assert_eq!(parsed.jobs[0].needs, ["gates.toml#wasm"]);
        let halved = text.replace("gates.toml#wasm", "gates.toml#");
        assert!(workflow::parse(&halved).is_err());
    }

    #[test]
    fn a_job_keeps_its_outputs_in_files_beside_its_log_when_it_asks() {
        let text = r#"
[on]
push = ["main"]
[[jobs]]
id = "build"
runs-on = []
keep = "files"
steps = ["true"]
[[jobs]]
id = "pack"
runs-on = []
outputs = "program"
steps = ["true"]
"#;
        let parsed = workflow::parse(text).expect("parses");
        assert!(parsed.in_files.contains("build"));
        assert!(!parsed.in_files.contains("pack"));
        assert_eq!(compute_keep(true, None), json!({"outputs": "files"}));
        assert_eq!(
            compute_keep(false, Some("program".into())),
            json!({"outputs": "blobs", "kind": "program"})
        );
        assert_eq!(compute_keep(false, None), json!({"outputs": "blobs"}));
        let both = text.replace(
            "keep = \"files\"",
            "keep = \"files\"\noutputs = \"program\"",
        );
        assert!(workflow::parse(&both).is_err());
        let needed = text.replace("outputs = \"program\"", "needs = [\"build\"]");
        assert!(workflow::parse(&needed).is_err());
        let unknown = text.replace("keep = \"files\"", "keep = \"disk\"");
        assert!(workflow::parse(&unknown).is_err());
    }

    #[test]
    fn a_run_beats_at_half_a_wait() {
        assert!(alive_every(1).is_err());
        assert_eq!(
            alive_every(1000),
            Ok(compute::DEFAULT_WAIT * 1000 / 2 / 1000)
        );
    }
}
