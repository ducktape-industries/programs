//! Checks: one attempt of one job each, from queued to how it ended, what that lets go on in its
//! run, and the status forge is told, which says it to whoever reads the commit.
use std::collections::BTreeMap;

use ::program::{Error, ExecCtx, QueryCtx, Reply, code, not_found, wrong_state};
use forge_ci_contract::{Event, Need, State};
use forge_contract::CheckState;

use crate::state::{
    CHECKS, CHECKS_AT_COMMIT, CHECKS_GOING, CHECKS_OF_RUN, CHECKS_UNTAKEN, CheckRow, Job,
    LAST_CHECK, RUNS, RUNS_WAITING, RunRow, load_check, load_run, next, of_run,
};
use crate::{announced, asks, forge, hearing, keeps, lines, offers, red, runs};

const WAITS_FOR_THE_RUN_BEFORE: &str = "waits for the run of this file before it to end";
const WAITS_FOR_THE_HEAD: &str = "waits for what this file says at the change's head";
const ANOTHER_FAILED: &str = "another job of this file failed on the change's head";

pub(crate) fn queue(ctx: &ExecCtx, run: &RunRow, job: &Job, attempt: u32) -> Result<(), Error> {
    let its_run_waits = RUNS_WAITING.has(ctx, &run.id);
    let waits = its_run_waits || !job.needs.is_empty();
    let state = match waits {
        true => State::Waiting,
        false => State::Queued,
    };
    let summary = match (its_run_waits, &run.event) {
        (true, Event::Merge { .. }) => WAITS_FOR_THE_HEAD.to_owned(),
        (true, _) => WAITS_FOR_THE_RUN_BEFORE.to_owned(),
        (false, _) => String::new(),
    };
    let check = entered(ctx, run, job, attempt, state, summary)?;
    say(ctx, run, run.context(&check), CheckState::Pending, None)?;
    match waits {
        true => release(ctx, run),
        false => {
            offers::offer(ctx, &check);
            Ok(())
        }
    }
}

/// The squash's checks end as the head's `on_the_head` say, the failed first: forge takes the change
/// out at the first word that is no pass, and says that one as its reason.
pub(crate) fn stand(ctx: &ExecCtx, run: &RunRow, on_the_head: &[CheckRow]) -> Result<(), Error> {
    let waited = of_run(ctx, run.id)?;
    let mut stood = Vec::new();
    for (job, said) in run.jobs.iter().zip(on_the_head) {
        let check = match waited.iter().find(|check| check.job == job.id) {
            Some(check) => check.clone(),
            None => entered(ctx, run, job, 1, State::Queued, String::new())?,
        };
        stood.push((check, said));
    }
    let failed_first = |(_, said): &(CheckRow, &CheckRow)| said.state != State::Failed;
    stood.sort_by_key(failed_first);
    for (check, said) in stood {
        let word = said.state.word();
        let ending = match said.state {
            State::Passed | State::Failed => Ending {
                state: said.state,
                summary: format!("{word} on the change's head, in check {}", said.id),
                log: said.log.clone(),
                by: None,
            },
            _ => Ending::skipped(ANOTHER_FAILED),
        };
        finish(ctx, check, ending)?;
    }
    Ok(())
}

/// The run's checks of `jobs` no runner has come to are offered again, in the turn they have now.
pub(crate) fn offer_again(ctx: &ExecCtx, run: &RunRow, jobs: &[Job]) -> Result<(), Error> {
    let checks = of_run(ctx, run.id)?;
    for check in newest_attempts(&checks) {
        let is_asked = jobs.iter().any(|job| job.id == check.job);
        if is_asked && check.state == State::Queued {
            again(ctx, run, &checks, check)?;
        }
    }
    Ok(())
}

fn entered(
    ctx: &ExecCtx,
    run: &RunRow,
    job: &Job,
    attempt: u32,
    state: State,
    summary: String,
) -> Result<CheckRow, Error> {
    let check = CheckRow {
        id: next(ctx, &LAST_CHECK)?,
        run: run.id,
        job: job.id.clone(),
        attempt,
        state,
        handed: None,
        claimant: None,
        at: None,
        queued: ctx.env().height,
        started: None,
        finished: None,
        summary,
        log: None,
        met: Vec::new(),
        outputs: Vec::new(),
    };
    CHECKS.put(ctx, &check.id, &check);
    CHECKS_AT_COMMIT.insert(ctx, &(run.repo.clone(), run.commit.clone(), check.id));
    CHECKS_OF_RUN.insert(ctx, &(run.id, check.id));
    CHECKS_GOING.insert(ctx, &(run.repo.clone(), check.id));
    announced::moved(ctx, run, &check);
    Ok(check)
}

pub(crate) fn say(
    ctx: &ExecCtx,
    run: &RunRow,
    context: String,
    state: CheckState,
    url: Option<String>,
) -> Result<(), Error> {
    let status = forge::status(&run.repo, &run.commit, context, state, url);
    ctx.emit(forge::program(ctx)?, &status, Reply::Wanted);
    Ok(())
}

pub(crate) struct Ending {
    pub(crate) state: State,
    pub(crate) summary: String,
    pub(crate) log: Option<String>,
    pub(crate) by: Option<String>,
}

impl Ending {
    pub(crate) fn errored(summary: String) -> Ending {
        Ending {
            state: State::Errored,
            summary,
            log: None,
            by: None,
        }
    }

    fn skipped(why: &str) -> Ending {
        Ending {
            state: State::Skipped,
            summary: why.to_owned(),
            log: None,
            by: None,
        }
    }

    pub(crate) fn superseded(why: &str, by: Option<&str>) -> Ending {
        Ending {
            state: State::Superseded,
            summary: why.to_owned(),
            log: None,
            by: by.map(str::to_owned),
        }
    }
}

fn close(
    ctx: &ExecCtx,
    run: &RunRow,
    mut check: CheckRow,
    ending: Ending,
) -> Result<CheckRow, Error> {
    offers::taken_back(ctx, run, &check, ending.state)?;
    check.state = ending.state;
    check.finished = Some(ctx.env().height);
    check.summary = ending.summary;
    check.log = ending.log.or(check.log);
    CHECKS.put(ctx, &check.id, &check);
    CHECKS_GOING.remove(ctx, &(run.repo.clone(), check.id));
    CHECKS_UNTAKEN.remove(ctx, &check.id);
    announced::moved(ctx, run, &check);
    let stands = newest_that_stands(ctx, run, &check)?;
    let owner = stands.as_ref().unwrap_or(&check);
    let newer_one_says = owner.id > check.id;
    if !newer_one_says {
        let state = match owner.state {
            State::Passed => CheckState::Passed,
            State::Failed => CheckState::Failed,
            State::Superseded => CheckState::Superseded { by: ending.by },
            State::Errored | State::Skipped => CheckState::Errored,
            State::Queued | State::Running | State::Waiting => CheckState::Pending,
        };
        say(ctx, run, run.context(&check), state, owner.log.clone())?;
    }
    Ok(check)
}

fn newest_that_stands(
    ctx: &QueryCtx,
    run: &RunRow,
    ended: &CheckRow,
) -> Result<Option<CheckRow>, Error> {
    let at = (run.repo.clone(), run.commit.clone());
    let there = CHECKS_AT_COMMIT.scan(ctx, CHECKS_AT_COMMIT.prefix_of(&at))?;
    for (_, _, id) in there.into_iter().rev() {
        let other = load_check(ctx, id)?;
        if other.state == State::Superseded {
            continue;
        }
        let of = load_run(ctx, other.run)?;
        if of.context(&other) == run.context(ended) {
            return Ok(Some(other));
        }
    }
    Ok(None)
}

pub(crate) fn finish(ctx: &ExecCtx, check: CheckRow, ending: Ending) -> Result<(), Error> {
    let run = load_run(ctx, check.run)?;
    let check = close(ctx, &run, check, ending)?;
    if check.state == State::Passed {
        red::passed(ctx, &run, &check)?;
    }
    release(ctx, &run)?;
    if passed_all(&of_run(ctx, run.id)?) {
        lines::passed_whole(ctx, &run)?;
    }
    lines::next_goes(ctx, &run)?;
    hearing::run_moved(ctx, &run)?;
    if matches!(check.state, State::Failed | State::Errored) {
        let red = red::Red {
            word: check.state.word(),
            context: run.context(&check),
            about: format!(
                "check {} (job {}, attempt {})",
                check.id, check.job, check.attempt
            ),
            summary: &check.summary,
            log: check.log.as_deref(),
            id: format!("check-{}", check.id),
            group: format!("check {}", check.id),
        };
        red::tell(ctx, &run, red)?;
    }
    run_moved(ctx, &run)
}

fn run_moved(ctx: &ExecCtx, run: &RunRow) -> Result<(), Error> {
    keeps::run_moved(ctx, run)?;
    asks::run_moved(ctx, run.id)
}

pub(crate) fn go(ctx: &ExecCtx, run: &RunRow) -> Result<(), Error> {
    for mut check in of_run(ctx, run.id)? {
        if check.state == State::Waiting {
            check.summary = String::new();
            CHECKS.put(ctx, &check.id, &check);
        }
    }
    release(ctx, run)
}

fn release(ctx: &ExecCtx, run: &RunRow) -> Result<(), Error> {
    if RUNS_WAITING.has(ctx, &run.id) {
        return Ok(());
    }
    loop {
        let checks = of_run(ctx, run.id)?;
        let mut moved = false;
        for waiting in checks.iter().filter(|check| check.state == State::Waiting) {
            let mut check = waiting.clone();
            let needs = &run.job(&check.job)?.needs;
            match settled(&checks, needs) {
                Settled::Waiting => continue,
                Settled::Passed(met) => {
                    check.state = State::Queued;
                    check.met = met;
                    CHECKS.put(ctx, &check.id, &check);
                    offers::offer(ctx, &check);
                }
                Settled::Blocked(why) => {
                    close(ctx, run, check, Ending::skipped(&why))?;
                }
            }
            moved = true;
        }
        if !moved {
            return Ok(());
        }
    }
}

pub(crate) fn ended_all(checks: &[CheckRow]) -> bool {
    checks.iter().all(|check| !check.state.going())
}

pub(crate) fn newest_attempts(checks: &[CheckRow]) -> impl Iterator<Item = &CheckRow> {
    checks.iter().filter(|check| {
        checks
            .iter()
            .all(|other| other.job != check.job || other.attempt <= check.attempt)
    })
}

pub(crate) fn passed_all(checks: &[CheckRow]) -> bool {
    !checks.is_empty() && newest_attempts(checks).all(|check| check.state == State::Passed)
}

enum Settled {
    Waiting,
    Passed(Vec<Need>),
    Blocked(String),
}

fn settled(checks: &[CheckRow], needs: &[String]) -> Settled {
    let mut met = Vec::new();
    let mut waiting = false;
    for need in needs {
        let newest = newest_attempts(checks).find(|check| &check.job == need);
        match newest {
            Some(check) if check.state == State::Passed => met.push(Need {
                job: need.clone(),
                check: Some(check.id),
            }),
            Some(check) if !check.state.going() => {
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

pub(crate) fn rerun(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    let check = load_check(ctx, id)?;
    let run = load_run(ctx, check.run)?;
    crate::enrolment::may_run(ctx, &run.repo)?;
    let checks = of_run(ctx, run.id)?;
    let runs_again_already = checks.iter().any(|other| {
        other.job == check.job && other.attempt > check.attempt && other.state.going()
    });
    if runs_again_already {
        return asks::begin_with(ctx, &run.repo, &run.commit, &run.event, &[run.id]);
    }
    if check.state == State::Waiting {
        return Err(wrong_state(format!(
            "check {id} waits for a job or a run before it and is with no runner yet: run again what it waits for"
        )));
    }
    if lines::given_up(ctx, &run)? {
        return Err(wrong_state(format!(
            "run {} gave way to a newer one, or its change ended: Latest names the newest run of that event, whose check is the one to run again",
            run.id
        )));
    }
    let nothing_of_it_ran =
        ended_all(&checks) && checks.iter().all(|check| check.started.is_none());
    let run = match nothing_of_it_ran {
        true => runs::with_its_inputs_read_now(ctx, run)?,
        false => run,
    };
    again(ctx, &run, &checks, &check)?;
    bring_back_what_needs_it(ctx, &run)?;
    lines::next_goes(ctx, &run)?;
    asks::run_moved(ctx, run.id)?;
    asks::begin_with(ctx, &run.repo, &run.commit, &run.event, &[run.id])
}

/// Runs again each check its runner has in words this code hears nothing by, as one handed over before the
/// `runner` trait: however it ended, nobody here would be told.
pub(crate) fn unheard_run_again(ctx: &ExecCtx) -> Result<(), Error> {
    for (_, id) in CHECKS_GOING.all(ctx)? {
        let check = load_check(ctx, id)?;
        if offers::is_heard(&check) {
            continue;
        }
        let run = load_run(ctx, check.run)?;
        let checks = of_run(ctx, run.id)?;
        again(ctx, &run, &checks, &check)?;
        asks::run_moved(ctx, run.id)?;
    }
    Ok(())
}

fn again(ctx: &ExecCtx, run: &RunRow, checks: &[CheckRow], check: &CheckRow) -> Result<(), Error> {
    let attempts = || checks.iter().filter(|other| other.job == check.job);
    let attempt = attempts()
        .map(|other| other.attempt)
        .fold(check.attempt, u32::max)
        .checked_add(1)
        .ok_or_else(|| Error::new(code::EXHAUSTED, "attempts exhausted"))?;
    queue(ctx, run, run.job(&check.job)?, attempt)?;
    let with_a_runner = |other: &&CheckRow| matches!(other.state, State::Queued | State::Running);
    for older in attempts().filter(with_a_runner) {
        let why = format!("superseded by attempt {attempt}");
        let ending = Ending::superseded(&why, Some(&run.commit));
        close(ctx, run, older.clone(), ending)?;
    }
    Ok(())
}

fn bring_back_what_needs_it(ctx: &ExecCtx, run: &RunRow) -> Result<(), Error> {
    let a_newer_run_took_its_place = !lines::holds(ctx, run);
    if a_newer_run_took_its_place {
        return Ok(());
    }
    loop {
        let checks = of_run(ctx, run.id)?;
        let mut may_run_after_all = None;
        for check in newest_attempts(&checks) {
            let gave_up_with_its_need_or_run =
                matches!(check.state, State::Skipped | State::Superseded);
            match settled(&checks, &run.job(&check.job)?.needs) {
                Settled::Waiting if gave_up_with_its_need_or_run => may_run_after_all = Some(check),
                _ => {}
            }
        }
        let Some(check) = may_run_after_all else {
            return Ok(());
        };
        again(ctx, run, &checks, check)?;
    }
}

pub(crate) fn stop(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    let run = RUNS
        .get(ctx, &id)?
        .ok_or_else(|| not_found(format!("no run {id}: Runs lists an event's runs")))?;
    let by = crate::enrolment::may_run(ctx, &run.repo)?;
    if let Event::Merge { n } = run.event {
        return Err(wrong_state(format!(
            "run {id} checks change {n} in its merge line, which waits for it: forge's MergeLeave takes the change out and ends its checks"
        )));
    }
    if ended_all(&of_run(ctx, id)?) {
        return Err(wrong_state(format!(
            "run {id} has ended: none of its checks waits or runs"
        )));
    }
    RUNS_WAITING.remove(ctx, &id);
    supersede(ctx, &run, &format!("stopped by account {by}"), None)?;
    lines::next_goes(ctx, &run)
}

pub(crate) fn supersede(
    ctx: &ExecCtx,
    run: &RunRow,
    why: &str,
    by: Option<&str>,
) -> Result<(), Error> {
    end_each(ctx, run, || Ending::superseded(why, by))
}

pub(crate) fn skip_all(ctx: &ExecCtx, run: &RunRow, why: &str) -> Result<(), Error> {
    end_each(ctx, run, || Ending::skipped(why))
}

fn end_each(ctx: &ExecCtx, run: &RunRow, ending: impl Fn() -> Ending) -> Result<(), Error> {
    for check in of_run(ctx, run.id)? {
        if check.state.going() {
            close(ctx, run, check, ending())?;
        }
    }
    run_moved(ctx, run)
}

pub(crate) fn end_repository(ctx: &ExecCtx, repo: &str, why: &str) -> Result<(), Error> {
    let mut ended = BTreeMap::new();
    for (_, id) in CHECKS_GOING.scan(ctx, CHECKS_GOING.prefix_of(&repo.to_owned()))? {
        let check = load_check(ctx, id)?;
        let run = load_run(ctx, check.run)?;
        RUNS_WAITING.remove(ctx, &run.id);
        close(ctx, &run, check, Ending::superseded(why, None))?;
        ended.insert(run.id, run);
    }
    for run in ended.values() {
        run_moved(ctx, run)?;
    }
    Ok(())
}
