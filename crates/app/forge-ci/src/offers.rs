//! Handing a check to its runner and hearing back. The accounts its job names find it in `Offered` and
//! answer with `Claim` and `Report` (`forge_ci_contract::runner`); any other is a run of whichever
//! program fills the network's `runner` role, which says how it goes as `Told`. A check nobody can be
//! asked to run ends here, so what `Offered` lists can always be read.
use ::program::within::filled_by;
use ::program::{
    Ctx, Error, ExecCtx, MessageId, Outcome, ProgramId, QueryCtx, Reply, invalid, not_found,
    unauthorized, unexpected_reply, wrong_state,
};
use abi::open::Later;
use forge_ci_contract::runner::{
    Branch, Cache, CheckOffer, CheckOutput, Ended, From, Input, RunEvent,
};
use forge_ci_contract::{Event, Op, State};
use pending_trait::Delivery;
use runner_trait::{Id, Outcome as Went, Run, Told};

use crate::checks::{Ending, finish};
use crate::events::from_itself;
use crate::state::{
    CHECK_HANDED_BY_MESSAGE, CHECKS, CHECKS_OFFERED, CHECKS_UNTAKEN, CheckRow, Handed, RunRow,
    load_check, load_run,
};
use crate::{announced, asks, jobs, keeps, lines, state};

const NO_RUNNER: &str = "this network has no program at the runner role, which runs checks, nor does the job name an account: name one in the job's runners";

pub(crate) fn offer(ctx: &ExecCtx, check: &CheckRow) {
    let hand = Op::Hand { check: check.id };
    let sent = ctx.emit(ctx.env().program.clone(), &hand, Reply::Wanted);
    CHECK_HANDED_BY_MESSAGE.put(ctx, &sent.seq, &check.id);
}

pub(crate) fn handed(ctx: &ExecCtx, message: &MessageId, outcome: &Outcome) -> Result<(), Error> {
    let Some(id) = CHECK_HANDED_BY_MESSAGE.get(ctx, &message.seq)? else {
        return Ok(());
    };
    CHECK_HANDED_BY_MESSAGE.remove(ctx, &message.seq);
    match outcome {
        Outcome::Applied { .. } => Ok(()),
        Outcome::Rejected(_) if its_runner_has_it(ctx, id)? => Ok(()),
        Outcome::Rejected(refused) => end_if_going(ctx, id, refused.message.clone()),
    }
}

fn its_runner_has_it(ctx: &QueryCtx, id: u64) -> Result<bool, Error> {
    Ok(load_check(ctx, id)?.handed.is_some())
}

fn end_if_going(ctx: &ExecCtx, id: u64, why: String) -> Result<(), Error> {
    let check = load_check(ctx, id)?;
    match check.state.going() {
        true => finish(ctx, check, Ending::errored(why)),
        false => Ok(()),
    }
}

pub(crate) async fn hand(ctx: &Ctx, id: u64) -> Result<(), Error> {
    from_itself(ctx)?;
    let mut check = load_check(ctx, id)?;
    if check.state != State::Queued {
        return Ok(());
    }
    let (account, offer) = match taker(ctx, &check) {
        Ok(Taker::Program(account, offer)) => (account, *offer),
        Ok(Taker::Accounts(accounts)) => {
            for account in accounts {
                CHECKS_OFFERED.insert(ctx, &(account, id));
            }
            return Ok(());
        }
        Err(refused) => return finish(ctx, check, Ending::errored(refused.message)),
    };
    let deliver = told_as(id);
    check.handed = Some(Handed {
        account,
        deliver: deliver.clone(),
    });
    CHECKS.put(ctx, &id, &check);
    let run = Run {
        job: jobs::written(&offer)?,
        labels: offer.runs_on,
        keep: offer.keep,
        deliver,
    };
    let why = match runner_trait::run(ctx, run).await {
        Ok(()) => "its runner let it go without saying how it ended".to_owned(),
        Err(refused) => refused.message,
    };
    end_if_going(ctx, id, why)
}

/// What a run's `Event`s follow, as one op of forge-ci's: `Op::Told` up to its event.
fn told_as(check: u64) -> Vec<u8> {
    let event = RunEvent {
        id: 0,
        seq: 0,
        data: Vec::new(),
    };
    let after = abi::encode(&event).len();
    let mut op = abi::encode(&Op::Told { check, event });
    op.truncate(op.len() - after);
    op
}

/// Whether what the check's runner says of it comes to `told`.
pub(crate) fn is_heard(check: &CheckRow) -> bool {
    let words = told_as(check.id);
    let handed = check.handed.as_ref();
    handed.is_none_or(|handed| handed.deliver == words)
}

enum Taker {
    Accounts(Vec<u64>),
    Program(u64, Box<CheckOffer>),
}

fn taker(ctx: &QueryCtx, check: &CheckRow) -> Result<Taker, Error> {
    let run = load_run(ctx, check.run)?;
    let offer = offer_of(ctx, &run, check)?;
    let accounts = &run.job(&check.job)?.runners;
    if !accounts.is_empty() {
        return Ok(Taker::Accounts(accounts.clone()));
    }
    let runner = filled_by::<runner_trait::Op>(ctx).ok_or_else(|| wrong_state(NO_RUNNER))?;
    let account = identity_role::account_of(ctx, &runner)?
        .ok_or_else(|| not_found(format!("{runner} holds no account to run as")))?;
    Ok(Taker::Program(account, Box::new(offer)))
}

pub(crate) fn offer_of(
    ctx: &QueryCtx,
    run: &RunRow,
    check: &CheckRow,
) -> Result<CheckOffer, Error> {
    let job = run.job(&check.job)?;
    let mut inputs = vec![checkout(run)];
    inputs.extend(job.inputs.iter().cloned());
    inputs.extend(needed(ctx, check)?);
    let cache = run
        .cache
        .as_ref()
        .ok_or_else(|| wrong_state(format!("run {} started no check", run.id)))?;
    let name = format!("{}/{}/{}", run.repo, file_name(run), job.id);
    Ok(CheckOffer {
        check: check.id,
        repo: run.repo.clone(),
        commit: run.commit.clone(),
        workflow: run.workflow.clone(),
        job: job.id.clone(),
        attempt: check.attempt,
        runs_on: job.runs_on.clone(),
        toolchain: job.toolchain.clone(),
        folder: run.repo.clone(),
        steps: job.steps.clone(),
        env: job.env.clone(),
        inputs,
        keep: kept_at(ctx, run, check),
        outputs: job.outputs.clone(),
        cache: Cache {
            line: format!("{name} {}", cache.branch),
            writes: cache.writes,
        },
        ahead: run.awaited.0 || !matches!(run.event, Event::Push { .. }),
        first: Later(lines::a_merge_waits(ctx, run)?),
        with: Later(run.told_beside(&job.id).to_owned()),
    })
}

/// The folder a check's log and files are left in. It is named by the check's number, not its
/// attempt: one commit runs a job of a file more than once (a merge line's squash lands as that
/// same commit), and files keeps only what was written last at a path.
fn kept_at(ctx: &QueryCtx, run: &RunRow, check: &CheckRow) -> String {
    let program = &ctx.env().program;
    let file = file_name(run);
    format!(
        "/home/{program}/checks/{}/{}/{file}/{}-{}",
        run.repo, run.commit, check.job, check.id
    )
}

fn file_name(run: &RunRow) -> &str {
    run.workflow.trim_end_matches(".toml")
}

fn checkout(run: &RunRow) -> Input {
    let beside = run.target.as_ref().map(|target| Branch {
        name: target.branch.clone(),
        commit: target.commit.clone(),
        depth: target.behind.saturating_add(1),
    });
    let ahead = run.target.as_ref().map_or(0, |target| target.ahead);
    Input {
        path: run.repo.clone(),
        from: From::Forge {
            repo: run.repo.clone(),
            commit: run.commit.clone(),
            depth: ahead.saturating_add(1),
            beside,
        },
    }
}

fn needed(ctx: &QueryCtx, check: &CheckRow) -> Result<Vec<Input>, Error> {
    let mut inputs = Vec::new();
    for need in &check.met {
        let Some(met_by) = need.check else {
            continue;
        };
        let met_by = load_check(ctx, met_by)?;
        for output in met_by.outputs {
            if !keeps::is_there(ctx, &output) {
                return Err(wrong_state(format!(
                    "what `{}` left is gone, let go of as a newer run of this file ended or its change did: run check {} again first, then this one",
                    need.job, met_by.id
                )));
            }
            inputs.push(Input {
                path: placed(&need.job, &output.path)?,
                from: From::Blob(output.blob),
            });
        }
    }
    Ok(inputs)
}

fn placed(job: &str, path: &str) -> Result<String, Error> {
    let plain = |part: &str| !part.is_empty() && part != "." && part != "..";
    let job_is_plain = plain(job) && !job.contains('/');
    let path_is_plain = path.split('/').all(plain);
    match job_is_plain && path_is_plain {
        true => Ok(format!("needs/{job}/{path}")),
        false => Err(invalid(format!(
            "check output {path:?} of `{job}` would land outside needs/{job}"
        ))),
    }
}

fn is_a_runner(ctx: &QueryCtx, check: &CheckRow, account: u64) -> Result<(), Error> {
    let run = load_run(ctx, check.run)?;
    let runners = &run.job(&check.job)?.runners;
    let handed_to = check.handed.as_ref().map(|handed| handed.account);
    match runners.contains(&account) || handed_to == Some(account) {
        true => Ok(()),
        false => Err(unauthorized(format!(
            "check {} is offered to another runner: Offered lists the checks an account may claim",
            check.id
        ))),
    }
}

pub(crate) fn claim(ctx: &ExecCtx, id: u64, at: Option<String>) -> Result<(), Error> {
    let account = ctx.sender_account()?;
    let mut check = load_check(ctx, id)?;
    is_a_runner(ctx, &check, account)?;
    if check.state != State::Queued {
        return Err(wrong_state(format!(
            "check {id} is {}, not queued: read the check again and claim a queued check",
            check.state.word()
        )));
    }
    let run = load_run(ctx, check.run)?;
    for runner in &run.job(&check.job)?.runners {
        CHECKS_OFFERED.remove(ctx, &(*runner, id));
    }
    if CHECKS_UNTAKEN.has(ctx, &id) {
        CHECKS_UNTAKEN.remove(ctx, &id);
        check.summary.clear();
    }
    check.state = State::Running;
    check.claimant = Some(account);
    check.started = Some(ctx.env().height);
    check.at = at;
    CHECKS.put(ctx, &id, &check);
    announced::moved(ctx, &run, &check);
    Ok(())
}

/// What the program running a check says of its run. A word this build does not know says nothing.
pub(crate) fn told(ctx: &ExecCtx, id: u64, heard: &RunEvent) -> Result<(), Error> {
    let mut check = load_check(ctx, id)?;
    let teller = ctx.sender_account()?;
    if check.handed.as_ref().map(|handed| handed.account) != Some(teller) {
        return Err(unauthorized(format!(
            "check {id} is run by another: only the program it was handed to tells of it"
        )));
    }
    match Told::read(&heard.data).map_err(invalid)? {
        None | Some(Told::Alive(_)) => Ok(()),
        Some(Told::Note(note)) => {
            if let Some(accepted) = note.accepted {
                check.at = accepted.at;
                CHECKS.put(ctx, &id, &check);
                return match accepted.waits {
                    Some(why) => untaken(ctx, id, why),
                    None => Ok(()),
                };
            }
            match (note.requeued, check.state) {
                (None, State::Queued) => claim(ctx, id, check.at),
                _ => Ok(()),
            }
        }
        Some(Told::Refused(refused)) => {
            report(ctx, id, Ended::Errored, refused.error, None, Vec::new())
        }
        Some(Told::Ended(end)) => {
            let ended = match end.outcome {
                Went::Passed => Ended::Passed,
                Went::Failed => Ended::Failed,
                Went::Errored | Went::Cancelled => Ended::Errored,
            };
            let log = end.kept.map(|kept| format!("{}/log", kept.path));
            let outputs = end.outputs.unwrap_or_default().into_iter();
            let outputs = outputs.map(|put| {
                let Id(blob) = put.blob;
                CheckOutput {
                    path: put.path,
                    blob,
                    size: put.size,
                }
            });
            report(ctx, id, ended, end.line, log, outputs.collect())
        }
    }
}

pub(crate) fn untaken(ctx: &ExecCtx, id: u64, why: String) -> Result<(), Error> {
    let account = ctx.sender_account()?;
    let mut check = load_check(ctx, id)?;
    is_a_runner(ctx, &check, account)?;
    if check.state != State::Queued {
        return Err(wrong_state(format!(
            "check {id} is {}, not queued, so it waits for nobody to take it",
            check.state.word()
        )));
    }
    check.summary = why;
    CHECKS.put(ctx, &id, &check);
    CHECKS_UNTAKEN.insert(ctx, &id);
    asks::run_moved(ctx, check.run)
}

pub(crate) fn report(
    ctx: &ExecCtx,
    id: u64,
    ended: Ended,
    mut summary: String,
    log: Option<String>,
    outputs: Vec<CheckOutput>,
) -> Result<(), Error> {
    let account = ctx.sender_account()?;
    let mut check = load_check(ctx, id)?;
    is_a_runner(ctx, &check, account)?;
    let never_ran = matches!(ended, Ended::Errored | Ended::Superseded);
    match check.state {
        State::Running if check.claimant == Some(account) => {}
        State::Running => {
            return Err(unauthorized(format!(
                "only the runner that claimed check {id} reports how it ended"
            )));
        }
        State::Queued if never_ran => {}
        other => {
            return Err(wrong_state(format!(
                "check {id} is {}, not running: read the check again and report only its current running attempt",
                other.word()
            )));
        }
    }
    let mut state = match ended {
        Ended::Passed => State::Passed,
        Ended::Failed => State::Failed,
        Ended::Errored => State::Errored,
        Ended::Superseded => State::Superseded,
    };
    if !outputs.is_empty() {
        let run = load_run(ctx, check.run)?;
        match keeps::hold(ctx, &run, &check.job, &outputs) {
            Ok(()) => {
                check.outputs = outputs;
                CHECKS.put(ctx, &id, &check);
            }
            Err(refused) => {
                summary.push_str(&format!(
                    "; the outputs were not recorded: {}",
                    refused.message
                ));
                if state == State::Passed {
                    state = State::Errored;
                }
            }
        }
    }
    let ending = Ending {
        state,
        summary,
        log,
        by: None,
    };
    finish(ctx, check, ending)
}

pub(crate) fn taken_back(
    ctx: &ExecCtx,
    run: &RunRow,
    check: &CheckRow,
    ending: State,
) -> Result<(), Error> {
    for account in &run.job(&check.job)?.runners {
        CHECKS_OFFERED.remove(ctx, &(*account, check.id));
    }
    let Some(handed) = check.handed.as_ref().filter(|_| check.state.going()) else {
        return Ok(());
    };
    if ending != State::Superseded {
        return Ok(());
    }
    let Some(program) = program_of(ctx, handed.account)? else {
        return Ok(());
    };
    let deliver = told_as(check.id);
    let stop = pending_trait::withdrawal(Delivery::Events { deliver });
    ctx.emit(program, &stop, Reply::Wanted);
    Ok(())
}

fn program_of(ctx: &QueryCtx, account: u64) -> Result<Option<ProgramId>, Error> {
    use identity_role::{Kind, Query, Reply};
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = Query::Profile { number: account };
    match ctx.query::<Query, Reply>(identity.clone(), &asked)? {
        Reply::Profile(held) => Ok(held.and_then(|held| match held.kind {
            Kind::System(program) => Some(program),
            _ => None,
        })),
        other => Err(unexpected_reply(&identity, "Profile", &other)),
    }
}

pub(crate) fn offered(
    ctx: &QueryCtx,
    account: u64,
    page: &store::PageRequest,
) -> Result<store::PageResponse<CheckOffer>, Error> {
    CHECKS_OFFERED
        .range_of(ctx, &account, page)?
        .try_map(|(_, id)| {
            let check = load_check(ctx, id)?;
            offer_of(ctx, &load_run(ctx, check.run)?, &check)
        })
}

pub(crate) fn asked_to_run(ctx: &QueryCtx, id: u64) -> Result<Option<CheckOffer>, Error> {
    let Some(check) = state::CHECKS.get(ctx, &id)? else {
        return Ok(None);
    };
    match check.state {
        State::Queued | State::Running => {
            offer_of(ctx, &load_run(ctx, check.run)?, &check).map(Some)
        }
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::placed;

    #[test]
    fn a_needed_output_never_leaves_its_folder() {
        assert_eq!(
            placed("build", "bin/app").ok().as_deref(),
            Some("needs/build/bin/app")
        );
        assert!(placed("build", "../escape").is_err());
        assert!(placed("a/b", "file").is_err());
    }
}
