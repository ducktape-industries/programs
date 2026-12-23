//! A check run on a compute machine: booked when actions offers it, run the block after, claimed,
//! and asked of compute as one run whose events `heard` takes alone: it keeps the run's progress,
//! stops a run whose check no longer runs, and finishes the check at its end.
use ::program::{
    Cause, Ctx, Error, QueryCtx, code, decoded, invalid, unauthorized, unexpected_reply,
    wrong_state,
};
use std::num::NonZeroU32;

use actions_contract::{CheckRow, Output, PageRequest, State};
use scheduler_contract::Schedule as _;
use store::Map;

use crate::{Config, Event, LogRead, Op, PROGRAM, PodRow, Progress, RunRow};

pub(crate) const OFFERED: Map<u64, u64> = Map::new("o/");
pub(crate) const RUNS: Map<u64, RunRow> = Map::new("runs/");
pub(crate) const PODS: Map<u64, PodRow> = Map::new("held/");
pub(crate) const STARTED: Map<u64, u64> = Map::new("started/");
pub(crate) const ON_A_MACHINE: Map<u64, u64> = Map::new("on-a-machine/");
pub(crate) const PROGRESS: Map<u64, Progress> = Map::new("progress/");

struct Ending {
    state: State,
    summary: String,
    log: Option<String>,
}

impl Ending {
    fn errored(summary: String) -> Ending {
        Ending {
            state: State::Errored,
            summary,
            log: None,
        }
    }
}

pub(crate) async fn offered(ctx: Ctx, check: u64) -> Result<(), Error> {
    ctx.sent_by(actions_contract::PROGRAM)?;
    if OFFERED.has(&ctx, &check) {
        return Ok(());
    }
    OFFERED.put(&ctx, &check, &ctx.env().time);
    let own = ctx.env().program.clone();
    let next = ctx.env().height + 1;
    ctx.schedule(next, own, &Op::Run { check }).await?;
    Ok(())
}

fn scheduled_by_self(ctx: &Ctx) -> Result<(), Error> {
    let own = ctx.env().program.clone();
    let scheduled = matches!(ctx.env().cause, Cause::Scheduled { .. });
    if !scheduled || ctx.env().sending_program()? != own {
        return Err(unauthorized(
            "a check runs in this program's own scheduled run",
        ));
    }
    Ok(())
}

pub(crate) async fn run(ctx: Ctx, check: u64) -> Result<(), Error> {
    scheduled_by_self(&ctx)?;
    if !OFFERED.has(&ctx, &check) {
        return Err(wrong_state(format!(
            "check {check} was not offered to this runner"
        )));
    }
    OFFERED.remove(&ctx, &check);
    let row = match check_row(&ctx, check) {
        Ok(row) => row,
        Err(refused) => {
            report(&ctx, check, Ending::errored(refused.message)).await;
            return Ok(());
        }
    };
    if row.state != State::Queued {
        return Ok(());
    }
    settle(&ctx).await?;
    let asked = match asked_run(&ctx, &row) {
        Ok(asked) => asked,
        Err(why) => {
            report(&ctx, check, Ending::errored(why)).await;
            return Ok(());
        }
    };
    PODS.put(&ctx, &check, &PodRow { run: None });
    let claim = actions_contract::Op::Claim { check };
    if let Err(refused) = ctx
        .call_raw(actions_contract::PROGRAM, abi::encode(&claim))
        .await
    {
        PODS.remove(&ctx, &check);
        if refused.code != code::WRONG_STATE {
            let why = format!("the claim was refused: {}", refused.message);
            report(&ctx, check, Ending::errored(why)).await;
        }
        return Ok(());
    }
    let kept = RunRow {
        check,
        run: None,
        block_ms: 0,
        every: 0,
    };
    RUNS.put(&ctx, &check, &kept);
    supersede_earlier_attempts(&ctx, &row).await;
    let ran = ctx.call_raw(compute::PROGRAM, abi::encode(&asked)).await;
    if let Err(refused) = ran
        && PODS.has(&ctx, &check)
    {
        let why = format!("its run ended unheard: {}", refused.message);
        finish(&ctx, check, Ending::errored(why)).await;
    }
    Ok(())
}

fn asked_run(ctx: &QueryCtx, check: &CheckRow) -> Result<compute::Op, String> {
    let needed = needed(ctx, check.id)?;
    let config = config(ctx).map_err(|refused| refused.message)?;
    let cache = line_for(&job_name(check), &config.lines, |line| {
        holds(ctx, check, line)
    });
    let body = run_body(check, needed, cache);
    let want = config.want_for(&check.job.runs_on);
    Ok(compute::Op::Run {
        body: body.written(),
        want,
        every: 0,
        keep: kept_at(ctx, check),
        deliver: crate::heard_as(check.id),
        wait: None,
        unclaimed: None,
    })
}

fn config(ctx: &QueryCtx) -> Result<Config, Error> {
    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
    let asked = ::programs_contract::Query::Program(ctx.env().program.clone());
    match ctx
        .query::<::programs_contract::Query, ::programs_contract::Reply>(programs.clone(), &asked)?
    {
        ::programs_contract::Reply::Program {
            entry: Some(entry), ..
        } => decoded(PROGRAM, "Config", &entry.params),
        ::programs_contract::Reply::Program { entry: None, .. } => Ok(Config::default()),
        other => Err(unexpected_reply(&programs, "Program", &other)),
    }
}

pub(crate) async fn register(ctx: Ctx) -> Result<(), Error> {
    let labels = config(&ctx)?.registered();
    if labels.is_empty() {
        return Err(invalid(
            "the params name no labels, and registering none would take this runner off actions",
        ));
    }
    let register = actions_contract::Op::Register {
        labels,
        deliver: crate::offered_as(),
    };
    ctx.call_raw(actions_contract::PROGRAM, abi::encode(&register))
        .await?;
    Ok(())
}

pub(crate) async fn sweep(ctx: Ctx) -> Result<(), Error> {
    settle(&ctx).await
}

pub(crate) fn migrate(ctx: &Ctx, limit: u32) -> Result<(), Error> {
    let started = STARTED.batch(ctx, None, u64::from(limit))?;
    for (check, _) in &started.rows {
        STARTED.remove(ctx, check);
    }
    ctx.set_return_data(abi::encode(&(started.rows.len() as u32)));
    Ok(())
}

async fn settle(ctx: &Ctx) -> Result<(), Error> {
    for (check, held) in PODS.all(ctx)? {
        swept(ctx, check, &held).await;
    }
    Ok(())
}

async fn swept(ctx: &Ctx, check: u64, held: &PodRow) {
    let Ok(found) = check_row(ctx, check) else {
        return;
    };
    if found.state != State::Running {
        stop(ctx, held).await;
        let_go(ctx, check);
        return;
    }
    let newest = checks_of_commit(ctx, &found)
        .unwrap_or_default()
        .into_iter()
        .filter(|other| same_job(other, &found))
        .max_by_key(|other| other.attempt);
    if let Some(newest) = newest.filter(|newest| newest.attempt > found.attempt) {
        retire_superseded_check(ctx, &found, held, &newest).await;
    }
}

async fn supersede_earlier_attempts(ctx: &Ctx, by: &CheckRow) {
    let earlier: Vec<CheckRow> = checks_of_commit(ctx, by)
        .unwrap_or_default()
        .into_iter()
        .filter(|other| same_job(other, by) && other.attempt < by.attempt)
        .collect();
    for check in earlier {
        if let Ok(Some(held)) = PODS.get(ctx, &check.id) {
            retire_superseded_check(ctx, &check, &held, by).await;
        }
    }
}

async fn retire_superseded_check(ctx: &Ctx, check: &CheckRow, held: &PodRow, by: &CheckRow) {
    stop(ctx, held).await;
    let log = Some(log_at(ctx, check));
    let_go(ctx, check.id);
    if check.state == State::Running {
        let why = format!("superseded by check {} (attempt {})", by.id, by.attempt);
        let superseded = Ending {
            state: State::Superseded,
            summary: why,
            log,
        };
        report(ctx, check.id, superseded).await;
    }
}

fn same_job(one: &CheckRow, other: &CheckRow) -> bool {
    one.run == other.run && one.job.id == other.job.id
}

async fn finish(ctx: &Ctx, check: u64, ending: Ending) {
    let_go(ctx, check);
    report(ctx, check, ending).await;
}

fn let_go(ctx: &Ctx, check: u64) {
    PODS.remove(ctx, &check);
    ON_A_MACHINE.remove(ctx, &check);
    PROGRESS.remove(ctx, &check);
}

async fn stop(ctx: &Ctx, held: &PodRow) {
    if let Some(id) = held.run {
        stop_run(ctx, id).await;
    }
}

async fn stop_run(ctx: &Ctx, id: u64) {
    let cancel = compute::Op::Cancel { id };
    let _ = ctx.call_raw(compute::PROGRAM, abi::encode(&cancel)).await;
}

fn check_row(ctx: &QueryCtx, id: u64) -> Result<CheckRow, Error> {
    let asked = actions_contract::Query::Check { id };
    match ctx.query::<actions_contract::Query, actions_contract::Reply>(
        actions_contract::PROGRAM,
        &asked,
    )? {
        actions_contract::Reply::Check(Some(row)) => Ok(row),
        actions_contract::Reply::Check(None) => {
            Err(wrong_state(format!("actions holds no check {id}")))
        }
        other => Err(unexpected_reply(actions_contract::PROGRAM, "Check", &other)),
    }
}

fn checks_of_commit(ctx: &QueryCtx, check: &CheckRow) -> Result<Vec<CheckRow>, Error> {
    let asked = actions_contract::Query::Checks {
        repo: check.repo.clone(),
        commit: check.commit.clone(),
        page: PageRequest::every(),
    };
    match ctx.query::<actions_contract::Query, actions_contract::Reply>(
        actions_contract::PROGRAM,
        &asked,
    )? {
        actions_contract::Reply::Checks(page) => Ok(page.items),
        other => Err(unexpected_reply(
            actions_contract::PROGRAM,
            "Checks",
            &other,
        )),
    }
}

async fn ended(ctx: &Ctx, check: u64, said: compute::Ended) -> Ending {
    let row = match check_row(ctx, check) {
        Ok(row) => row,
        Err(refused) => return Ending::errored(refused.message),
    };
    let mut state = match said.outcome {
        compute::Outcome::Passed => State::Passed,
        compute::Outcome::Failed => State::Failed,
        compute::Outcome::Errored | compute::Outcome::Cancelled => State::Errored,
    };
    let mut summary = said.line;
    let log = (said.kept.is_some()).then(|| log_at(ctx, &row));
    if log.is_none() && state == State::Passed {
        state = State::Errored;
    }
    let outputs = said.outputs.unwrap_or_default();
    if !outputs.is_empty()
        && let Err(why) = record(ctx, check, outputs).await
    {
        summary.push_str(&format!("; the outputs were not recorded: {why}"));
        if state == State::Passed {
            state = State::Errored;
        }
    }
    Ending {
        state,
        summary,
        log,
    }
}

fn run_body(
    check: &CheckRow,
    needed: Vec<compute::Input>,
    cache: Option<compute::Cache>,
) -> compute::Body {
    let checkout = compute::Forge {
        repo: check.repo.clone(),
        commit: check.commit.clone(),
        depth: Some(NonZeroU32::MIN),
        target: None,
    };
    let mut inputs = vec![compute::Input {
        path: check.repo.clone(),
        source: compute::Source::Forge(checkout),
    }];
    for input in &check.job.inputs {
        let file = compute::File {
            path: input.files.clone(),
            snapshot: None,
        };
        inputs.push(compute::Input {
            path: input.path.clone(),
            source: compute::Source::Files(file),
        });
    }
    inputs.extend(needed);
    let script = script(&check.repo, &check.job.steps);
    compute::Body {
        label: Some(label(check)),
        toolchain: Some(check.job.image.clone()).filter(|image| !image.is_empty()),
        command: vec!["sh".to_owned(), "-c".to_owned(), script],
        env: check.job.env.iter().cloned().collect(),
        workdir: None,
        inputs,
        keep: compute::Keep {
            outputs: Some(compute::Outputs::Blobs),
            kind: None,
        },
        cache,
        ahead: None,
    }
}

pub(crate) fn line_for(
    job: &str,
    lines: &[String],
    holds: impl Fn(&str) -> bool,
) -> Option<compute::Cache> {
    let holding = lines.iter().find(|line| holds(line.as_str()));
    let line = holding.or(lines.first())?;
    Some(compute::Cache {
        line: format!("{job} {line}"),
        writes: holding.is_some(),
    })
}

fn holds(ctx: &QueryCtx, check: &CheckRow, reference: &str) -> bool {
    let asked = forge_contract::Query::Compare {
        repo: check.repo.clone(),
        from: forge_contract::Revision::Oid(check.commit.clone()),
        into: forge_contract::Revision::Ref(reference.as_bytes().to_vec()),
    };
    let compared =
        ctx.query::<forge_contract::Query, forge_contract::Reply>(forge_contract::PROGRAM, &asked);
    matches!(compared, Ok(forge_contract::Reply::Compare { comparison, .. }) if comparison.ahead == 0)
}

fn label(check: &CheckRow) -> String {
    format!("check {} {}", check.id, job_name(check))
}

fn job_name(check: &CheckRow) -> String {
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

fn kept_at(ctx: &QueryCtx, check: &CheckRow) -> String {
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

fn log_at(ctx: &QueryCtx, check: &CheckRow) -> String {
    format!("{}/log", kept_at(ctx, check))
}

// Every output the run put as a blob, recorded on the check by its path under `$OUT`, its blob
// and its size, where a check that needs this job finds it (`actions_contract::Query::Outputs`).
async fn record(ctx: &Ctx, check: u64, outputs: Vec<compute::Put>) -> Result<(), String> {
    let kept = outputs.into_iter().map(|output| Output {
        path: output.path,
        blob: output.blob.0,
        size: output.size,
    });
    let files = kept.collect();
    let said = actions_contract::Op::Outputs { check, files };
    ctx.call_raw(actions_contract::PROGRAM, abi::encode(&said))
        .await
        .map(|_| ())
        .map_err(|refused| refused.message)
}

// What the jobs a check needs produced, each a blob input at `needs/<job>/<path>` of its run's
// work tree.
fn needed(ctx: &QueryCtx, check: u64) -> Result<Vec<compute::Input>, String> {
    let asked = actions_contract::Query::Needs { check };
    let needs = match ctx.query::<actions_contract::Query, actions_contract::Reply>(
        actions_contract::PROGRAM,
        &asked,
    ) {
        Ok(actions_contract::Reply::Needs(needs)) => needs,
        Ok(other) => {
            return Err(unexpected_reply(actions_contract::PROGRAM, "Needs", &other).message);
        }
        Err(refused) => return Err(refused.message),
    };
    let mut inputs = Vec::new();
    for need in needs {
        let Some(met) = need.check else {
            return Err(format!("needs `{}`, which no passed check met", need.job));
        };
        let asked = actions_contract::Query::Outputs { check: met };
        let files = match ctx.query::<actions_contract::Query, actions_contract::Reply>(
            actions_contract::PROGRAM,
            &asked,
        ) {
            Ok(actions_contract::Reply::Outputs(row)) => {
                row.map(|row| row.files).unwrap_or_default()
            }
            Ok(other) => {
                return Err(unexpected_reply(actions_contract::PROGRAM, "Outputs", &other).message);
            }
            Err(refused) => return Err(refused.message),
        };
        for file in files {
            let path = placed(&need.job, &file.path)?;
            let source = compute::Source::Blob(compute::Id(file.blob));
            inputs.push(compute::Input { path, source });
        }
    }
    Ok(inputs)
}

// Where a needed output goes, `needs/<job>/<path>`; refused when the job or the path would leave
// that folder.
fn placed(job: &str, path: &str) -> Result<String, String> {
    let plain = |part: &str| !part.is_empty() && part != "." && part != "..";
    match plain(job) && !job.contains('/') && path.split('/').all(plain) {
        true => Ok(format!("needs/{job}/{path}")),
        false => Err(format!(
            "check output {path:?} of `{job}` would land outside needs/{job}"
        )),
    }
}

async fn report(ctx: &Ctx, check: u64, ending: Ending) {
    let report = actions_contract::Op::Report {
        check,
        state: ending.state,
        summary: ending.summary,
        log: ending.log,
    };
    let _ = ctx
        .call_raw(actions_contract::PROGRAM, abi::encode(&report))
        .await;
}

pub(crate) async fn heard(ctx: &Ctx, check: u64, event: Event) -> Result<(), Error> {
    ctx.sent_by(compute::PROGRAM)?;
    let told = compute::Told::read(&event.data);
    let ends = matches!(
        told,
        Ok(Some(compute::Told::Ended(_) | compute::Told::Refused(_)))
    );
    let held = PODS.get(ctx, &check)?;
    let Some(mut held) = held.filter(|held| held.run.is_none_or(|run| run == event.id)) else {
        if !ends {
            stop_run(ctx, event.id).await;
        }
        return Ok(());
    };
    if held.run.is_none() {
        held.run = Some(event.id);
        PODS.put(ctx, &check, &held);
        if let Some(mut row) = RUNS.get(ctx, &check)? {
            row.run = Some(event.id);
            RUNS.put(ctx, &check, &row);
        }
    }
    let off_a_machine = match &told {
        Ok(Some(compute::Told::Note(note))) => note.accepted.is_some() || note.requeued.is_some(),
        _ => false,
    };
    if off_a_machine {
        ON_A_MACHINE.remove(ctx, &check);
    } else if ON_A_MACHINE.get(ctx, &check)?.is_none() {
        ON_A_MACHINE.put(ctx, &check, &event.id);
    }
    match told {
        Ok(Some(compute::Told::Ended(said))) => {
            let ending = ended(ctx, check, said).await;
            finish(ctx, check, ending).await;
        }
        Ok(Some(compute::Told::Refused(said))) => {
            finish(ctx, check, Ending::errored(said.error)).await;
        }
        Err(why) => {
            stop(ctx, &held).await;
            finish(ctx, check, Ending::errored(why)).await;
        }
        Ok(told) => {
            if let Some(compute::Told::Alive(compute::Alive { log: Some(log), .. })) = told {
                let (height, time) = (ctx.env().height, ctx.env().time);
                let log = LogRead::Read {
                    bytes: log.bytes,
                    line: log.line,
                };
                PROGRESS.put(ctx, &check, &Progress { height, time, log });
            }
            let running = check_row(ctx, check).is_ok_and(|row| row.state == State::Running);
            if !running {
                stop(ctx, &held).await;
            }
        }
    }
    Ok(())
}
