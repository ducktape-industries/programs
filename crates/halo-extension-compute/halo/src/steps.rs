//! A run's workload as the Steps its halo runs: its files and blobs placed, each forge input fetched by
//! its own step through a git line no other step sees, what earlier runs kept (`times`, `sources`) given
//! to its build line, the requester's command, then that kept again. Beside each step stands what it reads
//! of the network: the command what the run may, a fetch the repositories, and compute's own nothing.
use std::collections::BTreeSet;
use std::num::NonZeroU32;

use abi::role::halo::{Content, Keep, KeptAs, KeptFiles, Line, LineUse, Place, Reads, Step, Steps};
use compute::workload::{Input, WORK, Workload};
use compute::{Cache, Forge, Id, Offer, Source};

use crate::{sources, times};

pub const LENT: &str = "git-remote-duck";
pub const GIT_LINE: &str = "git";
pub const NETWORK: &str = "${DUCKTAPE_NETWORK}";
const URL: &str = "FORGE_URL";
const OUT: &str = "out";
const TIMES: &str = "times";
const SOURCES: &str = "sources";
const UNFETCHED: &str = "unfetched";
const CACHE: &str = "cache";
const GIT: &str = "git";

const FETCH: &str = r#"set -eu
at=$1 commit=$2 depth=$3 store=$4 branch=$5 target=$6 tdepth=$7 url=$FORGE_URL
from=origin
placed() {
  git -C "$at" update-ref "$1" "$2" 2>/dev/null || :
  git -C "$at" fetch --quiet --no-tags ${3:+--depth="$3"} "$from" "$2"
  git -C "$at" update-ref "$1" "$2"
}
: > unfetched/source
git init --quiet --bare "$store"
git -C "$store" config remote.origin.url "$url"
git -C "$store" config uploadpack.allowAnySHA1InWant true
git -C "$store" config gc.autoDetach false
git init --quiet "$at"
git -C "$at" remote add origin "$url"
whole=
if [ -z "$depth" ] || { [ -n "$target" ] && [ -z "$tdepth" ]; }; then
  whole=1
fi
if [ -n "$whole" ] || git -C "$store" rev-parse --quiet --verify refs/fetched/last >/dev/null; then
  from=file://$(pwd)/$store
  for wanted in "$commit" ${target:+"$target"}; do
    git -C "$store" fetch --quiet --no-tags origin "$wanted"
    git -C "$store" update-ref refs/fetched/last "$wanted"
  done
  if cp --reflink=always "$store/HEAD" "$at/.git/shares" 2>/dev/null; then
    cp --reflink=always -Rf "$store/objects/." "$at/.git/objects/"
  elif [ -n "$whole" ]; then
    cp -Rf "$store/objects/." "$at/.git/objects/"
  fi
  rm -f "$at/.git/shares"
fi
placed refs/placed/commit "$commit" "$depth"
if [ -n "$branch" ]; then
  placed "refs/remotes/origin/$branch" "$target" "$tdepth"
fi
git -C "$at" -c advice.detachedHead=false checkout --quiet "$commit"
rm unfetched/source
"#;

/// `forge` is the program that keeps this network's repositories, where one does, and `reads` what the
/// command reads. Answers as many reads as there are steps.
pub fn steps(
    name: String,
    run: &Workload,
    requester: u64,
    offer: &Offer,
    forge: Option<&str>,
    reads: Reads,
) -> Result<(Steps, Vec<Reads>), String> {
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
                if !is_a_place_of_its_own(&asked.repo) {
                    return Err(format!(
                        "a forge input's repo {:?} is no repository name",
                        asked.repo
                    ));
                }
                let forge = forge.ok_or("no program here keeps repositories")?;
                let kept_at = ducklink::path(forge, &[]);
                let kept_at = kept_at.ok_or("no program here keeps repositories")?;
                let url = format!("duck://{NETWORK}/{kept_at}/{}", asked.repo);
                let repositories = Reads::These(vec![forge.to_owned()]);
                steps.push((fetch(&input.at, &url, asked), repositories));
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
    steps.push((given, Reads::Nothing));
    if has_forge_inputs {
        steps.push((by_its_toolchain(sources::START), Reads::Nothing));
    }
    let mut env = run.env.clone();
    for (name, folder) in [("OUT", OUT), ("WORK", WORK), ("CACHE", CACHE)] {
        env.push((name.into(), format!("${{TREE}}/{folder}")));
    }
    let command = Step {
        argv: run.command.clone(),
        env,
        workdir: Some(run.workdir.clone().unwrap_or_else(|| WORK.into())),
        toolchain: run.toolchain.clone(),
        lines: vec![build],
        lend: vec![LENT.into()],
    };
    steps.push((command, reads));
    if writes {
        let kept = shell(times::KEEP, TIMES, fetched, vec![build]);
        steps.push((kept, Reads::Nothing));
    }
    if has_forge_inputs {
        steps.push((by_its_toolchain(sources::KEEP), Reads::Nothing));
    }
    let (steps, reads) = steps.into_iter().unzip();
    let steps = Steps {
        name,
        read: offer.read.clone(),
        toolchains: offer.toolchains.clone(),
        connect: offer.connect.clone(),
        lines,
        places,
        steps,
        keep,
    };
    Ok((steps, reads))
}

pub fn kept_at(keep: &str, path: &str) -> String {
    format!("{}/{path}", keep.trim_end_matches('/'))
}

pub fn take_fetch_mark(kept: &mut KeptFiles) -> bool {
    let mut marked = false;
    let mut only_fetch = kept.outputs.is_empty();
    kept.files.retain(|file| match file.path.split_once('/') {
        Some((UNFETCHED, name)) => {
            let empty = file.size == 0 && file.chunks.is_empty() && !file.exec;
            only_fetch &= name == "source" && empty;
            marked = true;
            false
        }
        _ => {
            only_fetch &= file.path == "log";
            true
        }
    });
    marked && only_fetch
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

/// Whether a repository so named ends a link and names a folder of this computer's git line, and leads
/// nowhere else with either.
fn is_a_place_of_its_own(repo: &str) -> bool {
    let is_plain = |c: char| c.is_ascii_alphanumeric() | matches!(c, '-' | '_' | '.' | '~' | '@');
    let mut parts = repo.split('/');
    parts.all(|part| !part.is_empty() & !part.starts_with('.') & part.chars().all(is_plain))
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
