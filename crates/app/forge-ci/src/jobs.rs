//! A check as a job of the `runner` trait: the command its steps make, on the inputs they need, with
//! what they leave handed over for forge-ci to hold.
use std::collections::BTreeSet;
use std::num::NonZeroU32;

use ::program::{Error, invalid};
use abi::open::Later;
use forge_ci_contract::runner::{self, CheckOffer, From};
use runner_trait::{Cache, File, Forge, Id, Input, Job, Keep, Outputs, Source, Target, Turn};
use serde_json::{Map, Value};

pub(crate) fn written(offer: &CheckOffer) -> Result<Vec<u8>, Error> {
    let job = job(offer).written();
    let Later(with) = &offer.with;
    if with.is_empty() {
        return Ok(job);
    }
    let read = |text: &[u8]| -> Result<Map<String, Value>, Error> {
        serde_json::from_slice(text).map_err(|fault| invalid(fault.to_string()))
    };
    let mut words = read(with.as_bytes())?;
    words.extend(read(&job)?);
    Ok(Value::Object(words).to_string().into_bytes())
}

/// The words of a run's job, which forge-ci alone says.
pub(crate) fn said_already() -> BTreeSet<String> {
    let whole = Job {
        label: Some(String::new()),
        toolchain: Some(String::new()),
        command: Vec::new(),
        env: Default::default(),
        workdir: Some(String::new()),
        inputs: Vec::new(),
        keep: Keep::default(),
        cache: Some(Cache {
            line: String::new(),
            writes: false,
        }),
        ahead: Some(false),
        turn: Some(Turn::Usual),
    };
    let words: Map<String, Value> = serde_json::from_slice(&whole.written()).unwrap_or_default();
    words.into_iter().map(|(word, _)| word).collect()
}

fn job(offer: &CheckOffer) -> Job {
    let Later(first) = offer.first;
    let workflow = offer.workflow.trim_end_matches(".toml");
    let label = format!(
        "check {} {}/{workflow}/{}",
        offer.check, offer.repo, offer.job
    );
    Job {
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
                outputs: Some(Outputs::Handed),
                kind: kind.clone(),
            },
        },
        cache: Some(Cache {
            line: offer.cache.line.clone(),
            writes: offer.cache.writes,
        }),
        ahead: (offer.ahead && !first).then_some(true),
        turn: first.then_some(Turn::First),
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
