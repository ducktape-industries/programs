//! compute as the runner of a CI program's checks, by that program's own contract
//! (`ci_contract::runner`): a check offered is one run, claimed as compute takes it and reported as
//! it ends; a check withdrawn cancels its run.
use std::num::NonZeroU32;

use ::program::{Ctx, Error, ExecCtx, ProgramId, Reply, invalid, not_found};
use ci_contract::Op as Said;
use ci_contract::runner::{self, Asked, CheckOffer, From};
use halo_queue::Delivery;
use store::Map;

use crate::{
    Body, Cache, Ended, File, Forge, Id, Input, Keep, KeptFiles, Outcome, Outputs, PROGRAM, Run,
    Source, Target, Want, asker,
};

pub const CHECK_OF: Map<u64, u64> = Map::new("check_of/");

pub(crate) async fn asked(ctx: &Ctx, asked: Asked) -> Result<(), Error> {
    match asked {
        Asked::Offered(offer) => {
            let offer = offer.read();
            let offer = offer.ok_or_else(|| invalid("the check offered does not read"))?;
            offered(ctx, offer).await
        }
        Asked::Withdrawn { check, at } => {
            let run = at.as_deref().and_then(run_at).ok_or_else(|| {
                not_found(format!("check {check} was claimed by no run of compute's"))
            })?;
            crate::cancel(ctx, run).await
        }
    }
}

async fn offered(ctx: &Ctx, offer: CheckOffer) -> Result<(), Error> {
    let program = ctx.env().sending_program()?;
    let check = offer.check;
    let of_the_check = Run {
        account: asker(ctx)?,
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
        let claim = Said::Claim {
            check,
            at: Some(address(id)),
        };
        ctx.emit(program, &claim, Reply::Wanted);
        Ok(())
    })
    .await
}

fn address(run: u64) -> String {
    let run = run.to_string();
    ducklink::path(PROGRAM, &["run", run.as_str()]).unwrap_or(run)
}

fn run_at(address: &str) -> Option<u64> {
    let (_, run) = address.rsplit_once('/')?;
    run.parse().ok()
}

pub(crate) fn kept(
    ctx: &ExecCtx,
    id: u64,
    program: &ProgramId,
    run: &Run,
    kept: &KeptFiles,
    ended: &Ended,
) -> Result<(), Error> {
    let Some(check) = CHECK_OF.get(ctx, &id)? else {
        return Ok(());
    };
    let outputs = kept.outputs.iter().map(|output| runner::CheckOutput {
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
