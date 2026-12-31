//! A workflow file, `.forge/workflows/<name>.toml`: the events that run it, its jobs, each one
//! check, and the place told of a red push or dispatch. The README's table is its whole format.
use std::collections::{BTreeMap, BTreeSet};

use forge_ci_contract::Event;
use forge_ci_contract::runner::Keep;
use serde::Deserialize;
use subscriber_trait::{lineage, spelled};

use crate::jobs;

pub(crate) use forge_ci_contract::WORKFLOWS;

pub(crate) fn is_a_workflow(file: &str) -> bool {
    file.ends_with(".toml")
}

const LABEL_OF_THE_OLD_RUNNER: &str = "pods";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    name: Option<String>,
    on: On,
    jobs: Vec<JobFile>,
    notify: Option<Notify>,
}

/// A conversation of any program: `program = "ducktape-industries/chat"`, `kind = "room"` and the
/// room's `id`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(
    deny_unknown_fields,
    expecting = "a conversation, as { program, kind, id }"
)]
pub(crate) struct Notify {
    pub(crate) program: String,
    pub(crate) kind: String,
    pub(crate) id: String,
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
    awaited: bool,
    #[serde(default)]
    stands: bool,
    #[serde(default)]
    dispatch: Vec<String>,
    #[serde(default)]
    announced: Vec<String>,
}

fn by_trigger() -> bool {
    true
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct JobFile {
    id: String,
    #[serde(default)]
    runs_on: Vec<String>,
    #[serde(default)]
    image: String,
    steps: Vec<String>,
    #[serde(default)]
    env: BTreeMap<String, String>,
    #[serde(default)]
    inputs: Vec<InputFile>,
    #[serde(default)]
    needs: Vec<String>,
    runners: Option<Vec<u64>>,
    outputs: Option<String>,
    keep: Option<String>,
    #[serde(default)]
    with: toml::Table,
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

#[derive(Clone, Debug)]
pub(crate) enum Named {
    Files(String),
    Forge { repo: String, rev: String },
}

#[derive(Clone, Debug)]
pub(crate) struct Planned {
    pub(crate) id: String,
    pub(crate) runs_on: Vec<String>,
    pub(crate) toolchain: Option<String>,
    pub(crate) steps: Vec<String>,
    pub(crate) env: Vec<(String, String)>,
    pub(crate) inputs: Vec<(String, Named)>,
    pub(crate) needs: Vec<String>,
    pub(crate) runners: Vec<u64>,
    pub(crate) outputs: Keep,
    pub(crate) with: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StartedRun {
    GoesOnBeside,
    IsReplaced,
    IsWaitedFor,
}

impl StartedRun {
    fn named(supersede: Option<&str>) -> StartedRun {
        match supersede {
            Some("latest") => StartedRun::IsReplaced,
            Some("waiting") => StartedRun::IsWaitedFor,
            _ => StartedRun::GoesOnBeside,
        }
    }
}

pub(crate) struct Workflow {
    pub(crate) started_run: StartedRun,
    pub(crate) awaited: bool,
    pub(crate) stands: bool,
    pub(crate) name: Option<String>,
    pub(crate) notify: Option<Notify>,
    push: Vec<String>,
    opened: bool,
    updated: bool,
    trigger: bool,
    dispatch: Vec<String>,
    pub(crate) announced: Vec<String>,
    pub(crate) jobs: Vec<Planned>,
}

const CHANGE_EVENTS: [&str; 2] = ["opened", "updated"];

pub(crate) fn starts_on(parsed: &Result<Workflow, String>, event: &Event) -> bool {
    match parsed {
        Ok(workflow) => workflow.starts_on(event),
        Err(_) => !matches!(event, Event::Announced { .. }),
    }
}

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
    let announced = addresses(&file.on.announced)?;
    let mut ids = BTreeSet::new();
    let mut jobs = Vec::new();
    for job in file.jobs {
        if !ids.insert(job.id.clone()) {
            return Err(format!(
                "two jobs are named {:?}: give each job a distinct name",
                job.id
            ));
        }
        jobs.push(planned(job)?);
    }
    for job in &jobs {
        needs_hold(job, &jobs)?;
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
        started_run: StartedRun::named(file.on.supersede.as_deref()),
        awaited: file.on.awaited,
        stands: file.on.stands,
        name: file.name,
        notify: file.notify,
        opened: names("opened"),
        updated: names("updated"),
        trigger: file.on.trigger,
        dispatch: file.on.dispatch,
        announced,
        push: file.on.push,
        jobs,
    })
}

fn addresses(named: &[String]) -> Result<Vec<String>, String> {
    let mut addresses: Vec<String> = Vec::new();
    for address in named {
        let spelled = spelled(address).ok_or_else(|| {
            format!(
                "on.announced takes addresses of this network, like \"@ducktape-industries/feeds/bakery-news\", not {address:?}"
            )
        })?;
        let is_above = |one: &str, other: &str| {
            lineage(other).is_some_and(|above| above.iter().any(|named| named == one))
        };
        let twice = |other: &&String| is_above(other, &spelled) || is_above(&spelled, other);
        if let Some(other) = addresses.iter().find(twice) {
            return Err(format!(
                "on.announced names {spelled} and {other}, and what is announced at one reaches the other: keep the shorter"
            ));
        }
        addresses.push(spelled);
    }
    Ok(addresses)
}

fn planned(job: JobFile) -> Result<Planned, String> {
    if job.runners.as_ref().is_some_and(Vec::is_empty) {
        return Err(format!(
            "job {:?}: runners names at least one account; leave it out to run on this network's own runner",
            job.id
        ));
    }
    let mut inputs = Vec::new();
    for input in job.inputs {
        let named = match (input.files, input.forge) {
            (Some(files), None) => Named::Files(files),
            (None, Some(forge)) => Named::Forge {
                repo: forge.repo,
                rev: forge.rev,
            },
            _ => {
                return Err(format!(
                    "job {:?}: input {:?} names exactly one of files and forge",
                    job.id, input.path
                ));
            }
        };
        inputs.push((input.path, named));
    }
    let outputs = match (job.keep.as_deref(), job.outputs) {
        (None | Some("blobs"), kind) => Keep::Blobs { kind },
        (Some("files"), None) => Keep::Files,
        (Some("files"), Some(_)) => {
            return Err(format!(
                "job {:?}: outputs names the blob kind of outputs kept as blobs, and this job keeps them in files",
                job.id
            ));
        }
        (Some(other), _) => {
            return Err(format!(
                "job {:?}: keep takes \"files\" or \"blobs\", not {other:?}",
                job.id
            ));
        }
    };
    let said_already = jobs::said_already();
    if let Some(word) = job.with.keys().find(|word| said_already.contains(*word)) {
        return Err(format!(
            "job {:?}: with takes what this file has no key of its own for, and forge-ci says {word:?} of every run itself",
            job.id
        ));
    }
    let with = (!job.with.is_empty())
        .then(|| serde_json::to_string(&job.with))
        .transpose()
        .map_err(|fault| format!("job {:?}: with does not read as JSON: {fault}", job.id))?;
    let mut runs_on = job.runs_on;
    runs_on.retain(|label| label != LABEL_OF_THE_OLD_RUNNER);
    Ok(Planned {
        id: job.id,
        runs_on,
        toolchain: Some(job.image).filter(|image| !image.is_empty()),
        steps: job.steps,
        env: job.env.into_iter().collect(),
        inputs,
        needs: job.needs,
        runners: job.runners.unwrap_or_default(),
        outputs,
        with,
    })
}

fn needs_hold(job: &Planned, jobs: &[Planned]) -> Result<(), String> {
    let id = &job.id;
    if job.needs.contains(id) {
        return Err(format!("job {id:?} needs itself"));
    }
    for need in &job.needs {
        let Some(needed) = jobs.iter().find(|other| &other.id == need) else {
            return Err(format!(
                "job {id:?} needs {need:?}, which is no job of this file"
            ));
        };
        if needed.outputs == Keep::Files {
            return Err(format!(
                "job {id:?} needs {need:?}, which keeps its outputs in files, not as the blobs a need places"
            ));
        }
    }
    Ok(())
}

fn looped(jobs: &[Planned]) -> Vec<String> {
    let mut taken: BTreeSet<&str> = BTreeSet::new();
    loop {
        let ready: Vec<&str> = jobs
            .iter()
            .filter(|job| !taken.contains(job.id.as_str()))
            .filter(|job| job.needs.iter().all(|need| taken.contains(need.as_str())))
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
    pub(crate) fn starts_on(&self, event: &Event) -> bool {
        match event {
            Event::Push { reference } => {
                let branch = reference.strip_prefix(b"refs/heads/".as_slice());
                self.push.iter().any(|named| match named.strip_suffix('*') {
                    Some(head) => branch.is_some_and(|branch| branch.starts_with(head.as_bytes())),
                    None => branch == Some(named.as_bytes()),
                })
            }
            Event::Opened { .. } => self.opened,
            Event::Updated { .. } => self.updated,
            Event::Trigger => self.trigger,
            Event::Dispatch { event_type } => self.dispatch.contains(event_type),
            Event::Merge { .. } => false,
            Event::Announced { address } => self.announced.contains(address),
        }
    }

    pub(crate) fn told_beside(&self) -> Vec<(String, String)> {
        let of_a_job = |job: &Planned| Some((job.id.clone(), job.with.clone()?));
        self.jobs.iter().filter_map(of_a_job).collect()
    }

    pub(crate) fn only(self, wanted: &[String]) -> Workflow {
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
        let mut jobs = self.jobs;
        jobs.retain(|job| kept.contains(&job.id));
        Workflow { jobs, ..self }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TWO_JOBS: &str = r#"
[on]
push = ["main"]
[[jobs]]
id = "build"
runs-on = ["pods", "trusted"]
keep = "files"
steps = ["true"]
[[jobs]]
id = "pack"
runs-on = []
outputs = "program"
steps = ["true"]
"#;

    fn refused(text: &str) -> String {
        parse(text).err().expect("refused")
    }

    #[test]
    fn a_job_says_where_its_outputs_go() {
        let parsed = parse(TWO_JOBS).expect("parses");
        assert_eq!(parsed.jobs[0].outputs, Keep::Files);
        assert_eq!(
            parsed.jobs[1].outputs,
            Keep::Blobs {
                kind: Some("program".into())
            }
        );
        let both = TWO_JOBS.replace(
            "keep = \"files\"",
            "keep = \"files\"\noutputs = \"program\"",
        );
        assert!(refused(&both).contains("this job keeps them in files"));
        let unknown = TWO_JOBS.replace("keep = \"files\"", "keep = \"disk\"");
        assert!(refused(&unknown).contains("not \"disk\""));
    }

    #[test]
    fn a_job_says_with_only_what_forge_ci_says_nothing_of() {
        let saying = |words: &str| {
            TWO_JOBS.replace(
                "outputs = \"program\"",
                &format!("outputs = \"program\"\nwith = {words}"),
            )
        };
        let parsed = parse(&saying("{ reads = \"nothing\" }")).expect("parses");
        let told = [("pack".to_owned(), r#"{"reads":"nothing"}"#.to_owned())];
        assert_eq!(parsed.told_beside(), told);
        for word in [
            "label",
            "toolchain",
            "command",
            "env",
            "workdir",
            "inputs",
            "keep",
            "cache",
            "ahead",
            "turn",
        ] {
            let why = refused(&saying(&format!("{{ {word} = \"first\" }}")));
            assert!(why.contains(&format!("forge-ci says {word:?}")), "{why}");
        }
    }

    #[test]
    fn a_need_names_a_job_whose_outputs_it_can_place() {
        let needing = |need: &str| {
            TWO_JOBS.replace(
                "outputs = \"program\"",
                &format!("outputs = \"program\"\nneeds = [\"{need}\"]"),
            )
        };
        assert!(refused(&needing("build")).contains("in files"));
        assert!(refused(&needing("pack")).contains("needs itself"));
        assert!(refused(&needing("ship")).contains("no job of this file"));
        assert!(refused(&needing("gates.toml#wasm")).contains("no job of this file"));
    }

    #[test]
    fn the_old_runners_label_asks_for_no_machine() {
        let parsed = parse(TWO_JOBS).expect("parses");
        assert_eq!(parsed.jobs[0].runs_on, ["trusted"]);
    }

    #[test]
    fn the_workflow_file_the_guide_shows_reads_and_asks_for_no_machine() {
        let guide = include_str!("../README.md");
        let shown = guide.split("```toml\n").nth(1).expect("a file shown");
        let (file, _) = shown.split_once("```").expect("a file shown whole");
        let parsed = parse(file).expect("parses");
        assert_eq!(parsed.jobs[0].id, "unit");
        assert!(parsed.jobs[0].runs_on.is_empty());
    }

    #[test]
    fn a_merge_run_holds_the_wanted_jobs_and_what_they_need() {
        let text = r#"
[on]
push = ["dev"]
[[jobs]]
id = "build"
runs-on = []
steps = ["true"]
[[jobs]]
id = "test"
runs-on = []
needs = ["build"]
steps = ["true"]
[[jobs]]
id = "lint"
runs-on = []
steps = ["true"]
"#;
        let kept = parse(text).expect("parses").only(&["test".to_owned()]);
        let ids: Vec<&str> = kept.jobs.iter().map(|job| job.id.as_str()).collect();
        assert_eq!(ids, ["build", "test"]);
    }
}
