//! A check run on a compute machine: booked when actions offers it, run the block after, claimed,
//! and asked of compute as one run whose events `heard` takes alone: it keeps the run's progress,
//! stops a run whose check no longer runs or ran past its limit, and finishes the check at its end.
use ::program::{
    BlobId, Cause, Ctx, Error, QueryCtx, code, decoded, invalid, unauthorized, unexpected_reply,
    wrong_state,
};
use actions::{CheckRow, Output, PageRequest, State};
use serde_json::{Value, json};
use store::{Item, Map, Set};

use crate::{Config, Event, LogRead, Op, PROGRAM, PodRow, Progress, RunRow};

pub(crate) const OFFERED: Map<u64, u64> = Map::new("o/");
pub(crate) const RUNS: Map<u64, RunRow> = Map::new("runs/");
pub(crate) const PODS: Map<u64, PodRow> = Map::new("held/");
pub(crate) const WAITING: Set<u64> = Set::new("w/");
pub(crate) const CONCURRENT: Item<u64> = Item::new("concurrent");
pub(crate) const SWEEP_AT: Item<u64> = Item::new("sweep-at");
pub(crate) const STARTED: Map<u64, u64> = Map::new("started/");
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

struct Asked {
    op: compute::Op,
    every: u64,
}

pub(crate) async fn offered(ctx: Ctx, check: u64) -> Result<(), Error> {
    ctx.env().sent_by(actions::PROGRAM)?;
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
    let Some(offered) = OFFERED.get(&ctx, &check)? else {
        return Err(wrong_state(format!(
            "check {check} was not offered to this runner"
        )));
    };
    OFFERED.remove(&ctx, &check);
    WAITING.remove(&ctx, &check);
    let row = match check_row(&ctx, check) {
        Ok(row) => row,
        Err(refused) => {
            report(&ctx, check, Ending::errored(refused.message)).await;
            retry_waiting_next_block(&ctx).await;
            return Ok(());
        }
    };
    if row.state != State::Queued {
        retry_waiting_next_block(&ctx).await;
        return Ok(());
    }
    let block_ms = ctx.env().time.saturating_sub(offered);
    settle(&ctx).await?;
    let taken = runs_held(&ctx, &row);
    let free = concurrent(&ctx)?.saturating_sub(taken);
    let ahead = waiting_ahead_of(&ctx, &row)?;
    if ahead.len() as u64 >= free {
        WAITING.insert(&ctx, &check);
        let unbooked = ahead.iter().any(|older| !OFFERED.has(&ctx, older));
        if free > 0 && unbooked {
            book_sweep(&ctx).await;
        }
        return Ok(());
    }
    let asked = match asked_run(&ctx, &row, block_ms) {
        Ok(asked) => asked,
        Err(why) => {
            report(&ctx, check, Ending::errored(why)).await;
            retry_waiting_next_block(&ctx).await;
            return Ok(());
        }
    };
    PODS.put(&ctx, &check, &PodRow { run: None });
    let claim = actions::Op::Claim { check };
    if let Err(refused) = ctx.call_raw(actions::PROGRAM, abi::encode(&claim)).await {
        PODS.remove(&ctx, &check);
        if refused.code != code::WRONG_STATE {
            let why = format!("the claim was refused: {}", refused.message);
            report(&ctx, check, Ending::errored(why)).await;
        }
        retry_waiting_next_block(&ctx).await;
        return Ok(());
    }
    STARTED.put(&ctx, &check, &ctx.env().time);
    let kept = RunRow {
        check,
        run: None,
        block_ms,
        every: asked.every,
    };
    RUNS.put(&ctx, &check, &kept);
    if supersede_earlier_attempts(&ctx, &row).await {
        retry_waiting_next_block(&ctx).await;
    }
    let ran = ctx.call_raw(compute::PROGRAM, abi::encode(&asked.op)).await;
    if let Err(refused) = ran
        && PODS.has(&ctx, &check)
    {
        let why = format!("its run ended unheard: {}", refused.message);
        finish(&ctx, check, Ending::errored(why)).await;
    }
    Ok(())
}

fn asked_run(ctx: &QueryCtx, check: &CheckRow, block_ms: u64) -> Result<Asked, String> {
    let needed = needed(ctx, check.id)?;
    let body = serde_json::to_vec(&run_body(check, needed)).map_err(|error| error.to_string())?;
    let want = config(ctx)
        .map_err(|refused| refused.message)?
        .want_for(&check.job.runs_on);
    let every = alive_every(block_ms)?;
    let op = compute::Op::Run {
        body,
        want,
        every: every.saturating_mul(1000),
        keep: kept_at(ctx, check),
        deliver: crate::heard_as(check.id),
        wait: None,
        unclaimed: None,
    };
    Ok(Asked { op, every })
}

pub(crate) fn concurrent(ctx: &QueryCtx) -> Result<u64, Error> {
    Ok(CONCURRENT.get(ctx)?.unwrap_or(1))
}

fn config(ctx: &QueryCtx) -> Result<Config, Error> {
    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
    let asked = ::programs::Query::Program(ctx.env().program.clone());
    match ctx.query::<::programs::Query, ::programs::Reply>(programs.clone(), &asked)? {
        ::programs::Reply::Program {
            entry: Some(entry), ..
        } => decoded(PROGRAM, "Config", &entry.params),
        ::programs::Reply::Program { entry: None, .. } => Ok(Config::default()),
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
    let register = actions::Op::Register {
        labels,
        deliver: crate::offered_as(),
    };
    ctx.call_raw(actions::PROGRAM, abi::encode(&register))
        .await?;
    Ok(())
}

pub(crate) async fn set_concurrent(ctx: Ctx, most: u64) -> Result<(), Error> {
    ::programs::by_the_vote_or_the_names_holder(&ctx, "sets how many runs it holds at once")?;
    if most == 0 {
        return Err(invalid(
            "a runner holds at least one run at once, or it runs no check",
        ));
    }
    CONCURRENT.put(&ctx, &most);
    room_changed(&ctx).await;
    Ok(())
}

fn waiting_ahead_of(ctx: &Ctx, check: &CheckRow) -> Result<Vec<u64>, Error> {
    let mut queued = Vec::new();
    for id in WAITING.all(ctx)? {
        match check_row(ctx, id) {
            Ok(other) if other.state == State::Queued => queued.push(other),
            _ => WAITING.remove(ctx, &id),
        }
    }
    let place = |row: &CheckRow| (row.queued, row.id);
    let own = place(check);
    Ok(queued
        .iter()
        .filter(|other| place(other) < own)
        .map(|other| other.id)
        .collect())
}

fn runs_held(ctx: &QueryCtx, check: &CheckRow) -> u64 {
    let held = PODS
        .all(ctx)
        .unwrap_or_default()
        .into_iter()
        .filter(|(id, _)| match check_row(ctx, *id) {
            Ok(other) => {
                other.state == State::Running
                    && !(same_job(&other, check) && other.attempt < check.attempt)
            }
            Err(_) => true,
        });
    held.count() as u64
}

async fn book_sweep(ctx: &Ctx) {
    let height = ctx.env().height;
    let booked = SWEEP_AT.get(ctx).ok().flatten();
    if booked.is_some_and(|at| at > height) {
        return;
    }
    let at = height.saturating_add(compute::DEFAULT_WAIT);
    let own = ctx.env().program.clone();
    if ctx.schedule(at, own, &Op::Sweep).await.is_ok() {
        SWEEP_AT.put(ctx, &at);
    }
}

pub(crate) fn still_waiting(ctx: &QueryCtx) -> Result<Vec<u64>, Error> {
    let queued = |id: &u64| check_row(ctx, *id).map_or(true, |row| row.state == State::Queued);
    let unbooked = |id: &u64| !OFFERED.has(ctx, id);
    Ok(WAITING
        .all(ctx)?
        .into_iter()
        .filter(unbooked)
        .filter(queued)
        .collect())
}

pub(crate) async fn sweep(ctx: Ctx) -> Result<(), Error> {
    settle(&ctx).await?;
    room_changed(&ctx).await;
    Ok(())
}

async fn settle(ctx: &Ctx) -> Result<(), Error> {
    let mut freed = false;
    for (check, held) in PODS.all(ctx)? {
        freed |= swept(ctx, check, &held).await;
    }
    if freed {
        room_changed(ctx).await;
    }
    Ok(())
}

async fn swept(ctx: &Ctx, check: u64, held: &PodRow) -> bool {
    let Ok(found) = check_row(ctx, check) else {
        return false;
    };
    if found.state != State::Running {
        stop(ctx, held).await;
        let_go(ctx, check);
        return true;
    }
    if held.run.is_none()
        && let Some((minutes, ran)) = overdue(ctx, check)
    {
        let summary = format!(
            "waited {} s for a machine, past the job's time limit (timeout-minutes = {minutes})",
            ran / 1000
        );
        let ending = Ending {
            state: State::Failed,
            summary,
            log: None,
        };
        let_go(ctx, check);
        report(ctx, check, ending).await;
        return true;
    }
    let newest = checks_of_commit(ctx, &found)
        .unwrap_or_default()
        .into_iter()
        .filter(|other| same_job(other, &found))
        .max_by_key(|other| other.attempt);
    match newest.filter(|newest| newest.attempt > found.attempt) {
        Some(newest) => {
            retire_superseded_check(ctx, &found, held, &newest).await;
            true
        }
        None => false,
    }
}

async fn supersede_earlier_attempts(ctx: &Ctx, by: &CheckRow) -> bool {
    let earlier: Vec<CheckRow> = checks_of_commit(ctx, by)
        .unwrap_or_default()
        .into_iter()
        .filter(|other| same_job(other, by) && other.attempt < by.attempt)
        .collect();
    let mut retired = false;
    for check in earlier {
        if let Ok(Some(held)) = PODS.get(ctx, &check.id) {
            retire_superseded_check(ctx, &check, &held, by).await;
            retired = true;
        }
    }
    retired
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
    room_changed(ctx).await;
}

fn let_go(ctx: &Ctx, check: u64) {
    PODS.remove(ctx, &check);
    STARTED.remove(ctx, &check);
    PROGRESS.remove(ctx, &check);
}

async fn room_changed(ctx: &Ctx) {
    retry_waiting_next_block(ctx).await;
}

async fn retry_waiting_next_block(ctx: &Ctx) {
    let Ok(waiting) = WAITING.all(ctx) else {
        return;
    };
    let own = ctx.env().program.clone();
    let (at, time) = (ctx.env().height + 1, ctx.env().time);
    for check in waiting {
        if OFFERED.has(ctx, &check) {
            continue;
        }
        if ctx
            .schedule(at, own.clone(), &Op::Run { check })
            .await
            .is_ok()
        {
            OFFERED.put(ctx, &check, &time);
        }
    }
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
    let asked = actions::Query::Check { id };
    match ctx.query::<actions::Query, actions::Reply>(actions::PROGRAM, &asked)? {
        actions::Reply::Check(Some(row)) => Ok(row),
        actions::Reply::Check(None) => Err(wrong_state(format!("actions holds no check {id}"))),
        other => Err(unexpected_reply(actions::PROGRAM, "Check", &other)),
    }
}

fn checks_of_commit(ctx: &QueryCtx, check: &CheckRow) -> Result<Vec<CheckRow>, Error> {
    let asked = actions::Query::Checks {
        repo: check.repo.clone(),
        commit: check.commit.clone(),
        page: PageRequest::every(),
    };
    match ctx.query::<actions::Query, actions::Reply>(actions::PROGRAM, &asked)? {
        actions::Reply::Checks(page) => Ok(page.items),
        other => Err(unexpected_reply(actions::PROGRAM, "Checks", &other)),
    }
}

async fn ended(ctx: &Ctx, check: u64, ended: &Value) -> Ending {
    let row = match check_row(ctx, check) {
        Ok(row) => row,
        Err(refused) => return Ending::errored(refused.message),
    };
    let tail = ended["tail"].as_str().unwrap_or_default();
    if ended["outcome"] == "cancelled"
        && let Some((minutes, ran)) = overdue(ctx, check)
    {
        return past_its_limit(ctx, &row, minutes, ran, tail);
    }
    let mut state = match ended["outcome"].as_str() {
        Some("passed") => State::Passed,
        Some("failed") => State::Failed,
        _ => State::Errored,
    };
    let mut summary = ended["line"].as_str().unwrap_or_default().to_owned();
    let log = (!ended["kept"].is_null()).then(|| log_at(ctx, &row));
    if log.is_none() && state == State::Passed {
        state = State::Errored;
    }
    let outputs = ended["outputs"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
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

fn limit_reached(minutes: u64, ran: u64) -> bool {
    ran >= minutes.saturating_mul(60_000)
}

fn overdue(ctx: &QueryCtx, check: u64) -> Option<(u64, u64)> {
    let minutes = time_limit(ctx, check).ok().flatten()?;
    let started = STARTED.get(ctx, &check).ok().flatten()?;
    let ran = ctx.env().time.saturating_sub(started);
    limit_reached(minutes, ran).then_some((minutes, ran))
}

pub(crate) fn alive_every(block_ms: u64) -> Result<u64, String> {
    let wait = compute::DEFAULT_WAIT;
    let lasts = wait.saturating_mul(block_ms);
    if lasts < 2000 {
        return Err(format!(
            "a run's wait lasts {lasts} ms ({wait} blocks of {block_ms} ms), under the 2 s two whole-second beats need"
        ));
    }
    Ok(lasts / 2 / 1000)
}

fn time_limit(ctx: &QueryCtx, check: u64) -> Result<Option<u64>, String> {
    let asked = actions::Query::TimeLimit { check };
    match ctx.query::<actions::Query, actions::Reply>(actions::PROGRAM, &asked) {
        Ok(actions::Reply::TimeLimit(limit)) => Ok(limit),
        Ok(other) => Err(unexpected_reply(actions::PROGRAM, "TimeLimit", &other).message),
        Err(refused) => Err(refused.message),
    }
}

fn past_its_limit(ctx: &QueryCtx, check: &CheckRow, minutes: u64, ran: u64, tail: &str) -> Ending {
    let summary = format!(
        "ran {} s, past the job's time limit (timeout-minutes = {minutes}); the log ends:\n{tail}",
        ran / 1000
    );
    Ending {
        state: State::Failed,
        summary,
        log: Some(log_at(ctx, check)),
    }
}

fn run_body(check: &CheckRow, needed: Vec<Value>) -> Value {
    let mut inputs = vec![json!({
        "path": check.repo,
        "forge": {"repo": check.repo, "commit": check.commit, "depth": 1},
    })];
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
        "keep": {"outputs": "blobs"},
        "label": label(check),
    })
}

fn label(check: &CheckRow) -> String {
    let workflow = check.workflow.trim_end_matches(".toml");
    format!(
        "check {} {}/{workflow}/{}",
        check.id, check.repo, check.job.id
    )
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
// and its size, where a check that needs this job finds it (`actions::Query::Outputs`).
async fn record(ctx: &Ctx, check: u64, outputs: &[Value]) -> Result<(), String> {
    let mut files = Vec::new();
    for output in outputs {
        let path = output["path"].as_str();
        let id = output["blob"]["sha256"].as_str().and_then(blob_of);
        let (Some(path), Some(id), Some(size)) = (path, id, output["size"].as_u64()) else {
            return Err(format!("the run answered {output} for an output"));
        };
        files.push(Output {
            path: path.to_owned(),
            blob: id,
            size,
        });
    }
    let said = actions::Op::Outputs { check, files };
    ctx.call_raw(actions::PROGRAM, abi::encode(&said))
        .await
        .map(|_| ())
        .map_err(|refused| refused.message)
}

// What the jobs a check needs produced, each a blob input at `needs/<job>/<path>` of its run's
// work tree.
fn needed(ctx: &QueryCtx, check: u64) -> Result<Vec<Value>, String> {
    let asked = actions::Query::Needs { check };
    let needs = match ctx.query::<actions::Query, actions::Reply>(actions::PROGRAM, &asked) {
        Ok(actions::Reply::Needs(needs)) => needs,
        Ok(other) => return Err(unexpected_reply(actions::PROGRAM, "Needs", &other).message),
        Err(refused) => return Err(refused.message),
    };
    let mut inputs = Vec::new();
    for need in needs {
        let Some(met) = need.check else {
            return Err(format!("needs `{}`, which no passed check met", need.job));
        };
        let asked = actions::Query::Outputs { check: met };
        let files = match ctx.query::<actions::Query, actions::Reply>(actions::PROGRAM, &asked) {
            Ok(actions::Reply::Outputs(row)) => row.map(|row| row.files).unwrap_or_default(),
            Ok(other) => return Err(unexpected_reply(actions::PROGRAM, "Outputs", &other).message),
            Err(refused) => return Err(refused.message),
        };
        for file in files {
            let path = placed(&need.job, &file.path)?;
            inputs.push(json!({"path": path, "blob": blob_value(&file.blob)}));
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

// A sha256 blob id from its 64 hex digits, as a run's end writes them.
fn blob_of(hex: &str) -> Option<BlobId> {
    if hex.len() != 64 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let mut digest = [0; 32];
    for (byte, pair) in digest.iter_mut().zip(hex.as_bytes().chunks(2)) {
        *byte = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(BlobId::Sha256(digest))
}

fn blob_value(blob: &BlobId) -> Value {
    match blob {
        BlobId::Sha256(digest) => json!({"sha256": abi::hex(digest)}),
        BlobId::Sha1(digest) => json!({"sha1": abi::hex(digest)}),
    }
}

async fn report(ctx: &Ctx, check: u64, ending: Ending) {
    let report = actions::Op::Report {
        check,
        state: ending.state,
        summary: ending.summary,
        log: ending.log,
    };
    let _ = ctx.call_raw(actions::PROGRAM, abi::encode(&report)).await;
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

fn alive_log(said: &Value) -> Option<LogRead> {
    let log = said.get("log")?;
    if let Some(why) = log["error"].as_str() {
        return Some(LogRead::Unread(why.to_owned()));
    }
    let bytes = log["bytes"].as_u64()?;
    let line = log["line"].as_str()?.to_owned();
    Some(LogRead::Read { bytes, line })
}

pub(crate) async fn heard(ctx: &Ctx, check: u64, event: Event) -> Result<(), Error> {
    ctx.env().sent_by(compute::PROGRAM)?;
    let (name, data) = said(&event.data);
    let ends = name == "ended" || name == "refused";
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
    match name.as_str() {
        "ended" => {
            let ending = ended(ctx, check, &data).await;
            finish(ctx, check, ending).await;
        }
        "refused" => {
            let why = data["error"].as_str().unwrap_or("its run was refused");
            finish(ctx, check, Ending::errored(why.to_owned())).await;
        }
        _ => {
            if let Some(log) = alive_log(&data) {
                let (height, time) = (ctx.env().height, ctx.env().time);
                PROGRESS.put(ctx, &check, &Progress { height, time, log });
            }
            let running = check_row(ctx, check).is_ok_and(|row| row.state == State::Running);
            if !running || overdue(ctx, check).is_some() {
                stop(ctx, &held).await;
            }
        }
    }
    Ok(())
}
