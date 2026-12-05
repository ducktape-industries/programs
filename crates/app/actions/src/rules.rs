//! What each op checks and writes: forge's events start runs, a run queues a check per job and
//! offers it to the runners whose labels cover it, and a check goes from queued to running to
//! how its runner says it ended.
use ::program::{
    Error, ExecCtx, MessageId, Outcome, Principal, QueryCtx, Reply, code, corrupt, invalid,
    not_found, unauthorized, unexpected_reply, wrong_state,
};
use forge::{CheckState, Content, EntryKind, Watched};
use store::Item;

use crate::state::{
    ASKS, BY_COMMIT, BY_EVENT, BY_RUN, CHECKS, HOLDING_OUTPUTS_BY_LANE, KEEP_STARTED, LAST_CHECK,
    LAST_RUN, LINES, MERGE_COMMITS, MET, NAMED, NEEDS, OFFERING, OUTPUTS, QUEUED, RUNNERS, RUNS,
    TIME_LIMITS,
};
use crate::workflow::{self, Planned};
use crate::{
    Asks, CheckRow, Event, Need, Offer, Output, OutputsRow, PageRequest, PageResponse, RunRow,
    RunnerRow, State, WORKFLOWS,
};

struct Started<'a> {
    repo: &'a str,
    commit: &'a str,
    event: Event,
    by: Option<Principal>,
    payload: Option<Vec<u8>>,
}

const DISPATCH_PAYLOAD: &str = "DISPATCH_PAYLOAD";

const RUN_OUTPUT_LINE: &[u8] = b"r";
const LANE_OUTPUT_LINE: &[u8] = b"o";

pub(crate) fn watched(ctx: &ExecCtx, event: Watched) -> Result<(), Error> {
    ctx.env().sent_by(forge::PROGRAM)?;
    match event {
        Watched::Moved {
            repo,
            reference,
            new: Some(commit),
            by,
            ..
        } => {
            let why = format!(
                "superseded by a push of {} to {}",
                short(&commit),
                branch(&reference)
            );
            supersede_earlier_runs(ctx, &repo, &reference, &why)?;
            start_matching_workflows(ctx, &started(&repo, &commit, Event::Push { reference }, by))
        }
        Watched::Dispatched {
            repo,
            event_type,
            payload,
            commit,
            by,
        } => dispatched(ctx, &repo, event_type, payload, &commit, by),
        Watched::Opened {
            repo, n, head, by, ..
        } => changed(ctx, &repo, n, &head, Event::Opened { n }, Some(by)),
        Watched::Head { repo, n, head, by } => {
            changed(ctx, &repo, n, &head, Event::Updated { n }, by)
        }
        Watched::Staged {
            repo, n, commit, ..
        } => staged(ctx, &repo, n, &commit),
        Watched::Left { repo, n, .. } => {
            let why = format!("superseded: change {n} left its merge line");
            supersede_earlier_runs(ctx, &repo, &merge_line(n), &why)
        }
        Watched::Status { repo, commit, .. } => merge_status(ctx, &repo, &commit),
        _ => Ok(()),
    }
}

const MERGE_CONTEXT: &str = "merge";

fn staged(ctx: &ExecCtx, repo: &str, n: u64, commit: &str) -> Result<(), Error> {
    let why = format!("superseded by change {n}'s merge commit {}", short(commit));
    supersede_earlier_runs(ctx, repo, &merge_line(n), &why)?;
    MERGE_COMMITS.put(ctx, &(repo.to_owned(), commit.to_owned()), &n);
    start_matching_workflows(ctx, &started(repo, commit, Event::Preview { n }, None))?;
    merge_status(ctx, repo, commit)
}

fn merge_status(ctx: &ExecCtx, repo: &str, commit: &str) -> Result<(), Error> {
    let key = (repo.to_owned(), commit.to_owned());
    let Some(n) = MERGE_COMMITS.get(ctx, &key)? else {
        return Ok(());
    };
    let event = abi::encode(&Event::Preview { n });
    let mut errored = false;
    let mut failed = false;
    for (_, _, id) in BY_EVENT.scan(ctx, BY_EVENT.prefix_of(&(repo.to_owned(), event)))? {
        let run = RUNS
            .get(ctx, &id)?
            .ok_or_else(|| corrupt("r/", &id.to_be_bytes(), "an indexed run is missing"))?;
        if run.commit != commit {
            continue;
        }
        if run.error.is_some() {
            errored = true;
            continue;
        }
        let checks = of_run(ctx, id)?;
        if !ended(&checks) {
            return Ok(());
        }
        let run_passed = checks.is_empty() || passed(&checks);
        failed |= !run_passed;
    }
    let state = match (errored, failed) {
        (true, _) => CheckState::Errored,
        (false, true) => CheckState::Failed,
        (false, false) => CheckState::Passed,
    };
    MERGE_COMMITS.remove(ctx, &key);
    let op = forge::Op::Status {
        repo: repo.to_owned(),
        commit: commit.to_owned(),
        context: MERGE_CONTEXT.to_owned(),
        state,
        url: None,
    };
    ctx.emit(forge::PROGRAM, &op, Reply::Wanted);
    Ok(())
}

fn dispatched(
    ctx: &ExecCtx,
    repo: &str,
    event_type: String,
    payload: Vec<u8>,
    commit: &str,
    by: Principal,
) -> Result<(), Error> {
    let event = Event::Dispatch {
        event_type: event_type.clone(),
    };
    let why = format!(
        "superseded by a dispatch of {event_type} at {}",
        short(commit)
    );
    supersede_earlier_runs(ctx, repo, &dispatch_line(&event_type), &why)?;
    let started = Started {
        payload: Some(payload),
        ..started(repo, commit, event, Some(by))
    };
    start_matching_workflows(ctx, &started)
}

fn changed(
    ctx: &ExecCtx,
    repo: &str,
    n: u64,
    head: &str,
    event: Event,
    by: Option<Principal>,
) -> Result<(), Error> {
    let why = format!("superseded by change {n}'s head {}", short(head));
    supersede_earlier_runs(ctx, repo, &change_line(n), &why)?;
    start_matching_workflows(ctx, &started(repo, head, event, by))
}

pub(crate) fn replied(ctx: &ExecCtx, id: &MessageId, outcome: &Outcome) -> Result<(), Error> {
    if let Some((check, runner)) = OFFERING.get(ctx, &id.seq)? {
        OFFERING.remove(ctx, &id.seq);
        if let Outcome::Rejected(refused) = outcome {
            refused_offer(ctx, check, &runner, &refused.message)?;
        }
        return Ok(());
    }
    Ok(())
}

fn refused_offer(ctx: &ExecCtx, id: u64, runner: &str, why: &str) -> Result<(), Error> {
    let pending = OFFERING
        .all(ctx)?
        .into_iter()
        .any(|(_, (check, _))| check == id);
    let mut check = load(ctx, id)?;
    if pending || check.state != State::Queued {
        return Ok(());
    }
    check.state = State::Errored;
    check.finished = Some(ctx.env().height);
    check.summary = format!("{runner} refused the offer: {why}");
    QUEUED.remove(ctx, &id);
    CHECKS.put(ctx, &id, &check);
    report_commit_status(ctx, &check);
    release(ctx, check.run)?;
    let run = RUNS
        .get(ctx, &check.run)?
        .ok_or_else(|| corrupt("r/", &check.run.to_be_bytes(), "a check's run is missing"))?;
    notify_failed(ctx, &run, &check);
    Ok(())
}

fn report_commit_status(ctx: &ExecCtx, check: &CheckRow) {
    let state = match check.state {
        State::Queued | State::Running | State::Waiting => CheckState::Pending,
        State::Passed => CheckState::Passed,
        State::Failed => CheckState::Failed,
        State::Errored | State::Superseded | State::Skipped => CheckState::Errored,
    };
    let op = forge::Op::Status {
        repo: check.repo.clone(),
        commit: check.commit.clone(),
        context: format!("{}#{}", check.workflow, check.job.id),
        state,
        url: check.log.clone(),
    };
    ctx.emit(forge::PROGRAM, &op, Reply::Wanted);
}

fn started<'a>(repo: &'a str, commit: &'a str, event: Event, by: Option<Principal>) -> Started<'a> {
    Started {
        repo,
        commit,
        event,
        by,
        payload: None,
    }
}

pub(crate) fn trigger(ctx: &ExecCtx, repo: &str, commit: &str) -> Result<(), Error> {
    let by = Principal::Account(ctx.sender_account()?);
    start_matching_workflows(ctx, &started(repo, commit, Event::Manual, Some(by)))
}

fn start_matching_workflows(ctx: &ExecCtx, started: &Started) -> Result<(), Error> {
    let files = match workflow_files(ctx, started.repo, started.commit) {
        Ok(files) => files,
        Err(refused) => {
            record(
                ctx,
                started,
                WORKFLOWS,
                Named::default(),
                Some(refused.message),
            )?;
            return Ok(());
        }
    };
    for (file, text) in files {
        match text.and_then(|text| workflow::parse(&text)) {
            Err(error) => {
                record(ctx, started, &file, Named::default(), Some(error))?;
            }
            Ok(workflow) if workflow.starts_on(&started.event) => {
                let named = Named {
                    name: workflow.name,
                    notify: workflow.notify,
                    supersede: workflow.supersede,
                };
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
                if let Some(answering) = answering_run(ctx, started, &file, handed.as_deref())? {
                    let why = format!(
                        "run {answering} already answers this dispatch at {}",
                        short(started.commit)
                    );
                    stored(ctx, started, &file, named, Some(why))?;
                    continue;
                }
                let run = record(ctx, started, &file, named, None)?;
                for mut planned in workflow.jobs {
                    if let Some(text) = &handed {
                        planned.job.env.retain(|(name, _)| name != DISPATCH_PAYLOAD);
                        planned
                            .job
                            .env
                            .push((DISPATCH_PAYLOAD.to_owned(), text.clone()));
                    }
                    queue(ctx, &run, planned, 1)?;
                }
            }
            Ok(_) => {}
        }
    }
    Ok(())
}

type Files = Vec<(String, Result<String, String>)>;

fn workflow_files(ctx: &QueryCtx, repo: &str, commit: &str) -> Result<Files, Error> {
    let mut files = Vec::new();
    let mut after = None;
    loop {
        let asked = forge::Query::Tree {
            repo: repo.to_owned(),
            at: commit.to_owned(),
            path: WORKFLOWS.as_bytes().to_vec(),
            page: PageRequest {
                after,
                ..PageRequest::every()
            },
        };
        let page = match ctx.query::<forge::Query, forge::Reply>(forge::PROGRAM, &asked) {
            Ok(forge::Reply::Tree { page, .. }) => page,
            Ok(other) => return Err(unexpected_reply(forge::PROGRAM, "Tree", &other)),
            Err(refused) if refused.code == code::NOT_FOUND => return Ok(files),
            Err(refused) => return Err(refused),
        };
        for entry in page.items {
            let name = String::from_utf8_lossy(&entry.name).into_owned();
            let file = matches!(entry.kind, EntryKind::File | EntryKind::Executable);
            if file && name.ends_with(".toml") {
                let text = text_of(ctx, repo, &entry.oid)?;
                files.push((name, text));
            }
        }
        match page.next {
            Some(next) => after = Some(next),
            None => return Ok(files),
        }
    }
}

fn text_of(ctx: &QueryCtx, repo: &str, oid: &str) -> Result<Result<String, String>, Error> {
    let asked = forge::Query::Blob {
        repo: repo.to_owned(),
        oid: oid.to_owned(),
        range: None,
    };
    let blob = match ctx.query::<forge::Query, forge::Reply>(forge::PROGRAM, &asked)? {
        forge::Reply::Blob { blob, .. } => blob,
        other => return Err(unexpected_reply(forge::PROGRAM, "Blob", &other)),
    };
    Ok(match blob.content {
        Content::Text => String::from_utf8(blob.bytes).map_err(|_| "it is not UTF-8".to_owned()),
        Content::Oversize => Err(format!(
            "it is {} bytes, more than forge answers whole (its Bounds.blob_bytes)",
            blob.size
        )),
        Content::Binary | Content::Gitlink => Err("it is not text".to_owned()),
    })
}

#[derive(Default)]
struct Named {
    name: Option<String>,
    notify: Option<String>,
    supersede: workflow::Supersede,
}

fn stored(
    ctx: &ExecCtx,
    started: &Started,
    workflow: &str,
    named: Named,
    error: Option<String>,
) -> Result<RunRow, Error> {
    let id = next(ctx, &LAST_RUN)?;
    let run = RunRow {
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
    RUNS.put(ctx, &id, &run);
    BY_EVENT.insert(ctx, &(run.repo.clone(), abi::encode(&run.event), id));
    let never_superseded = named.supersede == workflow::Supersede::Never;
    if let Some(line) = superseding_ref(&run.event).filter(|_| !never_superseded) {
        LINES.insert(ctx, &(run.repo.clone(), line, id));
        if named.supersede == workflow::Supersede::Unstarted {
            KEEP_STARTED.insert(ctx, &id);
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
) -> Result<RunRow, Error> {
    let run = stored(ctx, started, workflow, named, error)?;
    if let Some(error) = &run.error {
        let op = forge::Op::Status {
            repo: run.repo.clone(),
            commit: run.commit.clone(),
            context: run.workflow.clone(),
            state: CheckState::Errored,
            url: None,
        };
        ctx.emit(forge::PROGRAM, &op, Reply::Wanted);
        notify_errored_run(ctx, &run, error);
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

// A check of the job: queued and offered, or, when it needs other jobs, waiting until they pass.
fn queue(ctx: &ExecCtx, run: &RunRow, planned: Planned, attempt: u32) -> Result<(), Error> {
    let Planned {
        job,
        asks,
        needs,
        runners,
    } = planned;
    let id = next(ctx, &LAST_CHECK)?;
    let waits = !needs.is_empty();
    let check = CheckRow {
        id,
        run: run.id,
        repo: run.repo.clone(),
        commit: run.commit.clone(),
        workflow: run.workflow.clone(),
        attempt,
        job,
        state: if waits { State::Waiting } else { State::Queued },
        claimant: None,
        reporter: None,
        queued: ctx.env().height,
        started: None,
        finished: None,
        summary: String::new(),
        log: None,
    };
    CHECKS.put(ctx, &id, &check);
    if asks != Asks::default() {
        ASKS.put(ctx, &id, &asks);
    }
    if !runners.is_empty() {
        NAMED.put(ctx, &id, &runners);
    }
    BY_COMMIT.insert(ctx, &(check.repo.clone(), check.commit.clone(), id));
    BY_RUN.insert(ctx, &(run.id, id));
    if waits {
        NEEDS.put(ctx, &id, &needs);
        report_commit_status(ctx, &check);
        return release(ctx, run.id);
    }
    offered(ctx, &check)
}

// A check nothing holds back: queued, told to forge and offered to every runner.
fn offered(ctx: &ExecCtx, check: &CheckRow) -> Result<(), Error> {
    QUEUED.insert(ctx, &check.id);
    report_commit_status(ctx, check);
    for (_, runner) in RUNNERS.all(ctx)? {
        offer(ctx, &runner, check);
    }
    Ok(())
}

// Each waiting check of the run whose needs have all passed is queued and offered, and one whose
// need ended otherwise is skipped, saying which; again, until no waiting check moves, so a skip
// reaches everything that waits on it.
fn release(ctx: &ExecCtx, run: u64) -> Result<(), Error> {
    loop {
        let checks = of_run(ctx, run)?;
        let mut moved = false;
        for waiting in checks.iter().filter(|check| check.state == State::Waiting) {
            let needs = NEEDS.get(ctx, &waiting.id)?.unwrap_or_default();
            let mut check = waiting.clone();
            match settled(&checks, &needs) {
                Settled::Waiting => continue,
                Settled::Passed(met) => {
                    check.state = State::Queued;
                    CHECKS.put(ctx, &check.id, &check);
                    MET.put(ctx, &check.id, &met);
                    offered(ctx, &check)?;
                }
                Settled::Blocked(why) => {
                    check.state = State::Skipped;
                    check.finished = Some(ctx.env().height);
                    check.summary = why;
                    CHECKS.put(ctx, &check.id, &check);
                    report_commit_status(ctx, &check);
                }
            }
            moved = true;
        }
        if !moved {
            return keep_newest_passed_outputs(ctx, run, &checks);
        }
    }
}

fn ended(checks: &[CheckRow]) -> bool {
    checks
        .iter()
        .all(|check| !matches!(check.state, State::Queued | State::Running | State::Waiting))
}

fn passed(checks: &[CheckRow]) -> bool {
    !checks.is_empty()
        && checks.iter().all(|check| {
            let retried = checks
                .iter()
                .any(|other| other.job.id == check.job.id && other.attempt > check.attempt);
            retried || check.state == State::Passed
        })
}

fn keep_newest_passed_outputs(ctx: &ExecCtx, run: u64, checks: &[CheckRow]) -> Result<(), Error> {
    if !ended(checks) {
        return Ok(());
    }
    let row = RUNS
        .get(ctx, &run)?
        .ok_or_else(|| corrupt("r/", &run.to_be_bytes(), "a check's run is missing"))?;
    let lane = lane(&row);
    let mut ended_runs = vec![(run, passed(checks))];
    let holding = HOLDING_OUTPUTS_BY_LANE.scan(ctx, HOLDING_OUTPUTS_BY_LANE.prefix_of(&lane))?;
    for (_, holding_run) in holding {
        if holding_run == run {
            continue;
        }
        let holding_checks = of_run(ctx, holding_run)?;
        if ended(&holding_checks) {
            ended_runs.push((holding_run, passed(&holding_checks)));
        }
    }
    let newest_passed = ended_runs
        .iter()
        .filter(|(_, run_passed)| *run_passed)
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
        HOLDING_OUTPUTS_BY_LANE.remove(ctx, &(lane.clone(), ended_run));
    }
    Ok(())
}

fn of_run(ctx: &QueryCtx, run: u64) -> Result<Vec<CheckRow>, Error> {
    let mut checks = Vec::new();
    for (_, id) in BY_RUN.scan(ctx, BY_RUN.prefix_of(&run))? {
        checks.push(load(ctx, id)?);
    }
    Ok(checks)
}

enum Settled {
    Waiting,
    Passed(Vec<Need>),
    Blocked(String),
}

// Where the jobs a check needs stand, each by its newest attempt in the run.
fn settled(checks: &[CheckRow], needs: &[String]) -> Settled {
    let mut met = Vec::new();
    let mut waiting = false;
    for need in needs {
        let newest = checks
            .iter()
            .filter(|check| &check.job.id == need)
            .max_by_key(|check| check.attempt);
        match newest {
            Some(check) if check.state == State::Passed => met.push(Need {
                job: need.clone(),
                check: Some(check.id),
            }),
            Some(check)
                if !matches!(check.state, State::Queued | State::Running | State::Waiting) =>
            {
                return Settled::Blocked(format!(
                    "needs `{need}`, whose check {} ended {}",
                    check.id,
                    check.state.word()
                ));
            }
            _ => waiting = true,
        }
    }
    match waiting {
        true => Settled::Waiting,
        false => Settled::Passed(met),
    }
}

// A program runner whose labels cover the job hears the check; one that refuses leaves it
// queued (`Program::reply` absorbs the refusal).
fn offer(ctx: &ExecCtx, runner: &RunnerRow, check: &CheckRow) {
    let Some(program) = &runner.program else {
        return;
    };
    let covers = check
        .job
        .runs_on
        .iter()
        .all(|label| runner.labels.contains(label));
    if covers && named(ctx, check.id, runner.account) {
        let mut payload = runner.deliver.clone();
        payload.extend(abi::encode(&Offer { check: check.id }));
        let sent = ctx.emit_raw(program.clone(), payload, Reply::Wanted);
        OFFERING.put(ctx, &sent.seq, &(check.id, program.clone()));
    }
}

pub(crate) fn register(ctx: &ExecCtx, labels: Vec<String>, deliver: Vec<u8>) -> Result<(), Error> {
    let account = ctx.sender_account()?;
    if labels.is_empty() {
        RUNNERS.remove(ctx, &account);
        return Ok(());
    }
    let runner = RunnerRow {
        account,
        labels,
        program: ctx.env().sending_program().ok(),
        deliver,
    };
    RUNNERS.put(ctx, &account, &runner);
    for id in QUEUED.all(ctx)? {
        offer(ctx, &runner, &load(ctx, id)?);
    }
    Ok(())
}

// Whether `account` may run check `id`: any account, unless its job names its runners.
fn named(ctx: &QueryCtx, id: u64, account: u64) -> bool {
    match NAMED.get(ctx, &id) {
        Ok(Some(runners)) => runners.contains(&account),
        Ok(None) => true,
        Err(_) => false,
    }
}

fn unnamed(id: u64) -> Error {
    unauthorized(format!(
        "check {id}'s job names its runners in its workflow, and this account is not one"
    ))
}

pub(crate) fn claim(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    let account = ctx.sender_account()?;
    let mut check = load(ctx, id)?;
    if !named(ctx, id, account) {
        return Err(unnamed(id));
    }
    if check.state != State::Queued {
        return Err(wrong_state(format!(
            "check {id} is {}, not queued: read the check again and claim a queued check",
            check.state.word()
        )));
    }
    check.state = State::Running;
    check.claimant = Some(account);
    check.started = Some(ctx.env().height);
    QUEUED.remove(ctx, &id);
    CHECKS.put(ctx, &id, &check);
    report_commit_status(ctx, &check);
    Ok(())
}

pub(crate) fn report(
    ctx: &ExecCtx,
    id: u64,
    state: State,
    summary: String,
    log: Option<String>,
) -> Result<(), Error> {
    let account = ctx.sender_account()?;
    let mut check = load(ctx, id)?;
    let moot = matches!(state, State::Errored | State::Superseded);
    let unclaimed = check.state == State::Queued && moot;
    if check.state != State::Running && !unclaimed {
        return Err(wrong_state(format!(
            "check {id} is {}, not running: read the check again and report only its current running attempt",
            check.state.word()
        )));
    }
    // a running check's result is its claimant's to say: a reader of results trusts who ran it
    if check.state == State::Running && check.claimant != Some(account) {
        return Err(unauthorized(format!(
            "only the account that claimed check {id} reports how it ended"
        )));
    }
    if unclaimed && !named(ctx, id, account) {
        return Err(unnamed(id));
    }
    if unclaimed {
        QUEUED.remove(ctx, &id);
    }
    if matches!(state, State::Queued | State::Running) {
        return Err(invalid(
            "a report says how a check ended: passed, failed, errored or superseded",
        ));
    }
    check.state = state;
    check.reporter = Some(account);
    check.finished = Some(ctx.env().height);
    check.summary = summary;
    check.log = log;
    CHECKS.put(ctx, &id, &check);
    report_commit_status(ctx, &check);
    if state == State::Passed {
        bring_back_skipped(ctx, &check)?;
    }
    release(ctx, check.run)?;
    if matches!(state, State::Failed | State::Errored) {
        let run = RUNS
            .get(ctx, &check.run)?
            .ok_or_else(|| corrupt("r/", &check.run.to_be_bytes(), "a check's run is missing"))?;
        notify_failed(ctx, &run, &check);
    }
    Ok(())
}

fn supersede_earlier_runs(ctx: &ExecCtx, repo: &str, line: &[u8], why: &str) -> Result<(), Error> {
    let on = (repo.to_owned(), line.to_vec());
    for (_, _, run) in LINES.scan(ctx, LINES.prefix_of(&on))? {
        if KEEP_STARTED.has(ctx, &run) {
            KEEP_STARTED.remove(ctx, &run);
            let claimed = of_run(ctx, run)?
                .iter()
                .any(|check| check.started.is_some());
            if claimed {
                LINES.remove(ctx, &(repo.to_owned(), line.to_vec(), run));
                continue;
            }
        }
        for (_, id) in BY_RUN.scan(ctx, BY_RUN.prefix_of(&run))? {
            let mut check = load(ctx, id)?;
            if !matches!(check.state, State::Queued | State::Running | State::Waiting) {
                continue;
            }
            check.state = State::Superseded;
            check.finished = Some(ctx.env().height);
            check.summary = why.to_owned();
            QUEUED.remove(ctx, &id);
            CHECKS.put(ctx, &id, &check);
            report_commit_status(ctx, &check);
        }
        keep_newest_passed_outputs(ctx, run, &of_run(ctx, run)?)?;
        LINES.remove(ctx, &(repo.to_owned(), line.to_vec(), run));
    }
    Ok(())
}

fn superseding_ref(event: &Event) -> Option<Vec<u8>> {
    match event {
        Event::Push { reference } => Some(reference.clone()),
        Event::Preview { n } => Some(merge_line(*n)),
        Event::Dispatch { event_type } => Some(dispatch_line(event_type)),
        Event::Opened { n } | Event::Updated { n } => Some(change_line(*n)),
        Event::Manual => None,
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

fn answering_run(
    ctx: &ExecCtx,
    started: &Started,
    workflow: &str,
    payload: Option<&str>,
) -> Result<Option<u64>, Error> {
    let Some(payload) = payload else {
        return Ok(None);
    };
    let at = (started.repo.to_owned(), started.commit.to_owned());
    let mut newest_attempt: std::collections::BTreeMap<(u64, String), (u32, State)> =
        Default::default();
    for (_, _, id) in BY_COMMIT.scan(ctx, BY_COMMIT.prefix_of(&at))? {
        let check = load(ctx, id)?;
        let handed = check
            .job
            .env
            .iter()
            .find(|(name, _)| name == DISPATCH_PAYLOAD)
            .map(|(_, text)| text.as_str());
        if check.workflow != workflow || handed != Some(payload) {
            continue;
        }
        let newest = newest_attempt
            .entry((check.run, check.job.id.clone()))
            .or_insert((check.attempt, check.state));
        if check.attempt > newest.0 {
            *newest = (check.attempt, check.state);
        }
    }
    let mut answers: std::collections::BTreeMap<u64, bool> = Default::default();
    for ((run, _), (_, state)) in newest_attempt {
        let still_answers = matches!(
            state,
            State::Queued | State::Waiting | State::Running | State::Passed
        );
        *answers.entry(run).or_insert(true) &= still_answers;
    }
    for (run, still_answers) in answers {
        if still_answers
            && RUNS
                .get(ctx, &run)?
                .is_some_and(|row| row.event == started.event)
        {
            return Ok(Some(run));
        }
    }
    Ok(None)
}

fn branch(reference: &[u8]) -> String {
    let branch = String::from_utf8_lossy(reference);
    branch
        .strip_prefix("refs/heads/")
        .unwrap_or(&branch)
        .to_owned()
}

struct Red<'a> {
    word: &'a str,
    about: String,
    summary: &'a str,
    log: Option<&'a str>,
    message_id: String,
    group: String,
}

fn notify_failed(ctx: &ExecCtx, run: &RunRow, check: &CheckRow) {
    let room = branch_room(ctx, run);
    if told_by_forge_chat(ctx, run, room.as_deref()) {
        return;
    }
    let red = Red {
        word: check.state.word(),
        about: format!(
            "check {} (job {}, attempt {})",
            check.id, check.job.id, check.attempt
        ),
        summary: &check.summary,
        log: check.log.as_deref(),
        message_id: format!("actions-check-{}", check.id),
        group: format!("check {}", check.id),
    };
    tell_red(ctx, run, red, room);
}

fn notify_errored_run(ctx: &ExecCtx, run: &RunRow, error: &str) {
    let red = Red {
        word: State::Errored.word(),
        about: format!("run {}, before it queued a check", run.id),
        summary: error,
        log: None,
        message_id: format!("actions-run-{}", run.id),
        group: format!("run {}", run.id),
    };
    tell_red(ctx, run, red, branch_room(ctx, run));
}

fn tell_red(ctx: &ExecCtx, run: &RunRow, red: Red, room: Option<String>) {
    let Some(channel) = &run.notify else {
        return;
    };
    let place = match &run.event {
        Event::Push { reference } => branch(reference),
        Event::Dispatch { event_type } => format!("dispatch {event_type}"),
        Event::Opened { .. } | Event::Updated { .. } | Event::Preview { .. } | Event::Manual => {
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
    let room = room.unwrap_or_else(|| channel.to_owned());
    let post = conversations::Op::Notify {
        at: conversations::Address::of(chat::room(&room)),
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

fn branch_room(ctx: &ExecCtx, run: &RunRow) -> Option<String> {
    let Event::Push { reference } = &run.event else {
        return None;
    };
    let asked = forge_chat::Query::BranchRoom {
        branch: branch(reference),
    };
    match ctx.query::<forge_chat::Query, forge_chat::Reply>(forge_chat::PROGRAM, &asked) {
        Ok(forge_chat::Reply::BranchRoom(room)) => room,
        _ => None,
    }
}

fn told_by_forge_chat(ctx: &ExecCtx, run: &RunRow, room: Option<&str>) -> bool {
    let Some(room) = room else {
        return false;
    };
    let Ok(account) = sessions_contract::own_account(ctx) else {
        return false;
    };
    let asked = forge_chat::Query::StatusRoom {
        repo: run.repo.clone(),
        commit: run.commit.clone(),
        reporter: Principal::Account(account),
    };
    match ctx.query::<forge_chat::Query, forge_chat::Reply>(forge_chat::PROGRAM, &asked) {
        Ok(forge_chat::Reply::StatusRoom(told_in)) => told_in.as_deref() == Some(room),
        _ => false,
    }
}

fn log_link(log: &str) -> Option<String> {
    if log.contains("://") {
        return Some(log.to_owned());
    }
    let path: Vec<&str> = log.split('/').filter(|part| !part.is_empty()).collect();
    ducklink::path("files", &path)
}

pub(crate) fn rerun(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    ctx.sender_account()?;
    let check = load(ctx, id)?;
    if matches!(check.state, State::Queued | State::Waiting) {
        return Err(wrong_state(format!(
            "check {id} is still {}: wait for it to end before rerunning it",
            check.state.word()
        )));
    }
    let run = RUNS
        .get(ctx, &check.run)?
        .ok_or_else(|| corrupt("r/", &check.run.to_be_bytes(), "a check's run is missing"))?;
    let checks = of_run(ctx, check.run)?;
    queue_again(ctx, &run, &checks, &check)
}

// The check's job queued as its next attempt, asking, needing and naming what the check did.
fn queue_again(
    ctx: &ExecCtx,
    run: &RunRow,
    checks: &[CheckRow],
    check: &CheckRow,
) -> Result<(), Error> {
    let newest_attempt_of_job = checks
        .iter()
        .filter(|other| other.job.id == check.job.id)
        .map(|other| other.attempt)
        .fold(check.attempt, u32::max);
    let attempt = newest_attempt_of_job
        .checked_add(1)
        .ok_or_else(|| Error::new(code::EXHAUSTED, "attempts exhausted"))?;
    let planned = Planned {
        job: check.job.clone(),
        asks: ASKS.get(ctx, &check.id)?.unwrap_or_default(),
        needs: NEEDS.get(ctx, &check.id)?.unwrap_or_default(),
        runners: NAMED.get(ctx, &check.id)?.unwrap_or_default(),
    };
    queue(ctx, run, planned, attempt)
}

// A passed attempt of a job brings back each job of its run whose newest attempt it had skipped:
// a next attempt of each, waiting on the newest attempts of what it needs as a rerun does.
fn bring_back_skipped(ctx: &ExecCtx, passed: &CheckRow) -> Result<(), Error> {
    let checks = of_run(ctx, passed.run)?;
    let newest = |check: &CheckRow| {
        checks
            .iter()
            .all(|other| other.job.id != check.job.id || other.attempt <= check.attempt)
    };
    let mut skipped = Vec::new();
    for check in checks.iter().filter(|check| check.state == State::Skipped) {
        let needs = NEEDS.get(ctx, &check.id)?.unwrap_or_default();
        if newest(check) && needs.contains(&passed.job.id) {
            skipped.push(check);
        }
    }
    if skipped.is_empty() {
        return Ok(());
    }
    let run = RUNS
        .get(ctx, &passed.run)?
        .ok_or_else(|| corrupt("r/", &passed.run.to_be_bytes(), "a check's run is missing"))?;
    for check in skipped {
        queue_again(ctx, &run, &checks, check)?;
    }
    Ok(())
}

// The files a running check produced, as a runner says: who said so is kept with them.
pub(crate) fn outputs(ctx: &ExecCtx, id: u64, files: Vec<Output>) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    let check = load(ctx, id)?;
    if check.state != State::Running {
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
    let run = RUNS
        .get(ctx, &check.run)?
        .ok_or_else(|| corrupt("r/", &check.run.to_be_bytes(), "a check's run is missing"))?;
    for output in &files {
        ctx.blob_hold_on(
            output.blob,
            output_line(run.id, &check.job.id, &output.path),
        )?;
    }
    HOLDING_OUTPUTS_BY_LANE.insert(ctx, &(lane(&run), run.id));
    OUTPUTS.put(ctx, &id, &OutputsRow { by, files });
    Ok(())
}

fn lane(run: &RunRow) -> Vec<u8> {
    abi::encode(&(run.repo.as_str(), run.workflow.as_str(), &run.event))
}

fn lines_of_run(run: u64) -> Vec<u8> {
    [RUN_OUTPUT_LINE, &run.to_be_bytes()].concat()
}

fn output_line(run: u64, job: &str, path: &str) -> Vec<u8> {
    [lines_of_run(run), abi::encode(&(job, path))].concat()
}

pub(crate) fn release_old_outputs(ctx: &ExecCtx) -> Result<(), Error> {
    ctx.blob_release_lines(LANE_OUTPUT_LINE);
    Ok(())
}

pub(crate) fn migrate(ctx: &ExecCtx, limit: u32) -> Result<(), Error> {
    let limits = TIME_LIMITS.batch(ctx, None, u64::from(limit))?;
    for (check, _) in &limits.rows {
        TIME_LIMITS.remove(ctx, check);
    }
    ctx.set_return_data(::program::abi::encode(&(limits.rows.len() as u32)));
    Ok(())
}

fn load(ctx: &QueryCtx, id: u64) -> Result<CheckRow, Error> {
    CHECKS
        .get(ctx, &id)?
        .ok_or_else(|| not_found(format!("no check {id}")))
}

pub(crate) fn check(ctx: &QueryCtx, id: u64) -> Result<Option<CheckRow>, Error> {
    CHECKS.get(ctx, &id)
}

pub(crate) fn asks(ctx: &QueryCtx, id: u64) -> Result<Option<Asks>, Error> {
    ASKS.get(ctx, &id)
}

pub(crate) fn checks(
    ctx: &QueryCtx,
    repo: &str,
    commit: &str,
    page: &PageRequest,
) -> Result<PageResponse<CheckRow>, Error> {
    let commit = (repo.to_owned(), commit.to_owned());
    BY_COMMIT
        .range_of(ctx, &commit, page)?
        .try_map(|(_, _, id)| load(ctx, id))
}

pub(crate) fn queued(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<CheckRow>, Error> {
    QUEUED.range(ctx, page)?.try_map(|id| load(ctx, id))
}

pub(crate) fn run(ctx: &QueryCtx, id: u64) -> Result<Option<RunRow>, Error> {
    RUNS.get(ctx, &id)
}

pub(crate) fn runs(
    ctx: &QueryCtx,
    repo: &str,
    event: &Event,
    page: &PageRequest,
) -> Result<PageResponse<RunRow>, Error> {
    let event = (repo.to_owned(), abi::encode(event));
    BY_EVENT.range_of(ctx, &event, page)?.try_map(|(_, _, id)| {
        RUNS.get(ctx, &id)?
            .ok_or_else(|| corrupt("r/", &id.to_be_bytes(), "an indexed run is missing"))
    })
}

pub(crate) fn runners(
    ctx: &QueryCtx,
    page: &PageRequest,
) -> Result<PageResponse<RunnerRow>, Error> {
    Ok(RUNNERS.range(ctx, page)?.map(|(_, runner)| runner))
}

pub(crate) fn needs(ctx: &QueryCtx, id: u64) -> Result<Vec<Need>, Error> {
    let met = MET.get(ctx, &id)?.unwrap_or_default();
    let needs = NEEDS
        .get(ctx, &id)?
        .unwrap_or_default()
        .into_iter()
        .map(|job| {
            let check = met
                .iter()
                .find(|need| need.job == job)
                .and_then(|need| need.check);
            Need { job, check }
        });
    Ok(needs.collect())
}

pub(crate) fn outputs_of(ctx: &QueryCtx, id: u64) -> Result<Option<OutputsRow>, Error> {
    OUTPUTS.get(ctx, &id)
}
