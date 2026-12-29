//! A run's body read as the Steps its halo runs: its files and blobs placed, each forge input fetched by
//! its own step through a git line no other step sees, what earlier runs kept (`times`, `sources`) given
//! to its build line, the requester's command, then that kept again.
use std::collections::BTreeSet;
use std::num::NonZeroU32;

use abi::role::halo::{Content, Keep, KeptAs, Line, LineUse, Place, Step, Steps};
use compute::{Cache, Forge, Id, Job, Offer, Outputs, Source};

use crate::{sources, times};

pub const OUTPUT: &str = "output";
pub const LENT: &str = "git-remote-duck";
pub const GIT_LINE: &str = "git";
pub const NETWORK: &str = "${DUCKTAPE_NETWORK}";
const URL: &str = "FORGE_URL";
const WORK: &str = "work";
const OUT: &str = "out";
const TIMES: &str = "times";
const SOURCES: &str = "sources";
const UNFETCHED: &str = "unfetched";
const CACHE: &str = "cache";
const GIT: &str = "git";
const OBJECT_ID: &str = "full object id in lowercase hex";

const FETCH: &str = r#"set -eu
at=$1 commit=$2 depth=$3 store=$4 branch=$5 target=$6 tdepth=$7 url=$FORGE_URL
here=$(pwd)
: > unfetched/source
fetched() {
  if [ -n "$2" ] && ! git -C "$store" rev-parse --quiet --verify refs/fetched/last >/dev/null; then
    git -C "$at" fetch --quiet --no-tags --depth="$2" origin "$1"
    return
  fi
  git -C "$store" fetch --quiet --no-tags origin "$1"
  git -C "$store" update-ref refs/fetched/last "$1"
  if [ -n "$2" ]; then
    git -C "$at" fetch --quiet --no-tags --depth="$2" "file://$here/$store" "$1"
  else
    cp -Rf "$store/objects/." "$at/.git/objects/"
  fi
}
git init --quiet --bare "$store"
git -C "$store" config remote.origin.url "$url"
git -C "$store" config uploadpack.allowAnySHA1InWant true
git -C "$store" config gc.autoDetach false
git init --quiet "$at"
git -C "$at" remote add origin "$url"
fetched "$commit" "$depth"
if [ -n "$branch" ]; then
  fetched "$target" "$tdepth"
  git -C "$at" update-ref "refs/remotes/origin/$branch" "$target"
fi
git -C "$at" update-ref refs/placed/commit "$commit"
git -C "$at" -c advice.detachedHead=false checkout --quiet "$commit"
rm unfetched/source
"#;

#[derive(Debug, PartialEq, Eq)]
pub struct Workload {
    pub toolchain: Option<String>,
    pub command: Vec<String>,
    pub env: Vec<(String, String)>,
    pub workdir: Option<String>,
    pub inputs: Vec<Input>,
    pub outputs: KeptAs,
    pub cache: Option<Cache>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Input {
    pub path: String,
    pub at: String,
    pub source: Source,
}

impl Workload {
    pub fn read(asked: Job) -> Result<Workload, String> {
        let env = (asked.env.into_iter().map(env_pair)).collect::<Result<Vec<_>, String>>()?;
        let inputs = (asked.inputs.into_iter().map(input)).collect::<Result<Vec<_>, String>>()?;
        apart(&inputs)?;
        let workdir = (asked.workdir.map(|path| within(WORK, &path))).transpose()?;
        Ok(Workload {
            toolchain: asked.toolchain,
            command: asked.command,
            env,
            workdir,
            inputs,
            outputs: outputs(asked.keep)?,
            cache: asked.cache,
        })
    }
}

pub fn steps(name: String, run: &Workload, requester: u64, offer: &Offer) -> Result<Steps, String> {
    let (line, writes) = match &run.cache {
        Some(Cache { line, writes }) => (format!("{requester} {line}"), *writes),
        None => (requester.to_string(), true),
    };
    let mut lines = vec![Line {
        name: line,
        at: CACHE.into(),
    }];
    let build = LineUse { line: 0, writes };
    let mut places = Vec::new();
    let mut steps = Vec::new();
    let mut fetched = Vec::new();
    for input in &run.inputs {
        let path = input.at.clone();
        match &input.source {
            Source::Files(file) => {
                return Err(format!(
                    "{} was not read from files as the run was asked: ask the run again",
                    file.path
                ));
            }
            Source::Chunks(chunks) => places.push(placed(path, chunks_of(chunks))),
            Source::Blob(Id(blob)) => places.push(placed(path, Content::Blob(*blob))),
            Source::Forge(asked) => {
                let url = forge::repo_link(NETWORK, &asked.repo)
                    .ok_or("forge's id is no link segment")?;
                steps.push(fetch(&input.at, &url, asked));
                fetched.push(input.at.clone());
            }
        }
    }
    let has_forge_inputs = !fetched.is_empty();
    let mut keep = vec![Keep {
        folder: OUT.into(),
        kept: run.outputs.clone(),
    }];
    if has_forge_inputs {
        keep.push(Keep {
            folder: UNFETCHED.into(),
            kept: KeptAs::Files,
        });
        lines.push(Line {
            name: GIT_LINE.into(),
            at: GIT.into(),
        });
        lines.push(Line {
            name: format!("fetched {SOURCES} {requester} {}", repos(&run.inputs)),
            at: SOURCES.into(),
        });
    }
    let kept_sources = LineUse {
        line: 2,
        writes: true,
    };
    let by_its_toolchain = |script| Step {
        toolchain: run.toolchain.clone(),
        ..shell(script, SOURCES, Vec::new(), vec![build, kept_sources])
    };
    let given = shell(times::GIVE_BACK, TIMES, fetched.clone(), vec![build]);
    steps.push(given);
    if has_forge_inputs {
        steps.push(by_its_toolchain(sources::START));
    }
    let mut env = run.env.clone();
    for (name, folder) in [("OUT", OUT), ("WORK", WORK), ("CACHE", CACHE)] {
        env.push((name.into(), format!("${{TREE}}/{folder}")));
    }
    steps.push(Step {
        argv: run.command.clone(),
        env,
        workdir: Some(run.workdir.clone().unwrap_or_else(|| WORK.into())),
        toolchain: run.toolchain.clone(),
        lines: vec![build],
        lend: vec![LENT.into()],
    });
    if writes {
        steps.push(shell(times::KEEP, TIMES, fetched, vec![build]));
    }
    if has_forge_inputs {
        steps.push(by_its_toolchain(sources::KEEP));
    }
    Ok(Steps {
        name,
        read: offer.read.clone(),
        toolchains: offer.toolchains.clone(),
        connect: offer.connect.clone(),
        lines,
        places,
        steps,
        keep,
    })
}

pub fn kept_at(keep: &str, path: &str) -> String {
    format!("{}/{path}", keep.trim_end_matches('/'))
}

pub fn says_unfetched(path: &str) -> bool {
    path.split_once('/')
        .is_some_and(|(folder, _)| folder == UNFETCHED)
}

pub fn output_at(path: &str) -> String {
    path.strip_prefix("out/").unwrap_or(path).to_owned()
}

fn chunks_of(chunks: &[Id]) -> Content {
    Content::Chunks(chunks.iter().map(|Id(chunk)| *chunk).collect())
}

fn placed(path: String, content: Content) -> Place {
    Place {
        path,
        content,
        exec: false,
    }
}

fn shell(script: &str, name: &str, args: Vec<String>, lines: Vec<LineUse>) -> Step {
    let head = ["sh", "-c", script, name].map(str::to_owned);
    Step {
        argv: head.into_iter().chain(args).collect(),
        env: Vec::new(),
        workdir: None,
        toolchain: None,
        lines,
        lend: vec![LENT.into()],
    }
}

fn fetch(at: &str, url: &str, asked: &Forge) -> Step {
    let count =
        |depth: Option<NonZeroU32>| depth.map(|depth| depth.to_string()).unwrap_or_default();
    let target = asked.target.as_ref();
    let args = vec![
        at.to_owned(),
        asked.commit.clone(),
        count(asked.depth),
        format!("{GIT}/{}.git", asked.repo),
        target
            .map(|target| target.branch.clone())
            .unwrap_or_default(),
        target
            .map(|target| target.commit.clone())
            .unwrap_or_default(),
        count(target.and_then(|target| target.depth)),
    ];
    let git = LineUse {
        line: 1,
        writes: true,
    };
    Step {
        env: vec![(URL.into(), url.to_owned())],
        ..shell(FETCH, "fetch", args, vec![git])
    }
}

fn repos(inputs: &[Input]) -> String {
    let named: BTreeSet<&str> = inputs
        .iter()
        .filter_map(|input| match &input.source {
            Source::Forge(asked) => Some(asked.repo.as_str()),
            Source::Files(_) | Source::Chunks(_) | Source::Blob(_) => None,
        })
        .collect();
    named.into_iter().collect::<Vec<_>>().join(" ")
}

fn env_pair((name, value): (String, String)) -> Result<(String, String), String> {
    let named = !name.is_empty() && !name.contains(['=', '\0']);
    match named && !value.contains('\0') {
        true => Ok((name, value)),
        false => Err(format!(
            "env {name:?} is no NAME=VALUE: a name is not empty and holds no = or NUL, and a \
             value holds no NUL"
        )),
    }
}

fn parts(path: &str) -> Result<Vec<&str>, String> {
    let parts = path
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".");
    let parts: Vec<&str> = parts.collect();
    match parts.contains(&"..") {
        true => Err(format!("{path} reaches outside the run's work tree")),
        false => Ok(parts),
    }
}

fn within(root: &str, path: &str) -> Result<String, String> {
    let parts = parts(path)?;
    Ok(std::iter::once(root)
        .chain(parts)
        .collect::<Vec<_>>()
        .join("/"))
}

fn apart(inputs: &[Input]) -> Result<(), String> {
    let mut held: Vec<(Vec<&str>, &str)> = (inputs.iter())
        .map(|input| (input.at.split('/').collect(), input.path.as_str()))
        .collect();
    held.sort();
    let overlapping = (held.windows(2)).find(|pair| pair[1].0.starts_with(&pair[0].0));
    match overlapping {
        Some([(_, outer), (_, inner)]) => Err(format!(
            "inputs {outer:?} and {inner:?} overlap: each input holds its own part of the work \
             tree, and no other input lies in or above it"
        )),
        _ => Ok(()),
    }
}

fn outputs(keep: compute::Keep) -> Result<KeptAs, String> {
    if !keep.kind.as_deref().is_none_or(blob::is_kind) {
        return Err("keep.kind is a blob kind: one non-empty word without spaces or NUL".into());
    }
    match (keep.outputs, keep.kind) {
        (None | Some(Outputs::Files), None) => Ok(KeptAs::Files),
        (None | Some(Outputs::Blobs | Outputs::Handed), Some(kind)) => Ok(KeptAs::Blobs { kind }),
        (Some(Outputs::Blobs | Outputs::Handed), None) => Ok(KeptAs::Blobs {
            kind: OUTPUT.to_owned(),
        }),
        (Some(Outputs::Files), Some(_)) => Err(
            "keep.kind is the kind each file in out is put as a blob, so it does not go with \
             outputs files"
                .into(),
        ),
    }
}

fn input(asked: compute::Input) -> Result<Input, String> {
    let compute::Input { path, source } = asked;
    if let Source::Forge(forge) = &source {
        fetchable(forge)?;
    }
    let at = within(WORK, &path)?;
    Ok(Input { path, at, source })
}

fn fetchable(asked: &Forge) -> Result<(), String> {
    let repository = forge::valid_repo_name(&asked.repo);
    checked("repo", &asked.repo, repository, "repository name")?;
    checked("commit", &asked.commit, object_id(&asked.commit), OBJECT_ID)?;
    let Some(target) = &asked.target else {
        return Ok(());
    };
    let branch = branch_name(&target.branch);
    checked("branch", &target.branch, branch, "branch name git takes")?;
    checked(
        "commit",
        &target.commit,
        object_id(&target.commit),
        OBJECT_ID,
    )
}

fn checked(field: &str, read: &str, valid: bool, what: &str) -> Result<(), String> {
    match valid {
        true => Ok(()),
        false => Err(format!("a forge input's {field} {read:?} is no {what}")),
    }
}

fn branch_name(text: &str) -> bool {
    let forbidden = |byte: u8| byte.is_ascii_control() || b" ~^:?*[\\".contains(&byte);
    let component =
        |part: &str| !part.is_empty() && !part.starts_with('.') && !part.ends_with(".lock");
    !text.starts_with('-')
        && text != "@"
        && !text.ends_with('.')
        && !text.contains("..")
        && !text.contains("@{")
        && !text.bytes().any(forbidden)
        && text.split('/').all(component)
}

fn object_id(text: &str) -> bool {
    let sized = text.len() == 40 || text.len() == 64;
    sized && (text.bytes()).all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}
