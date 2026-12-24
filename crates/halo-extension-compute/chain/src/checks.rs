//! compute as the runner of a CI program's checks, by that program's own contract
//! (`forge_ci_contract::runner`): a check offered is one run, claimed as a node is first handed it and
//! reported however it ends; a check withdrawn cancels its run.
use std::num::NonZeroU32;

use ::program::{Ctx, Error, ExecCtx, ProgramId, Reply, invalid, not_found, wrong_state};
use forge_ci_contract::Op as Said;
use forge_ci_contract::runner::{self, Asked, CheckOffer, From};
use halo_queue::Delivery;
use identity_contract::AccountNumber;
use store::{Map, Set};

use crate::{
    Body, Cache, Call, Ended, Event, File, Forge, Id, Input, Keep, Outcome, Output, Outputs,
    PROGRAM, Run, Source, Target, Told, Want, asked_by, asker, unanswered,
};

pub const CHECK_OF: Map<u64, u64> = Map::new("check_of/");
pub const RUN_OF: Map<(AccountNumber, u64), u64> = Map::new("run_of/");
pub const UNCLAIMED: Set<u64> = Set::new("unclaimed/");

pub(crate) async fn asked(ctx: &Ctx, asked: Asked) -> Result<(), Error> {
    match asked {
        Asked::Offered(offer) => {
            let offer = offer.read();
            let offer = offer.ok_or_else(|| invalid("the check offered does not read"))?;
            offered(ctx, offer).await
        }
        Asked::Withdrawn { check, at } => {
            let run = run_of(ctx, check, at.as_deref())?
                .ok_or_else(|| not_found(format!("no open run is check {check}")))?;
            crate::cancel(ctx, run).await
        }
    }
}

pub(crate) fn run_of(ctx: &ExecCtx, check: u64, at: Option<&str>) -> Result<Option<u64>, Error> {
    match at {
        Some(claimed_at) => Ok(run_at(claimed_at)),
        None => RUN_OF.get(ctx, &(asker(ctx)?, check)),
    }
}

async fn offered(ctx: &Ctx, offer: CheckOffer) -> Result<(), Error> {
    let check = offer.check;
    let account = asker(ctx)?;
    let of_the_check = Run {
        account,
        body: body(&offer).written(),
        want: Want {
            labels: offer.runs_on,
        },
        every: 0,
        keep: offer.keep,
    };
    let untold = Delivery::Events {
        deliver: Vec::new(),
    };
    crate::run_it(ctx, of_the_check, untold, None, None, |id| {
        CHECK_OF.put(ctx, &id, &check);
        RUN_OF.put(ctx, &(account, check), &id);
        UNCLAIMED.insert(ctx, &id);
        Ok(())
    })
    .await
}

pub(crate) fn taken(ctx: &ExecCtx, call: &Call) -> Result<(), Error> {
    let check = CHECK_OF.get(ctx, &call.id)?;
    let Some(check) = check.filter(|_| UNCLAIMED.has(ctx, &call.id)) else {
        return Ok(());
    };
    let claim = Said::Claim {
        check,
        at: Some(address(call.id)),
    };
    ctx.emit(call.requester.clone(), &claim, Reply::Wanted);
    UNCLAIMED.remove(ctx, &call.id);
    Ok(())
}

fn address(run: u64) -> String {
    let run = run.to_string();
    ducklink::path(PROGRAM, &["run", run.as_str()]).unwrap_or(run)
}

fn run_at(address: &str) -> Option<u64> {
    let (_, run) = address.rsplit_once('/')?;
    run.parse().ok()
}

pub(crate) fn refused(ctx: &ExecCtx, event: &Event) -> Result<(), Error> {
    if !CHECK_OF.has(ctx, &event.id) {
        return Ok(());
    }
    let Ok(Some(Told::Refused(refused))) = Told::read(&event.data) else {
        return Ok(());
    };
    let Some((program, run)) = asked_by(ctx, event.id) else {
        return Ok(());
    };
    let why = wrong_state(refused.error);
    let ended = unanswered(event.id, Outcome::Errored, &why);
    report(ctx, &program, &run, &ended, &[])
}

pub(crate) fn report(
    ctx: &ExecCtx,
    program: &ProgramId,
    run: &Run,
    ended: &Ended,
    outputs: &[Output],
) -> Result<(), Error> {
    let Some(check) = let_go(ctx, ended.run, run.account)? else {
        return Ok(());
    };
    let outputs = outputs.iter().map(|output| runner::CheckOutput {
        path: output.path.clone(),
        blob: output.blob,
        size: output.size,
    });
    let report = Said::Report {
        check,
        ended: match ended.outcome {
            Outcome::Passed => runner::Ended::Passed,
            Outcome::Failed => runner::Ended::Failed,
            Outcome::Errored | Outcome::Cancelled => runner::Ended::Errored,
        },
        summary: ended.line.clone(),
        log: ended.kept.is_some().then(|| format!("{}/log", run.keep)),
        outputs: outputs.collect(),
    };
    ctx.emit(program.clone(), &report, Reply::Wanted);
    Ok(())
}

pub(crate) fn let_go(
    ctx: &ExecCtx,
    run: u64,
    account: AccountNumber,
) -> Result<Option<u64>, Error> {
    let check = CHECK_OF.get(ctx, &run)?;
    if let Some(check) = check {
        CHECK_OF.remove(ctx, &run);
        RUN_OF.remove(ctx, &(account, check));
        UNCLAIMED.remove(ctx, &run);
    }
    Ok(check)
}

fn body(offer: &CheckOffer) -> Body {
    let workflow = offer.workflow.trim_end_matches(".toml");
    let label = format!(
        "check {} {}/{workflow}/{}",
        offer.check, offer.repo, offer.job
    );
    Body {
        label: Some(label),
        toolchain: offer.toolchain.clone(),
        command: vec!["sh".to_owned(), "-c".to_owned(), script(offer)],
        env: offer.env.iter().cloned().collect(),
        workdir: None,
        inputs: offer.inputs.iter().map(input).collect(),
        keep: match &offer.outputs {
            runner::Keep::Files => Keep {
                outputs: Some(Outputs::Files),
                kind: None,
            },
            runner::Keep::Blobs { kind } => Keep {
                outputs: Some(Outputs::Blobs),
                kind: kind.clone(),
            },
        },
        cache: Some(Cache {
            line: offer.cache.line.clone(),
            writes: offer.cache.writes,
        }),
        ahead: offer.ahead.then_some(true),
    }
}

fn input(input: &runner::Input) -> Input {
    let source = match &input.from {
        From::Files { path } => Source::Files(File {
            path: path.clone(),
            snapshot: None,
        }),
        From::Blob(blob) => Source::Blob(Id(*blob)),
        From::Forge {
            repo,
            commit,
            depth,
            beside,
        } => Source::Forge(Forge {
            repo: repo.clone(),
            commit: commit.clone(),
            depth: deep(*depth),
            target: beside.as_ref().map(|beside| Target {
                branch: beside.name.clone(),
                commit: beside.commit.clone(),
                depth: deep(beside.depth),
            }),
        }),
    };
    Input {
        path: input.path.clone(),
        source,
    }
}

fn deep(commits: u64) -> Option<NonZeroU32> {
    NonZeroU32::new(u32::try_from(commits).unwrap_or(u32::MAX))
}

fn script(offer: &CheckOffer) -> String {
    let work = format!("\"$WORK\"/{}", quoted(&offer.folder));
    let mut script = format!("set -e\nexport NEEDS=\"$WORK/needs\"\ncd {work}\n");
    for step in &offer.steps {
        let shown = quoted(&format!("$ {step}"));
        script.push_str(&format!("printf '%s\\n' {shown}\n{step}\n"));
    }
    script
}

fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}
