//! Handing a check to its runner and hearing back, by the contract `forge_ci_contract::runner`: the
//! accounts its job names find it in `Offered`, the program the params name is called with it. A
//! check nobody can be asked to run ends here, so what `Offered` lists can always be read.
use ::program::{
    Ctx, Error, ExecCtx, MessageId, Outcome, ProgramId, QueryCtx, Reply, decoded, invalid,
    not_found, schema, section, unauthorized, unexpected_reply, wrong_state,
};
use abi::open::{Later, Open};
use borsh::BorshDeserialize;
use borsh::schema::{BorshSchemaContainer, Definition};
use forge_ci_contract::runner::{
    Asked, Branch, Cache, CheckOffer, CheckOutput, Ended, From, Input, Runner,
};
use forge_ci_contract::{Event, Op, PROGRAM, Params, State};
use programs_contract::Entry;

use crate::checks::{Ending, finish};
use crate::events::from_itself;
use crate::state::{
    CHECK_HANDED_BY_MESSAGE, CHECKS, CHECKS_OFFERED, CHECKS_UNTAKEN, CheckRow, Handed, RunRow,
    load_check, load_run,
};
use crate::{announced, asks, keeps, lines, state};

const NO_RUNNER: &str = "this network's forge-ci names no program that runs checks, nor does the job name an account: name one in the job's runners";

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
    let (runner, account, offer) = match taker(ctx, &check) {
        Ok(Taker::Program(runner, account, offer)) => (runner, account, offer),
        Ok(Taker::Accounts(accounts)) => {
            for account in accounts {
                CHECKS_OFFERED.insert(ctx, &(account, id));
            }
            return Ok(());
        }
        Err(refused) => return finish(ctx, check, Ending::errored(refused.message)),
    };
    check.handed = Some(Handed {
        account,
        deliver: runner.deliver.clone(),
    });
    CHECKS.put(ctx, &id, &check);
    let offered = abi::encode(&Asked::Offered(offer));
    let asked = [runner.deliver.as_slice(), &offered].concat();
    let why = match ctx.call_raw(runner.program.clone(), asked).await {
        Ok(_) => "its runner let it go without saying how it ended".to_owned(),
        Err(refused) => why_refused(ctx, &runner, refused.message)?,
    };
    end_if_going(ctx, id, why)
}

fn why_refused(ctx: &QueryCtx, runner: &Runner, said: String) -> Result<String, Error> {
    if takes_checks(ctx, runner)? {
        return Ok(said);
    }
    let program = runner.program.as_str();
    let name = program.rsplit_once('/').map_or(program, |(_, name)| name);
    Ok(format!(
        "This network's {name} is too old for CI. Update {name}, then run this check again. \
         It said: {said}"
    ))
}

fn takes_checks(ctx: &QueryCtx, runner: &Runner) -> Result<bool, Error> {
    let entry = entry_of(ctx, &runner.program)?;
    let (Some(entry), Some(tag)) = (entry, runner.deliver.first()) else {
        return Ok(true);
    };
    let interface = section::read(ctx, entry.code, schema::SECTION)
        .ok()
        .flatten()
        .and_then(|bytes| BorshSchemaContainer::try_from_slice(&bytes).ok());
    let ops = interface
        .as_ref()
        .and_then(|interface| interface.get_definition(schema::roots(interface)?.op));
    Ok(match ops {
        Some(Definition::Enum { variants, .. }) => {
            variants.iter().any(|(at, ..)| *at == i64::from(*tag))
        }
        _ => true,
    })
}

enum Taker {
    Accounts(Vec<u64>),
    Program(Runner, u64, Open<CheckOffer>),
}

fn taker(ctx: &QueryCtx, check: &CheckRow) -> Result<Taker, Error> {
    let run = load_run(ctx, check.run)?;
    let offer = offer_of(ctx, &run, check)?;
    let accounts = &run.job(&check.job)?.runners;
    if !accounts.is_empty() {
        return Ok(Taker::Accounts(accounts.clone()));
    }
    let runner = params(ctx)?.runner.ok_or_else(|| wrong_state(NO_RUNNER))?;
    let account = identity_contract::account_of(ctx, &runner.program)?
        .ok_or_else(|| not_found(format!("{} holds no account to run as", runner.program)))?;
    Ok(Taker::Program(runner, account, offer.into()))
}

pub(crate) fn params(ctx: &QueryCtx) -> Result<Params, Error> {
    match entry_of(ctx, &ctx.env().program)? {
        Some(entry) => decoded(PROGRAM, "Params", &entry.params),
        None => Ok(Params::default()),
    }
}

fn entry_of(ctx: &QueryCtx, program: &ProgramId) -> Result<Option<Entry>, Error> {
    use programs_contract::{Query, Reply};
    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
    match ctx.query::<Query, Reply>(programs.clone(), &Query::Program(program.clone()))? {
        Reply::Program { entry, .. } => Ok(entry),
        other => Err(unexpected_reply(&programs, "Program", &other)),
    }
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
        keep: format!(
            "/home/{}/checks/{}/{}/{}/{}-{}",
            ctx.env().program,
            run.repo,
            run.commit,
            file_name(run),
            job.id,
            check.attempt
        ),
        outputs: job.outputs.clone(),
        cache: Cache {
            line: format!("{name} {}", cache.branch),
            writes: cache.writes,
        },
        ahead: run.awaited.0 || !matches!(run.event, Event::Push { .. }),
        first: Later(lines::a_merge_waits(ctx, run)?),
    })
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
                    "what `{}` left is gone, let go of as a newer run of this file passed or its change ended: run check {} again first, then this one",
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
    let withdrawn = Asked::Withdrawn {
        check: check.id,
        at: check.at.clone(),
    };
    let asked = [handed.deliver.clone(), abi::encode(&withdrawn)].concat();
    ctx.emit_raw(program, asked, Reply::Wanted);
    Ok(())
}

fn program_of(ctx: &QueryCtx, account: u64) -> Result<Option<ProgramId>, Error> {
    use identity_contract::{Kind, Query, Reply};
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
