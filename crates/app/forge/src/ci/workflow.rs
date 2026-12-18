//! A workflow file, `.forge/workflows/<name>.toml`: the events that run it (`on.push` branches, a
//! trailing `*` taking every branch that starts so, `on.change`, `on.dispatch`, `on.trigger`), its
//! jobs, each one check that keeps its outputs as blobs of its `outputs` kind or, with
//! `keep = "files"`, in files beside its log, and `notify.channel`.
use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use crate::{CiEvent, CiInput, CiJob};

pub const WORKFLOWS: &str = ".forge/workflows";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    name: Option<String>,
    on: On,
    jobs: Vec<JobFile>,
    notify: Option<NotifyFile>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NotifyFile {
    channel: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct On {
    #[serde(default)]
    push: Vec<String>,
    #[serde(default)]
    change: Vec<String>,
    #[serde(default = "by_trigger")]
    trigger: bool,
    supersede: Option<String>,
    #[serde(default)]
    dispatch: Vec<String>,
}

fn by_trigger() -> bool {
    true
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct JobFile {
    id: String,
    runs_on: Vec<String>,
    #[serde(default)]
    image: String,
    steps: Vec<String>,
    #[serde(default)]
    env: BTreeMap<String, String>,
    #[serde(default)]
    inputs: Vec<InputFile>,
    #[serde(default, rename = "cpu")]
    _cpu: Option<String>,
    #[serde(default, rename = "memory")]
    _memory: Option<String>,
    #[serde(default, rename = "scratch")]
    _scratch: Vec<String>,
    #[serde(default)]
    needs: Vec<String>,
    runners: Option<Vec<u64>>,
    outputs: Option<String>,
    keep: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InputFile {
    path: String,
    files: Option<String>,
    forge: Option<ForgeFile>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ForgeFile {
    repo: String,
    rev: String,
}

pub(crate) struct ForgeInput {
    pub(crate) path: String,
    pub(crate) repo: String,
    pub(crate) rev: String,
}

pub(crate) struct Workflow {
    pub(crate) latest: bool,
    pub(crate) name: Option<String>,
    pub(crate) notify: Option<String>,
    push: Vec<String>,
    opened: bool,
    updated: bool,
    trigger: bool,
    dispatch: Vec<String>,
    pub(crate) jobs: Vec<CiJob>,
    pub(crate) kinds: BTreeMap<String, String>,
    pub(crate) in_files: BTreeSet<String>,
    pub(crate) forge_inputs: Vec<(String, Vec<ForgeInput>)>,
}

const CHANGE_EVENTS: [&str; 2] = ["opened", "updated"];

pub(crate) fn parse(text: &str) -> Result<Workflow, String> {
    let file: File = toml::from_str(text).map_err(|error| error.to_string())?;
    let unknown = file
        .on
        .change
        .iter()
        .find(|event| !CHANGE_EVENTS.contains(&event.as_str()));
    if let Some(unknown) = unknown {
        return Err(format!(
            "on.change takes \"opened\" and \"updated\", not {unknown:?}"
        ));
    }
    let mut ids = BTreeSet::new();
    let mut jobs = Vec::new();
    let mut forge_inputs = Vec::new();
    let mut kinds = BTreeMap::new();
    let mut in_files = BTreeSet::new();
    for job in file.jobs {
        if !ids.insert(job.id.clone()) {
            return Err(format!(
                "two jobs are named {:?}: give each job a distinct name",
                job.id
            ));
        }
        if job.runners.as_ref().is_some_and(Vec::is_empty) {
            return Err(format!(
                "job {:?}: runners names at least one account; leave it out for a compute run",
                job.id
            ));
        }
        let mut inputs = Vec::new();
        let mut placed = Vec::new();
        for input in job.inputs {
            match (input.files, input.forge) {
                (Some(files), None) => inputs.push(CiInput {
                    path: input.path,
                    files,
                }),
                (None, Some(forge)) => placed.push(ForgeInput {
                    path: input.path,
                    repo: forge.repo,
                    rev: forge.rev,
                }),
                _ => {
                    return Err(format!(
                        "job {:?}: input {:?} names exactly one of files and forge",
                        job.id, input.path
                    ));
                }
            }
        }
        if !placed.is_empty() {
            forge_inputs.push((job.id.clone(), placed));
        }
        let keeps_in_files = match job.keep.as_deref() {
            None | Some("blobs") => false,
            Some("files") => true,
            Some(other) => {
                return Err(format!(
                    "job {:?}: keep takes \"files\" or \"blobs\", not {other:?}",
                    job.id
                ));
            }
        };
        if keeps_in_files && job.outputs.is_some() {
            return Err(format!(
                "job {:?}: outputs names the blob kind of outputs kept as blobs, and this job keeps them in files",
                job.id
            ));
        }
        if keeps_in_files {
            in_files.insert(job.id.clone());
        }
        if let Some(kind) = job.outputs {
            kinds.insert(job.id.clone(), kind);
        }
        jobs.push(CiJob {
            id: job.id,
            runs_on: job.runs_on,
            image: job.image,
            steps: job.steps,
            env: job.env.into_iter().collect(),
            inputs,
            needs: job.needs,
            runners: job.runners.unwrap_or_default(),
        });
    }
    for job in &jobs {
        let id = &job.id;
        if job.needs.contains(id) {
            return Err(format!("job {id:?} needs itself"));
        }
        let halved = job.needs.iter().find(|need| {
            need.split_once('#')
                .is_some_and(|(file, other)| file.is_empty() || other.is_empty())
        });
        if let Some(halved) = halved {
            return Err(format!(
                "job {id:?} needs {halved:?}: a job of another workflow of this commit is named <file>#<job>"
            ));
        }
        let unknown = job
            .needs
            .iter()
            .filter(|need| !need.contains('#'))
            .find(|need| !ids.contains(*need));
        if let Some(unknown) = unknown {
            return Err(format!(
                "job {id:?} needs {unknown:?}, which is no job of this file"
            ));
        }
        if let Some(kept) = job.needs.iter().find(|need| in_files.contains(*need)) {
            return Err(format!(
                "job {id:?} needs {kept:?}, which keeps its outputs in files, not as the blobs a need places"
            ));
        }
    }
    let looped = looped(&jobs);
    if !looped.is_empty() {
        return Err(format!(
            "jobs {} need each other in a loop",
            looped.join(", ")
        ));
    }
    let names = |event: &str| file.on.change.iter().any(|named| named == event);
    Ok(Workflow {
        latest: file.on.supersede.as_deref() == Some("latest"),
        name: file.name,
        notify: file.notify.map(|notify| notify.channel),
        opened: names("opened"),
        updated: names("updated"),
        trigger: file.on.trigger,
        dispatch: file.on.dispatch,
        push: file.on.push,
        jobs,
        kinds,
        in_files,
        forge_inputs,
    })
}

fn looped(jobs: &[CiJob]) -> Vec<String> {
    let mut taken: BTreeSet<&str> = BTreeSet::new();
    loop {
        let ready: Vec<&str> = jobs
            .iter()
            .filter(|job| !taken.contains(job.id.as_str()))
            .filter(|job| {
                job.needs
                    .iter()
                    .all(|need| need.contains('#') || taken.contains(need.as_str()))
            })
            .map(|job| job.id.as_str())
            .collect();
        if ready.is_empty() {
            break;
        }
        taken.extend(ready);
    }
    jobs.iter()
        .map(|job| job.id.clone())
        .filter(|id| !taken.contains(id.as_str()))
        .collect()
}

impl Workflow {
    pub(crate) fn starts_on(&self, event: &CiEvent) -> bool {
        match event {
            CiEvent::Push { reference } => {
                let branch = reference.strip_prefix(b"refs/heads/".as_slice());
                self.push.iter().any(|named| match named.strip_suffix('*') {
                    Some(head) => branch.is_some_and(|branch| branch.starts_with(head.as_bytes())),
                    None => branch == Some(named.as_bytes()),
                })
            }
            CiEvent::Opened { .. } => self.opened,
            CiEvent::Updated { .. } => self.updated,
            CiEvent::Manual => self.trigger,
            CiEvent::Dispatch { event_type } => self.dispatch.contains(event_type),
            CiEvent::Merge { .. } => false,
        }
    }

    pub(crate) fn only(self, wanted: &[String]) -> Vec<CiJob> {
        let mut kept: BTreeSet<String> = wanted.iter().cloned().collect();
        loop {
            let needed: Vec<String> = self
                .jobs
                .iter()
                .filter(|job| kept.contains(&job.id))
                .flat_map(|job| job.needs.iter().cloned())
                .filter(|need| !kept.contains(need))
                .collect();
            if needed.is_empty() {
                break;
            }
            kept.extend(needed);
        }
        self.jobs
            .into_iter()
            .filter(|job| kept.contains(&job.id))
            .collect()
    }
}
