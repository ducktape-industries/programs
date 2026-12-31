//! Runs: which workflow files an event asks for, each file one run with its jobs, its target and
//! its cache line read once, as it starts, and its inputs' commits as it goes, which is later where
//! it waits. What an older run does then is `lines`' to say.
use std::collections::BTreeMap;

use ::program::{Error, ExecCtx, Principal, QueryCtx, wrong_state};
use abi::open::Later;
use forge_ci_contract::runner::{From, Input};
use forge_ci_contract::{Event, State};
use forge_contract::{CheckState, Watched};

use crate::forge::File;
use crate::state::{
    Beside, CHECKS_AT_COMMIT, Cached, CheckRow, Job, LAST_RUN, Place, RUNS, RUNS_OF_EVENT,
    RUNS_WAITING, RunRow, load_check, load_run, next, of_run,
};
use crate::workflow::{Named, Planned, StartedRun, WORKFLOWS, Workflow, starts_on};
use crate::{asks, checks, forge, hearing, lines, own_account, red};

const DISPATCH_PAYLOAD: &str = "DISPATCH_PAYLOAD";

/// What starts runs: an event at a commit, before any workflow file is read.
pub(crate) struct Started {
    pub(crate) repo: String,
    pub(crate) commit: String,
    pub(crate) event: Event,
    pub(crate) by: Option<Principal>,
    pub(crate) payload: Option<Vec<u8>>,
    pub(crate) target: Option<Beside>,
}

impl Started {
    pub(crate) fn new(repo: &str, commit: &str, event: Event, by: Option<Principal>) -> Started {
        Started {
            repo: repo.to_owned(),
            commit: commit.to_owned(),
            event,
            by,
            payload: None,
            target: None,
        }
    }

    pub(crate) fn of(event: &Watched) -> Option<Started> {
        match event {
            Watched::Moved {
                repo,
                reference,
                new: Some(commit),
                by,
                ..
            } => {
                let reference = reference.clone();
                let push = Event::Push { reference };
                Some(Started::new(repo, commit, push, by.clone()))
            }
            Watched::Dispatched {
                repo,
                event_type,
                payload,
                commit,
                by,
            } => {
                let event_type = event_type.clone();
                let dispatch = Event::Dispatch { event_type };
                Some(Started {
                    payload: Some(payload.clone()),
                    ..Started::new(repo, commit, dispatch, Some(by.clone()))
                })
            }
            Watched::Opened {
                repo, n, head, by, ..
            } => {
                let opened = Event::Opened { n: *n };
                Some(Started::new(repo, head, opened, Some(by.clone())))
            }
            Watched::Head { repo, n, head, by } => {
                let updated = Event::Updated { n: *n };
                Some(Started::new(repo, head, updated, by.clone()))
            }
            Watched::Staged {
                repo, n, commit, ..
            } => {
                let merge = Event::Merge { n: *n };
                Some(Started::new(repo, commit, merge, None))
            }
            _ => None,
        }
    }
}

/// What the newest run of a file at a change's head says to the change's squash, of the jobs the
/// squash asks for: one that failed says it for them all, whatever becomes of the others.
enum OnTheHead {
    StillGoes(Box<RunRow>),
    Said(Vec<CheckRow>),
}

/// A workflow file an event asks for, and the statuses that say so where it cannot start.
struct Asked {
    file: String,
    contexts: Vec<String>,
    workflow: Result<Workflow, String>,
}

pub(crate) fn start(ctx: &ExecCtx, started: &Started) -> Result<Vec<u64>, Error> {
    let standing = lines::standing(ctx, &started.repo, &started.event)?;
    let triggered = triggered_and_going(ctx, started)?;
    let mut newest = Vec::new();
    let mut answers = Vec::new();
    for Asked {
        file,
        contexts,
        workflow,
    } in asked(ctx, started)?
    {
        let parsed = match workflow {
            Ok(parsed) => parsed,
            Err(why) => {
                answers.push(broken(ctx, started, &file, contexts, None, why)?);
                continue;
            }
        };
        match pinned(ctx, started, &parsed) {
            Ok(jobs) => match answering(ctx, started, &triggered, &file, &jobs)? {
                Some(goes_already) => answers.push(goes_already.id),
                None => newest.push(run_of(ctx, started, &standing, &file, &parsed, jobs)?),
            },
            Err(why) => {
                answers.push(broken(ctx, started, &file, contexts, Some(&parsed), why)?);
            }
        }
    }
    lines::give_way(ctx, standing, &newest, started)?;
    answers.extend(newest.iter().map(|run| run.id));
    for run in &answers {
        hearing::answered_by(ctx, *run)?;
    }
    Ok(answers)
}

pub(crate) fn starts_some(
    ctx: &QueryCtx,
    started: &Started,
    into: Option<&str>,
) -> Result<bool, Error> {
    let files = forge::workflows_of(ctx, &started.repo, &started.commit, into)?;
    Ok(files.iter().any(|file| file.starts_on(&started.event)))
}

fn triggered_and_going(ctx: &QueryCtx, started: &Started) -> Result<Vec<RunRow>, Error> {
    let mut going = Vec::new();
    if started.event != Event::Trigger {
        return Ok(going);
    }
    for id in runs_at(ctx, &started.repo, &started.commit)? {
        let run = load_run(ctx, id)?;
        let goes = !checks::ended_all(&of_run(ctx, id)?);
        if goes && run.event == Event::Trigger {
            going.push(run);
        }
    }
    Ok(going)
}

fn asked(ctx: &ExecCtx, started: &Started) -> Result<Vec<Asked>, Error> {
    if matches!(started.event, Event::Merge { .. }) {
        return asked_by_the_line(ctx, started);
    }
    let files = forge::workflows(ctx, started)?;
    if let Event::Push { reference } = &started.event
        && *reference == forge::default_branch(ctx, &started.repo)?
    {
        hearing::follow(ctx, &started.repo, &files)?;
    }
    Ok(files
        .into_iter()
        .filter(|file| starts_on(&file.workflow, &started.event))
        .map(|File { name, workflow }| Asked {
            contexts: vec![name.clone()],
            file: name,
            workflow,
        })
        .collect())
}

fn asked_by_the_line(ctx: &QueryCtx, started: &Started) -> Result<Vec<Asked>, Error> {
    let wanted = wanted(ctx, &started.repo)?;
    if wanted.is_empty() {
        return Ok(Vec::new());
    }
    let mut files: BTreeMap<String, Result<Workflow, String>> = forge::workflows(ctx, started)?
        .into_iter()
        .map(|file| (file.name, file.workflow))
        .collect();
    let of_the_line = wanted.into_iter().map(|(file, jobs)| Asked {
        contexts: contexts_of(&file, &jobs),
        workflow: files
            .remove(&file)
            .unwrap_or_else(|| Err(not_there(&file)))
            .and_then(|parsed| holding(&file, parsed, &jobs)),
        file,
    });
    Ok(of_the_line.collect())
}

fn not_there(file: &str) -> String {
    format!("{WORKFLOWS}/{file} is not at this commit")
}

fn contexts_of(file: &str, jobs: &[String]) -> Vec<String> {
    jobs.iter().map(|job| format!("{file}#{job}")).collect()
}

fn run_of(
    ctx: &ExecCtx,
    started: &Started,
    standing: &[RunRow],
    file: &str,
    parsed: &Workflow,
    jobs: Vec<Job>,
) -> Result<RunRow, Error> {
    if let Some(answers) = answering(ctx, started, standing, file, &jobs)? {
        if matches!(started.event, Event::Dispatch { .. }) {
            let at = short(&started.commit);
            let why = format!("run {} already answers this dispatch at {at}", answers.id);
            stored(ctx, started, file, Some(parsed), Vec::new(), Some(why))?;
        }
        return Ok(answers.clone());
    }
    let waits =
        parsed.started_run == StartedRun::IsWaitedFor && lines::one_ahead(ctx, standing, file)?;
    let on_the_head = match (parsed.stands, &started.event) {
        (true, Event::Merge { n }) => on_the_head(ctx, &started.repo, *n, file, &jobs)?,
        _ => None,
    };
    let run = stored(ctx, started, file, Some(parsed), jobs, None)?;
    match on_the_head {
        Some(OnTheHead::Said(said)) => checks::stand(ctx, &run, &said)?,
        Some(OnTheHead::StillGoes(head)) => wait_for_the_head(ctx, &run, &head)?,
        None => {
            if waits {
                RUNS_WAITING.insert(ctx, &run.id);
            }
            queue_all(ctx, &run)?;
        }
    }
    Ok(run)
}

fn queue_all(ctx: &ExecCtx, run: &RunRow) -> Result<(), Error> {
    for job in &run.jobs {
        checks::queue(ctx, run, job, 1)?;
    }
    Ok(())
}

fn wait_for_the_head(ctx: &ExecCtx, squash: &RunRow, head: &RunRow) -> Result<(), Error> {
    let goes_first_already = lines::a_merge_waits(ctx, head)?;
    RUNS_WAITING.insert(ctx, &squash.id);
    queue_all(ctx, squash)?;
    match goes_first_already {
        true => Ok(()),
        false => checks::offer_again(ctx, head, &squash.jobs),
    }
}

fn on_the_head(
    ctx: &QueryCtx,
    repo: &str,
    n: u64,
    file: &str,
    jobs: &[Job],
) -> Result<Option<OnTheHead>, Error> {
    let Some(head) = forge::change(ctx, repo, n)?.1.source else {
        return Ok(None);
    };
    for id in runs_at(ctx, repo, &head)?.into_iter().rev() {
        let run = load_run(ctx, id)?;
        let of_the_change = run.event == Event::Opened { n } || run.event == Event::Updated { n };
        if of_the_change && run.workflow == file {
            return said_in(ctx, run, jobs);
        }
    }
    Ok(None)
}

fn said_in(ctx: &QueryCtx, run: RunRow, jobs: &[Job]) -> Result<Option<OnTheHead>, Error> {
    let checks = of_run(ctx, run.id)?;
    let of_the_same_job = |job: &Job| {
        checks::newest_attempts(&checks)
            .find(|check| check.job == job.id)
            .filter(|_| run.jobs.contains(job))
            .cloned()
    };
    let Some(said) = jobs.iter().map(of_the_same_job).collect::<Option<Vec<_>>>() else {
        return Ok(None);
    };
    let one_failed = said.iter().any(|check| check.state == State::Failed);
    let all_passed = said.iter().all(|check| check.state == State::Passed);
    if one_failed || all_passed {
        return Ok(Some(OnTheHead::Said(said)));
    }
    let still_goes = said.iter().any(|check| check.state.going());
    Ok(still_goes.then(|| OnTheHead::StillGoes(Box::new(run))))
}

pub(crate) fn wait_for_the_heads(
    ctx: &QueryCtx,
    repo: &str,
    commit: &str,
) -> Result<Vec<String>, Error> {
    let mut contexts = Vec::new();
    for id in runs_at(ctx, repo, commit)? {
        let run = load_run(ctx, id)?;
        if lines::waits_for_its_head(ctx, &run) {
            let jobs = run.jobs.iter().map(|job| job.id.clone());
            contexts.extend(contexts_of(&run.workflow, &jobs.collect::<Vec<_>>()));
        }
    }
    Ok(contexts)
}

pub(crate) fn tell_its_squash(ctx: &ExecCtx, head: &RunRow, n: u64) -> Result<(), Error> {
    for squash in lines::squashes_waiting_on(ctx, head)? {
        match on_the_head(ctx, &head.repo, n, &squash.workflow, &squash.jobs)? {
            Some(OnTheHead::StillGoes(_)) => {}
            Some(OnTheHead::Said(said)) => {
                checks::stand(ctx, &squash, &said)?;
                RUNS_WAITING.remove(ctx, &squash.id);
            }
            None => its_turn(ctx, squash)?,
        }
    }
    Ok(())
}

pub(crate) fn its_turn(ctx: &ExecCtx, run: RunRow) -> Result<(), Error> {
    RUNS_WAITING.remove(ctx, &run.id);
    match with_its_inputs_read_now(ctx, run.clone()) {
        Ok(run) => checks::go(ctx, &run),
        Err(refused) => {
            let why = refused.message;
            let run = RunRow {
                error: Some(why.clone()),
                ..run
            };
            RUNS.put(ctx, &run.id, &run);
            checks::skip_all(ctx, &run, &why)?;
            hearing::run_moved(ctx, &run)?;
            tell_it_could_not_start(ctx, &run, &why)
        }
    }
}

pub(crate) fn with_its_inputs_read_now(ctx: &ExecCtx, run: RunRow) -> Result<RunRow, Error> {
    let run = RunRow {
        jobs: jobs_with_inputs_read_now(ctx, &run).map_err(wrong_state)?,
        error: None,
        ..run
    };
    RUNS.put(ctx, &run.id, &run);
    Ok(run)
}

fn file_of(ctx: &QueryCtx, run: &RunRow) -> Result<Workflow, String> {
    let file = &run.workflow;
    let started = Started {
        target: run.target.clone(),
        ..Started::new(&run.repo, &run.commit, run.event.clone(), run.by.clone())
    };
    let files = forge::workflows(ctx, &started).map_err(|refused| refused.message)?;
    let held = files.into_iter().find(|held| &held.name == file);
    held.ok_or_else(|| not_there(file))?.workflow
}

/// Whoever approved a change has it merged next, and its merge waits for what the files that stand
/// for its squash say at its head: what they still have to say there goes first from now on.
pub(crate) fn approved(ctx: &ExecCtx, repo: &str, n: u64) -> Result<(), Error> {
    let wanted = wanted(ctx, repo)?;
    for run in lines::standing(ctx, repo, &Event::Updated { n })? {
        let Some(required) = wanted.get(&run.workflow) else {
            continue;
        };
        let stands = file_of(ctx, &run).is_ok_and(|parsed| parsed.stands);
        if !stands || lines::a_merge_waits(ctx, &run)? {
            continue;
        }
        let run = RunRow {
            approved: Later(true),
            ..run
        };
        RUNS.put(ctx, &run.id, &run);
        let of_the_merge = |job: &&Job| required.contains(&job.id);
        let jobs: Vec<Job> = run.jobs.iter().filter(of_the_merge).cloned().collect();
        checks::offer_again(ctx, &run, &jobs)?;
    }
    Ok(())
}

fn jobs_with_inputs_read_now(ctx: &QueryCtx, run: &RunRow) -> Result<Vec<Job>, String> {
    let file = &run.workflow;
    let parsed = file_of(ctx, run)?;
    let read_now = |job: &Job| -> Result<Job, String> {
        let planned = parsed.jobs.iter().find(|planned| planned.id == job.id);
        let planned = planned.ok_or_else(|| format!("{file} has no job {}", job.id))?;
        Ok(Job {
            inputs: inputs_of(ctx, planned)?,
            ..job.clone()
        })
    };
    run.jobs.iter().map(read_now).collect()
}

fn answering<'a>(
    ctx: &QueryCtx,
    started: &Started,
    standing: &'a [RunRow],
    file: &str,
    jobs: &[Job],
) -> Result<Option<&'a RunRow>, Error> {
    let asks_the_same = |run: &&RunRow| {
        run.commit == started.commit
            && run.workflow == file
            && does(ctx, run, jobs)
            && run.target == started.target
    };
    let may_have_read_what_was_before = |checks: &[CheckRow]| {
        let has_begun = checks.iter().any(|check| check.started.is_some());
        has_begun && matches!(started.event, Event::Announced { .. })
    };
    for run in standing.iter().filter(asks_the_same) {
        let checks = of_run(ctx, run.id)?;
        if may_have_read_what_was_before(&checks) {
            continue;
        }
        let goes_or_passed = checks::newest_attempts(&checks)
            .all(|check| check.state.going() || check.state == State::Passed);
        if goes_or_passed {
            return Ok(Some(run));
        }
    }
    Ok(None)
}

fn does(ctx: &QueryCtx, run: &RunRow, jobs: &[Job]) -> bool {
    let reads_its_inputs_later = RUNS_WAITING.has(ctx, &run.id);
    match reads_its_inputs_later {
        true => without_inputs(&run.jobs) == without_inputs(jobs),
        false => run.jobs == jobs,
    }
}

fn without_inputs(jobs: &[Job]) -> Vec<Job> {
    let without = |job: &Job| Job {
        inputs: Vec::new(),
        ..job.clone()
    };
    jobs.iter().map(without).collect()
}

pub(crate) fn wanted(ctx: &QueryCtx, repo: &str) -> Result<BTreeMap<String, Vec<String>>, Error> {
    let mut wanted: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for context in forge::required_of(ctx, repo, own_account(ctx)?)? {
        let (file, job) = context.split_once('#').unwrap_or((context.as_str(), ""));
        wanted
            .entry(file.to_owned())
            .or_default()
            .push(job.to_owned());
    }
    Ok(wanted)
}

fn holding(file: &str, parsed: Workflow, wanted: &[String]) -> Result<Workflow, String> {
    let missing: Vec<&str> = wanted
        .iter()
        .filter(|job| !parsed.jobs.iter().any(|planned| &planned.id == *job))
        .map(String::as_str)
        .collect();
    match missing.is_empty() {
        true => Ok(parsed.only(wanted)),
        false => Err(format!("{file} has no job {}", missing.join(", "))),
    }
}

pub(crate) fn unstarted(ctx: &ExecCtx, started: &Started, why: &str) -> Result<Vec<u64>, Error> {
    let asked: Vec<(Vec<String>, String)> = match started.event {
        Event::Merge { .. } => wanted(ctx, &started.repo)?
            .into_iter()
            .map(|(file, jobs)| (contexts_of(&file, &jobs), file))
            .collect(),
        _ => vec![(vec![WORKFLOWS.to_owned()], WORKFLOWS.to_owned())],
    };
    asked
        .into_iter()
        .map(|(contexts, file)| broken(ctx, started, &file, contexts, None, why.to_owned()))
        .collect()
}

pub(crate) fn broken(
    ctx: &ExecCtx,
    started: &Started,
    file: &str,
    contexts: Vec<String>,
    parsed: Option<&Workflow>,
    why: String,
) -> Result<u64, Error> {
    let run = stored(ctx, started, file, parsed, Vec::new(), Some(why.clone()))?;
    for context in contexts {
        checks::say(ctx, &run, context, CheckState::Errored, None)?;
    }
    hearing::run_moved(ctx, &run)?;
    tell_it_could_not_start(ctx, &run, &why)?;
    Ok(run.id)
}

fn tell_it_could_not_start(ctx: &ExecCtx, run: &RunRow, why: &str) -> Result<(), Error> {
    let red = red::Red {
        word: State::Errored.word(),
        context: run.workflow.clone(),
        about: format!("run {}, before it queued a check", run.id),
        summary: why,
        log: None,
        id: format!("run-{}", run.id),
        group: format!("run {}", run.id),
    };
    red::tell(ctx, run, red)
}

fn stored(
    ctx: &ExecCtx,
    started: &Started,
    file: &str,
    parsed: Option<&Workflow>,
    jobs: Vec<Job>,
    error: Option<String>,
) -> Result<RunRow, Error> {
    let cache = match (parsed, &error) {
        (Some(parsed), None) => Some(cached(ctx, started, file, parsed)?),
        _ => None,
    };
    let nobody_pushes_it_unread = cache.as_ref().is_some_and(|cache| cache.writes);
    let with = parsed
        .filter(|_| nobody_pushes_it_unread)
        .map(|parsed| parsed.told_beside())
        .unwrap_or_default();
    let notify = parsed.and_then(|parsed| parsed.notify.clone());
    let takes_its_line_whole =
        parsed.is_some_and(|parsed| parsed.started_run == StartedRun::IsReplaced);
    let may_go_on = matches!(
        started.event,
        Event::Push { .. } | Event::Dispatch { .. } | Event::Announced { .. }
    );
    let run = RunRow {
        id: next(ctx, &LAST_RUN)?,
        repo: started.repo.clone(),
        commit: started.commit.clone(),
        workflow: file.to_owned(),
        name: parsed.and_then(|parsed| parsed.name.clone()),
        event: started.event.clone(),
        by: started.by.clone(),
        height: ctx.env().height,
        error,
        notify: notify.map(|named| Place {
            program: named.program,
            kind: named.kind,
            id: named.id,
        }),
        target: started.target.clone(),
        goes_on: may_go_on && !takes_its_line_whole,
        cache,
        jobs,
        awaited: Later(parsed.is_some_and(|parsed| parsed.awaited)),
        approved: Later(false),
        with: Later(with),
    };
    RUNS.put(ctx, &run.id, &run);
    RUNS_OF_EVENT.insert(ctx, &(run.repo.clone(), abi::encode(&run.event), run.id));
    lines::enter(ctx, &run);
    Ok(run)
}

fn cached(
    ctx: &QueryCtx,
    started: &Started,
    file: &str,
    parsed: &Workflow,
) -> Result<Cached, Error> {
    let protected = forge::protected(ctx, &started.repo)?;
    let target = started
        .target
        .as_ref()
        .map(|target| format!("refs/heads/{}", target.branch).into_bytes());
    let (branch, is_the_branchs_own) = match &started.event {
        Event::Merge { .. } => (target, true),
        Event::Opened { .. } | Event::Updated { .. } => {
            let runs_on_squashes = !parsed.stands && wanted(ctx, &started.repo)?.contains_key(file);
            let builds_what_lands = |branch: &Vec<u8>| {
                let reference = branch.clone();
                runs_on_squashes || parsed.starts_on(&Event::Push { reference })
            };
            (target.filter(builds_what_lands), false)
        }
        Event::Push { reference } => (Some(reference.clone()), true),
        Event::Dispatch { .. } | Event::Trigger | Event::Announced { .. } => {
            let holds =
                |branch: &&Vec<u8>| forge::holds(ctx, &started.repo, &started.commit, branch);
            (protected.iter().find(holds).cloned(), true)
        }
    };
    let head = protected.first().cloned().unwrap_or_default();
    let written = branch.filter(|branch| protected.contains(branch));
    Ok(Cached {
        writes: is_the_branchs_own && written.is_some(),
        branch: String::from_utf8_lossy(&written.unwrap_or(head)).into_owned(),
    })
}

fn pinned(ctx: &QueryCtx, started: &Started, parsed: &Workflow) -> Result<Vec<Job>, String> {
    let handed = match &started.payload {
        None => None,
        Some(payload) => Some(String::from_utf8(payload.clone()).map_err(|_| {
            format!(
                "the dispatch's payload is not UTF-8 text, which {DISPATCH_PAYLOAD} hands its jobs"
            )
        })?),
    };
    parsed
        .jobs
        .iter()
        .map(|planned| job(ctx, planned, handed.as_deref()))
        .collect()
}

fn inputs_of(ctx: &QueryCtx, planned: &Planned) -> Result<Vec<Input>, String> {
    let mut inputs = Vec::new();
    for (path, named) in &planned.inputs {
        let from = match named {
            Named::Files(file) => From::Files { path: file.clone() },
            Named::Forge { repo, rev } => {
                let commit = forge::commit_at(ctx, repo, rev).map_err(|refused| {
                    format!(
                        "job {:?}: input {path:?} names {repo} at {rev}, which forge cannot read: {}",
                        planned.id, refused.message
                    )
                })?;
                From::Forge {
                    repo: repo.clone(),
                    commit,
                    depth: 1,
                    beside: None,
                }
            }
        };
        inputs.push(Input {
            path: path.clone(),
            from,
        });
    }
    Ok(inputs)
}

fn job(ctx: &QueryCtx, planned: &Planned, payload: Option<&str>) -> Result<Job, String> {
    let inputs = inputs_of(ctx, planned)?;
    let mut env = planned.env.clone();
    if let Some(payload) = payload {
        env.retain(|(name, _)| name != DISPATCH_PAYLOAD);
        env.push((DISPATCH_PAYLOAD.to_owned(), payload.to_owned()));
    }
    Ok(Job {
        id: planned.id.clone(),
        runs_on: planned.runs_on.clone(),
        toolchain: planned.toolchain.clone(),
        steps: planned.steps.clone(),
        env,
        inputs,
        needs: planned.needs.clone(),
        runners: planned.runners.clone(),
        outputs: planned.outputs.clone(),
    })
}

pub(crate) fn ever_ran_in(ctx: &QueryCtx, repo: &str) -> Result<bool, Error> {
    let of_repo = RUNS_OF_EVENT.prefix_of(&repo.to_owned()).limit(1);
    Ok(!RUNS_OF_EVENT.scan(ctx, of_repo)?.is_empty())
}

fn runs_at(ctx: &QueryCtx, repo: &str, commit: &str) -> Result<Vec<u64>, Error> {
    let at = (repo.to_owned(), commit.to_owned());
    let mut runs = Vec::new();
    for (_, _, check) in CHECKS_AT_COMMIT.scan(ctx, CHECKS_AT_COMMIT.prefix_of(&at))? {
        runs.push(load_check(ctx, check)?.run);
    }
    runs.sort_unstable();
    runs.dedup();
    Ok(runs)
}

pub(crate) fn trigger(ctx: &ExecCtx, repo: &str, commit: &str) -> Result<(), Error> {
    let by = crate::enrolment::may_run(ctx, repo)?;
    let commit = forge::commit_at(ctx, repo, commit)?;
    for id in runs_at(ctx, repo, &commit)? {
        let run = load_run(ctx, id)?;
        let Event::Merge { n } = run.event else {
            continue;
        };
        if lines::holds(ctx, &run) {
            return Err(wrong_state(format!(
                "change {n}'s merge line is checking {}: its own checks decide it, and Checks lists them",
                short(&commit)
            )));
        }
    }
    let started = Started::new(repo, &commit, Event::Trigger, Some(Principal::Account(by)));
    let runs = start(ctx, &started)?;
    asks::begin_with(ctx, repo, &commit, &Event::Trigger, &runs)
}

pub(crate) fn short(commit: &str) -> &str {
    commit.get(..12).unwrap_or(commit)
}

pub(crate) fn branch(reference: &[u8]) -> String {
    let branch = String::from_utf8_lossy(reference);
    branch
        .strip_prefix("refs/heads/")
        .unwrap_or(&branch)
        .to_owned()
}
