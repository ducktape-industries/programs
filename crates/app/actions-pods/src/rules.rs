//! A check run on a compute machine: booked when actions offers it, run the block after, the run
//! started, then the check claimed, the run's end heard as a stream, its outputs recorded, the check
//! reported and the run let go. No room, or a run not started, leaves the check queued for `Sweep`.
use ::program::{
    BlobId, Cause, Ctx, Error, HashKind, Principal, ProgramId, QueryCtx, code, decoded, invalid,
    unauthorized, unexpected_reply, wrong_state,
};
use abi::role::egress::{DEFAULT_WAIT, Delivery, Event, Op as Egress, Request, http};
use abi::role::programs as role;
use actions::{CheckRow, Output, PageRequest, State};
use borsh::{BorshDeserialize, BorshSerialize};
use serde_json::{Value, json};
use store::{Item, Map, Set};

use crate::{Config, LogRead, Op, PROGRAM, PodRow, Progress, RunRow, SERVICE};

pub(crate) const OFFERED: Map<u64, u64> = Map::new("o/");
pub(crate) const ENDED: Map<String, Vec<u8>> = Map::new("e/");
pub(crate) const RUNS: Map<u64, RunRow> = Map::new("r/");
pub(crate) const PODS: Map<u64, PodRow> = Map::new("p/");
pub(crate) const WAITING: Set<u64> = Set::new("w/");
pub(crate) const MAKING: Set<u64> = Set::new("m/");
pub(crate) const CONCURRENT: Item<u64> = Item::new("concurrent");
pub(crate) const ADOPTING: Map<u64, Adopting> = Map::new("a/");
pub(crate) const SWEEP_AT: Item<u64> = Item::new("sweep-at");
pub(crate) const STARTED: Map<u64, u64> = Map::new("started/");
pub(crate) const PROGRESS: Map<u64, Progress> = Map::new("progress/");
pub(crate) const WAITED: Map<u64, RunRow> = Map::new("waited/");
pub(crate) const FINISHING: Map<u64, Option<BlobId>> = Map::new("finishing/");

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub(crate) struct Adopting {
    at: u64,
    time: u64,
}

struct Ending {
    state: State,
    summary: String,
    log: Option<String>,
    tail: bool,
}

enum Made {
    Pod(String),
    Unmade,
    Refused(String),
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
    let mut kept = RunRow {
        check,
        block_ms: ctx.env().time.saturating_sub(offered),
        ..RunRow::default()
    };
    settle(&ctx).await?;
    let taken = runs_held(&ctx, &row);
    let free = concurrent(&ctx)?.saturating_sub(taken);
    let ahead = waiting_ahead_of(&ctx, &row)?;
    let must_wait = ahead.len() as u64 >= free;
    if must_wait {
        WAITING.insert(&ctx, &check);
        let unbooked = ahead.iter().any(|older| !OFFERED.has(&ctx, older));
        let room_idles = free > 0 && unbooked;
        if room_idles {
            book_sweep(&ctx).await;
        }
        return Ok(());
    }
    let made_at = ctx.env().time;
    MAKING.insert(&ctx, &check);
    let made = create_run(&ctx, &row).await;
    MAKING.remove(&ctx, &check);
    let pod = match made {
        Made::Pod(pod) => pod,
        Made::Unmade => {
            WAITING.insert(&ctx, &check);
            book_sweep(&ctx).await;
            return Ok(());
        }
        Made::Refused(why) => {
            report(&ctx, check, Ending::errored(why)).await;
            retry_waiting_next_block(&ctx).await;
            return Ok(());
        }
    };
    kept.trip_ms = ctx.env().time.saturating_sub(made_at);
    kept.pod = Some(pod.clone());
    let held = PodRow {
        pod: pod.clone(),
        code: code_at_current_height(&ctx),
    };
    PODS.put(&ctx, &check, &held);
    let claim = actions::Op::Claim { check };
    if let Err(refused) = ctx.call_raw(actions::PROGRAM, abi::encode(&claim)).await {
        delete(&ctx, &pod).await;
        PODS.remove(&ctx, &check);
        if refused.code != code::WRONG_STATE {
            let why = format!("the claim was refused: {}", refused.message);
            report(&ctx, check, Ending::errored(why)).await;
        }
        retry_waiting_next_block(&ctx).await;
        return Ok(());
    }
    STARTED.put(&ctx, &check, &ctx.env().time);
    if supersede_earlier_attempts(&ctx, &row).await {
        retry_waiting_next_block(&ctx).await;
    }
    let Some(ending) = wait_for_pod_and_copy_outputs(&ctx, &row, &pod, &mut kept).await else {
        return Ok(());
    };
    finish_pod_and_retry_waiting(&ctx, check, &pod, kept, ending).await;
    Ok(())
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
    set_by_the_vote_or_the_names_holder(&ctx)?;
    if most == 0 {
        return Err(invalid(
            "a runner holds at least one pod at once, or it runs no check",
        ));
    }
    CONCURRENT.put(&ctx, &most);
    room_changed(&ctx).await;
    Ok(())
}

fn set_by_the_vote_or_the_names_holder(ctx: &QueryCtx) -> Result<(), Error> {
    let env = ctx.env();
    if env.authority().is_ok() {
        return Ok(());
    }
    let programs = env.role(abi::role::PROGRAMS)?.clone();
    let asked = ::programs::Query::Owner(env.program.clone());
    let holder =
        match ctx.query::<::programs::Query, ::programs::Reply>(programs.clone(), &asked)? {
            ::programs::Reply::Owner { holder, .. } => holder,
            other => return Err(unexpected_reply(&programs, "Owner", &other)),
        };
    let account = env.sender.as_ref().and_then(Principal::account);
    match (account, holder) {
        (Some(account), Some(holder)) if holder.lists(account) => Ok(()),
        _ => Err(unauthorized(format!(
            "only the validators' vote or an account holding the name {} (programs Owner) sets how many pods it holds at once",
            env.program
        ))),
    }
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
    let making = MAKING.all(ctx).map(|making| making.len()).unwrap_or(0);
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
    (making + held.count()) as u64
}

async fn book_sweep(ctx: &Ctx) {
    let height = ctx.env().height;
    let booked = SWEEP_AT.get(ctx).ok().flatten();
    if booked.is_some_and(|at| at > height) {
        return;
    }
    let at = height.saturating_add(DEFAULT_WAIT);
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
    let now = code_at_current_height(ctx);
    let mut freed = false;
    for (check, held) in PODS.all(ctx)? {
        freed |= swept(ctx, check, &held, now).await;
    }
    if freed {
        room_changed(ctx).await;
    }
    Ok(())
}

async fn swept(ctx: &Ctx, check: u64, held: &PodRow, now: Option<BlobId>) -> bool {
    let Ok(found) = check_row(ctx, check) else {
        return false;
    };
    if found.state != State::Running {
        FINISHING.put(ctx, &check, &now);
        delete(ctx, &held.pod).await;
        let_go(ctx, check, &held.pod);
        ADOPTING.remove(ctx, &check);
        return true;
    }
    let newest = checks_of_commit(ctx, &found)
        .unwrap_or_default()
        .into_iter()
        .filter(|other| same_job(other, &found))
        .max_by_key(|other| other.attempt);
    if let Some(newest) = newest.filter(|newest| newest.attempt > found.attempt) {
        retire_superseded_check(ctx, &found, held, &newest).await;
        return true;
    }
    take_up_if_cut_off(ctx, check, held, now).await;
    false
}

async fn take_up_if_cut_off(ctx: &Ctx, check: u64, held: &PodRow, now: Option<BlobId>) {
    let cut_off = matches!((held.code, now), (Some(then), Some(now)) if then != now);
    let booked = ADOPTING
        .get(ctx, &check)
        .ok()
        .flatten()
        .is_some_and(|adopting| adopting.at > ctx.env().height);
    if cut_off && !booked {
        adopt(ctx, check).await;
    }
}

async fn adopt(ctx: &Ctx, check: u64) {
    let own = ctx.env().program.clone();
    let (at, time) = (ctx.env().height + 1, ctx.env().time);
    if ctx.schedule(at, own, &Op::Resume { check }).await.is_ok() {
        ADOPTING.put(ctx, &check, &Adopting { at, time });
    }
}

// egress carried neither the pod's wait nor its read (no node serving the service, or both
// expiring): the pod is likely still there, so its wait is taken up again a whole egress wait
// later, as an update's cut-off run is, rather than the check reported errored. The booked time
// stands one block before the run, so Resume measures this run's own block time.
async fn wait_again_after_an_egress_wait(ctx: &Ctx, check: u64, block_ms: u64) {
    FINISHING.remove(ctx, &check);
    let own = ctx.env().program.clone();
    let at = ctx.env().height.saturating_add(DEFAULT_WAIT);
    let ahead = block_ms.saturating_mul(DEFAULT_WAIT.saturating_sub(1));
    let time = ctx.env().time.saturating_add(ahead);
    if ctx.schedule(at, own, &Op::Resume { check }).await.is_ok() {
        ADOPTING.put(ctx, &check, &Adopting { at, time });
    }
}

pub(crate) async fn resume(ctx: Ctx, check: u64) -> Result<(), Error> {
    scheduled_by_self(&ctx)?;
    let Some(adopting) = ADOPTING.get(&ctx, &check)? else {
        return Ok(());
    };
    ADOPTING.remove(&ctx, &check);
    let Some(mut held) = PODS.get(&ctx, &check)? else {
        return Ok(());
    };
    held.code = code_at_current_height(&ctx);
    PODS.put(&ctx, &check, &held);
    let mut kept = RunRow {
        check,
        pod: Some(held.pod.clone()),
        block_ms: ctx.env().time.saturating_sub(adopting.time),
        ..RunRow::default()
    };
    let ending = match check_row(&ctx, check) {
        Ok(found) => wait_for_pod_and_copy_outputs(&ctx, &found, &held.pod, &mut kept).await,
        Err(refused) => {
            took_the_finish(&ctx, check, &held.pod).then(|| Ending::errored(refused.message))
        }
    };
    let Some(ending) = ending else {
        return Ok(());
    };
    finish_pod_and_retry_waiting(&ctx, check, &held.pod, kept, ending).await;
    Ok(())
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
    FINISHING.put(ctx, &check.id, &code_at_current_height(ctx));
    delete(ctx, &held.pod).await;
    let log = Some(log_at(ctx, check));
    let_go(ctx, check.id, &held.pod);
    ADOPTING.remove(ctx, &check.id);
    if check.state == State::Running {
        let why = format!("superseded by check {} (attempt {})", by.id, by.attempt);
        let superseded = Ending {
            state: State::Superseded,
            summary: why,
            log,
            tail: false,
        };
        report(ctx, check.id, superseded).await;
    }
}

fn same_job(one: &CheckRow, other: &CheckRow) -> bool {
    one.run == other.run && one.job.id == other.job.id
}

async fn finish_pod_and_retry_waiting(
    ctx: &Ctx,
    check: u64,
    pod: &str,
    kept: RunRow,
    mut ending: Ending,
) {
    let stopped = stop(ctx, pod).await;
    if ending.tail {
        let tail = match stopped {
            Ok(tail) => format!("the log ends:\n{tail}"),
            Err(why) => format!("the log's last lines were not read: {why}"),
        };
        ending.summary.push_str(&format!("; {tail}"));
    }
    let_go(ctx, check, pod);
    RUNS.put(ctx, &check, &kept);
    report(ctx, check, ending).await;
    room_changed(ctx).await;
}

fn let_go(ctx: &Ctx, check: u64, pod: &str) {
    PODS.remove(ctx, &check);
    STARTED.remove(ctx, &check);
    PROGRESS.remove(ctx, &check);
    WAITED.remove(ctx, &check);
    FINISHING.remove(ctx, &check);
    ENDED.remove(ctx, &pod.to_owned());
}

fn took_the_finish(ctx: &Ctx, check: u64, pod: &str) -> bool {
    let now = code_at_current_height(ctx);
    let holds_the_pod = PODS
        .get(ctx, &check)
        .ok()
        .flatten()
        .is_some_and(|held| held.pod == pod);
    let finished_by_running_code = FINISHING
        .get(ctx, &check)
        .ok()
        .flatten()
        .is_some_and(|by| by == now);
    let free = holds_the_pod && !finished_by_running_code;
    if free {
        FINISHING.put(ctx, &check, &now);
    }
    free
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

async fn delete(ctx: &Ctx, run: &str) {
    let _ = stop(ctx, run).await;
}

async fn stop(ctx: &Ctx, run: &str) -> Result<String, String> {
    let target = format!("/v1/runs/{run}");
    let asked = ask(
        ctx,
        http::Method::Delete,
        target,
        Vec::new(),
        Delivery::Whole,
    );
    let answer = asked.await.map_err(|refused| refused.message)?;
    if !(200..300).contains(&answer.status) {
        return Err(refusal("the run's stop", &answer));
    }
    let said: Value = serde_json::from_slice(&answer.body).map_err(|error| error.to_string())?;
    Ok(said["tail"].as_str().unwrap_or_default().to_owned())
}

fn code_at_current_height(ctx: &QueryCtx) -> Option<BlobId> {
    let programs = ctx.env().role(abi::role::PROGRAMS).ok()?.clone();
    let asked = role::Query::At(ctx.env().height);
    let entries = match ctx.query(programs, &asked).ok()? {
        role::Reply::Programs(entries) => entries,
        _ => return None,
    };
    let own = &ctx.env().program;
    entries
        .into_iter()
        .find(|entry| entry.program == *own)
        .map(|entry| entry.code)
}

impl Ending {
    fn errored(summary: String) -> Ending {
        Ending {
            state: State::Errored,
            summary,
            log: None,
            tail: false,
        }
    }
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

async fn create_run(ctx: &Ctx, check: &CheckRow) -> Made {
    let needed = match needed(ctx, check.id) {
        Ok(needed) => needed,
        Err(why) => return Made::Refused(why),
    };
    let body = run_body(ctx, check, needed);
    let bytes = match serde_json::to_vec(&body) {
        Ok(bytes) => bytes,
        Err(error) => return Made::Refused(error.to_string()),
    };
    let part = match ctx.blob_put(HashKind::Sha256, "part", bytes) {
        Ok(part) => part,
        Err(refused) => return Made::Refused(refused.message),
    };
    let service = match config(ctx) {
        Ok(config) => config.service_for(&check.job.runs_on),
        Err(refused) => return Made::Refused(refused.message),
    };
    let asked = ask_with(
        ctx,
        service,
        http::Method::Post,
        "/v1/runs".to_owned(),
        Vec::new(),
        vec![part],
        Delivery::Whole,
    );
    let answer = match asked.await {
        Ok(answer) => answer,
        Err(refused) if egress_blip(&refused) => return Made::Unmade,
        Err(refused) => return Made::Refused(refused.message),
    };
    if answer.status >= 500 {
        return Made::Unmade;
    }
    if !(200..300).contains(&answer.status) {
        return Made::Refused(refusal("/v1/runs", &answer));
    }
    let created = match serde_json::from_slice::<Value>(&answer.body) {
        Ok(created) => created,
        Err(error) => return Made::Refused(error.to_string()),
    };
    match created["run"]["name"].as_str() {
        Some(run) => Made::Pod(run.to_owned()),
        None => Made::Refused("the machine named no run".to_owned()),
    }
}

async fn wait_for_pod_and_copy_outputs(
    ctx: &Ctx,
    check: &CheckRow,
    pod: &str,
    kept: &mut RunRow,
) -> Option<Ending> {
    if !took_the_finish(ctx, check.id, pod) {
        return None;
    }
    match waited_out(ctx, check, pod, kept).await {
        Ok(ending) => ending,
        Err(why) => Some(Ending::errored(why)),
    }
}

async fn waited_out(
    ctx: &Ctx,
    check: &CheckRow,
    pod: &str,
    kept: &mut RunRow,
) -> Result<Option<Ending>, String> {
    let limit = time_limit(ctx, check.id)?;
    let started = match STARTED
        .get(ctx, &check.id)
        .map_err(|refused| refused.message)?
    {
        Some(started) => started,
        None => {
            let now = ctx.env().time;
            STARTED.put(ctx, &check.id, &now);
            now
        }
    };
    let mut opened = (ctx.env().height, ctx.env().time);
    loop {
        let every = alive_every(kept.block_ms)?;
        kept.every = every;
        WAITED.put(ctx, &check.id, kept);
        FINISHING.remove(ctx, &check.id);
        let wait = format!("/v1/runs/{pod}/wait?every={every}");
        let events = Delivery::Events {
            deliver: crate::heard_as(),
        };
        let waited = ask(ctx, http::Method::Get, wait, Vec::new(), events).await;
        if !took_the_finish(ctx, check.id, pod) {
            return Ok(None);
        }
        if let Some(ended) = ENDED
            .get(ctx, &pod.to_owned())
            .map_err(|refused| refused.message)?
        {
            ENDED.remove(ctx, &pod.to_owned());
            let ended =
                serde_json::from_slice::<Value>(&ended).map_err(|error| error.to_string())?;
            return Ok(Some(pod_ended(ctx, check, ended).await));
        }
        let refused = waited.as_ref().ok().filter(|answer| answer.status != 200);
        if let Some(answer) = refused {
            return Err(refusal("the wait", answer));
        }
        let read = read_pod_ending(ctx, pod).await;
        let waited_through_a_blip = waited.as_ref().err().is_some_and(egress_blip);
        let ran = ctx.env().time.saturating_sub(started);
        let past = limit.filter(|minutes| limit_reached(*minutes, ran));
        match read {
            Ok(Some(ended)) => return Ok(Some(pod_ended(ctx, check, ended).await)),
            Ok(None) => {}
            Err(unread) if unread.blip && waited_through_a_blip && past.is_none() => {
                let blocks = ctx.env().height.saturating_sub(opened.0).max(1);
                let block_ms = ctx.env().time.saturating_sub(opened.1) / blocks;
                wait_again_after_an_egress_wait(ctx, check.id, block_ms).await;
                return Ok(None);
            }
            Err(unread) => return Err(unread.why),
        }
        if let Some(minutes) = past {
            return Ok(Some(past_its_limit(ctx, check, minutes, ran)));
        }
        let (height, time) = (ctx.env().height, ctx.env().time);
        if let Some(blocks) = height.checked_sub(opened.0).filter(|blocks| *blocks > 0) {
            kept.block_ms = time.saturating_sub(opened.1) / blocks;
        }
        opened = (height, time);
    }
}

async fn pod_ended(ctx: &Ctx, check: &CheckRow, ended: Value) -> Ending {
    let mut state = match ended["outcome"].as_str() {
        Some("passed") => State::Passed,
        Some("failed") => State::Failed,
        _ => State::Errored,
    };
    let mut summary = ended["line"].as_str().unwrap_or_default().to_owned();
    let log = (!ended["kept"].is_null()).then(|| log_at(ctx, check));
    if log.is_none() && state == State::Passed {
        state = State::Errored;
    }
    let outputs = ended["outputs"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    if !outputs.is_empty()
        && let Err(why) = record(ctx, check.id, outputs).await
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
        tail: false,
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

async fn finish_if_past_its_limit(ctx: &Ctx, check: u64, pod: &str) {
    let Some((minutes, ran)) = overdue(ctx, check) else {
        return;
    };
    if !took_the_finish(ctx, check, pod) {
        return;
    }
    let ending = match check_row(ctx, check) {
        Ok(row) => past_its_limit(ctx, &row, minutes, ran),
        Err(refused) => Ending::errored(refused.message),
    };
    let kept = WAITED.get(ctx, &check).ok().flatten().unwrap_or(RunRow {
        check,
        pod: Some(pod.to_owned()),
        ..RunRow::default()
    });
    finish_pod_and_retry_waiting(ctx, check, pod, kept, ending).await;
}

pub(crate) fn alive_every(block_ms: u64) -> Result<u64, String> {
    let lasts = DEFAULT_WAIT.saturating_mul(block_ms);
    if lasts < 2000 {
        return Err(format!(
            "a request lasts {lasts} ms ({DEFAULT_WAIT} blocks of {block_ms} ms), under the 2 s two whole-second beats need"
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

fn past_its_limit(ctx: &QueryCtx, check: &CheckRow, minutes: u64, ran: u64) -> Ending {
    let summary = format!(
        "ran {} s, past the job's time limit (timeout-minutes = {minutes})",
        ran / 1000
    );
    Ending {
        state: State::Failed,
        summary,
        log: Some(log_at(ctx, check)),
        tail: true,
    }
}

// egress not carrying a request at all, and saying so by its code: the request expired with no
// answer, or no node serves the service (one restarting). Any other refusal (a node's failure,
// a route refused, a reply that does not decode) is the check's to report.
fn egress_blip(refused: &Error) -> bool {
    refused.code == egress::EXPIRED || refused.code == code::NOT_FOUND
}

// why a pod's read answered nothing, and whether only egress failed to carry it
struct Unread {
    why: String,
    blip: bool,
}

impl Unread {
    fn other(why: String) -> Unread {
        Unread { why, blip: false }
    }
}

async fn read_pod_ending(ctx: &Ctx, pod: &str) -> Result<Option<Value>, Unread> {
    let target = format!("/v1/runs/{pod}");
    let read = ask(ctx, http::Method::Get, target, Vec::new(), Delivery::Whole)
        .await
        .map_err(|refused| Unread {
            blip: egress_blip(&refused),
            why: refused.message,
        })?;
    if read.status != 200 {
        return Err(Unread::other(refusal("the run's read", &read)));
    }
    let view: Value =
        serde_json::from_slice(&read.body).map_err(|error| Unread::other(error.to_string()))?;
    Ok((view["event"] == "ended").then(|| view["data"].clone()))
}

fn run_body(ctx: &QueryCtx, check: &CheckRow, needed: Vec<Value>) -> Value {
    let mut inputs = vec![json!({
        "path": check.repo,
        "forge": {"repo": check.repo, "commit": check.commit},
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
        "keep": {"to": kept_at(ctx, check), "outputs": "blobs"},
        "hold": true,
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

// Every output the machine put as a blob, recorded on the check by its path under `$OUT`, its blob
// and its size, where a check that needs this job finds it (`actions::Query::Outputs`).
async fn record(ctx: &Ctx, check: u64, outputs: &[Value]) -> Result<(), String> {
    let mut files = Vec::new();
    for output in outputs {
        let path = output["path"].as_str();
        let id = output["blob"]["sha256"].as_str().and_then(blob_of);
        let (Some(path), Some(id), Some(size)) = (path, id, output["size"].as_u64()) else {
            return Err(format!("the machine answered {output} for an output"));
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

// A sha256 blob id from its 64 hex digits, as the machine writes them.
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

fn error_of(answer: &http::Response) -> String {
    serde_json::from_slice::<Value>(&answer.body)
        .ok()
        .and_then(|body| body["error"].as_str().map(str::to_owned))
        .unwrap_or_else(|| String::from_utf8_lossy(&answer.body).into_owned())
}

fn refusal(what: &str, answer: &http::Response) -> String {
    format!("{what} answered {}: {}", answer.status, error_of(answer))
}

async fn ask(
    ctx: &Ctx,
    method: http::Method,
    target: String,
    body: Vec<BlobId>,
    delivery: Delivery,
) -> Result<http::Response, Error> {
    ask_with(
        ctx,
        SERVICE.to_owned(),
        method,
        target,
        Vec::new(),
        body,
        delivery,
    )
    .await
}

async fn ask_with(
    ctx: &Ctx,
    service: String,
    method: http::Method,
    target: String,
    mut headers: Vec<(String, String)>,
    body: Vec<BlobId>,
    delivery: Delivery,
) -> Result<http::Response, Error> {
    let egress = ctx.env().role(abi::role::EGRESS)?.clone();
    if !body.is_empty() {
        headers.push(("content-type".to_owned(), "application/json".to_owned()));
    }
    let head = http::Head {
        method,
        target,
        headers,
    };
    let request = Request::Http {
        service,
        head,
        body,
    };
    let asked = Egress::Request {
        request,
        delivery,
        wait: None,
    };
    let answer = ctx.call_raw(egress, abi::encode(&asked)).await?;
    decoded(PROGRAM, "http::Response", &answer)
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

pub(crate) async fn heard(ctx: &Ctx, event: Event) -> Result<(), Error> {
    let egress = ctx.env().role(abi::role::EGRESS)?.clone();
    if ctx.env().sending_program()? != egress {
        return Err(unauthorized("a wait's events come from the egress role"));
    }
    let pod = pod_named_by_wait(ctx, &egress, event.id)?;
    let held = PODS.all(ctx)?.into_iter().find(|(_, held)| held.pod == pod);
    let Some((check, held)) = held else {
        return Ok(());
    };
    let ended = ended_event_data(&event.data);
    if let Some(data) = &ended {
        ENDED.put(ctx, &pod, data);
    }
    if let Some(log) = alive_event_log(&event.data) {
        let (height, time) = (ctx.env().height, ctx.env().time);
        PROGRESS.put(ctx, &check, &Progress { height, time, log });
    }
    take_up_if_cut_off(ctx, check, &held, code_at_current_height(ctx)).await;
    if ended.is_none() {
        finish_if_past_its_limit(ctx, check, &held.pod).await;
    }
    Ok(())
}

fn ended_event_data(raw: &[u8]) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(raw).ok()?;
    let ended = text.lines().any(|line| line == "event: ended");
    let data = text.lines().find_map(data_field);
    ended
        .then(|| data.map(|data| data.as_bytes().to_vec()))
        .flatten()
}

fn data_field(line: &str) -> Option<&str> {
    let value = line.strip_prefix("data:")?;
    Some(value.strip_prefix(' ').unwrap_or(value))
}

fn alive_event_log(raw: &[u8]) -> Option<LogRead> {
    let text = std::str::from_utf8(raw).ok()?;
    text.lines()
        .any(|line| line == "event: alive")
        .then_some(())?;
    let data = text.lines().find_map(data_field)?;
    let said: Value = serde_json::from_str(data).ok()?;
    let log = said.get("log")?;
    if let Some(why) = log["error"].as_str() {
        return Some(LogRead::Unread(why.to_owned()));
    }
    let bytes = log["bytes"].as_u64()?;
    let line = log["line"].as_str()?.to_owned();
    Some(LogRead::Read { bytes, line })
}

fn pod_named_by_wait(ctx: &QueryCtx, egress: &ProgramId, id: u64) -> Result<String, Error> {
    let asked = egress::Query::Request { id };
    let row = match ctx.query::<egress::Query, egress::Reply>(egress.clone(), &asked)? {
        egress::Reply::Request(Some(row)) => row,
        egress::Reply::Request(None) => {
            return Err(wrong_state(format!("egress holds no request {id}")));
        }
        other => return Err(unexpected_reply(egress, "Request", &other)),
    };
    let Request::Http { head, .. } = row.request else {
        return Err(wrong_state(format!("request {id} is not a pod's wait")));
    };
    head.target
        .strip_prefix("/v1/runs/")
        .and_then(|rest| rest.split('/').next())
        .map(str::to_owned)
        .ok_or_else(|| wrong_state(format!("request {id} is not a pod's wait")))
}
