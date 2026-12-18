//! A run's body read as the Steps its halo runs: its files and blobs placed in the tree, each forge
//! input fetched by a step of its own through a git line no other step sees, the requester's command
//! on its build line, then a step packing the commits the run lists in `out/commits`.
use abi::role::halo::{Content, Keep, KeptAs, Line, LineUse, Place, ProcessAsk, Step, Steps};
use compute::Offer;
use program::BlobId;
use serde_json::Value;

use crate::inputs::blob_of;

pub const OUTPUT: &str = "output";
pub const LENT: &str = "git-remote-duck";
pub const GIT_LINE: &str = "git";
const WORK: &str = "work";
const OUT: &str = "out";
const PACKS: &str = "packs";
const CACHE: &str = "cache";
const GIT: &str = "git";
const HANDED: &str = "handed";
const OBJECT_ID: &str = "full object id in lowercase hex";

const FETCH: &str = r#"set -eu
at=$1 url=$2 commit=$3 depth=$4 store=$5 pack=$6 branch=$7 target=$8 tdepth=$9
here=$(pwd)
fetched() {
  if [ -n "$2" ]; then
    git -C "$at" fetch --quiet --no-tags --depth="$2" origin "$1"
  else
    git -C "$store" fetch --quiet --no-tags origin "$1" &&
      git -C "$store" update-ref refs/fetched/last "$1" &&
      git -C "$at" fetch --quiet --no-tags "$here/$store" "$1"
  fi
}
git init --quiet --bare "$store"
git -C "$store" config remote.origin.url "$url"
git -C "$store" config uploadpack.allowAnySHA1InWant true
git init --quiet "$at"
git -C "$at" remote add origin "$url"
missing=
fetched "$commit" "$depth" || missing=yes
if [ -n "$branch" ]; then
  fetched "$target" "$tdepth"
  git -C "$at" update-ref "refs/remotes/origin/$branch" "$target"
fi
if [ -n "$missing" ]; then
  if [ -z "$pack" ]; then
    echo "forge input $at: its commit $commit was not fetched, and the run was handed no pack to fill it" >&2
    exit 1
  fi
  git -C "$at" index-pack --stdin --fix-thin < "$pack"
fi
git -C "$at" -c advice.detachedHead=false checkout --quiet "$commit"
"#;

const PACK: &str = r#"rm -rf packs && mkdir packs
list=out/commits
[ -f "$list" ] && [ ! -L "$list" ] || exit 0
while read -r repo commit path; do
  [ -n "$repo" ] || continue
  case "$repo$commit" in *[!A-Za-z0-9._-]*)
    echo "not packed: $repo $commit: no repository name and commit"; continue;;
  esac
  case "$path" in /*) ;; *)
    echo "not packed: $repo $commit: its path $path is not absolute"; continue;;
  esac
  at="work$path"
  into="packs/$repo/$commit.pack"
  mkdir -p "packs/$repo"
  if ! { echo "$commit"; git -C "$at" for-each-ref --format='^%(objectname)' refs/remotes; } |
    git -C "$at" pack-objects --revs --stdout -q > "$into"; then
    rm -f "$into"
    echo "not packed: $repo $commit"
  fi
done < "$list"
"#;

#[derive(Debug, PartialEq, Eq)]
pub struct Workload {
    pub toolchain: Option<String>,
    pub command: Vec<String>,
    pub env: Vec<(String, String)>,
    pub workdir: Option<String>,
    pub inputs: Vec<Input>,
    pub outputs: KeptAs,
    pub cache: Option<(String, bool)>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Input {
    pub path: String,
    pub at: String,
    pub source: Source,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Source {
    Forge(Forge),
    Chunks(Vec<BlobId>),
    Blob(BlobId),
}

#[derive(Debug, PartialEq, Eq)]
pub struct Forge {
    pub repo: String,
    pub commit: String,
    pub depth: Option<u32>,
    pub target: Option<Target>,
    pub pack: Vec<BlobId>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Target {
    pub branch: String,
    pub commit: String,
    pub depth: Option<u32>,
}

impl Workload {
    pub fn read(asked: &Value) -> Result<Workload, String> {
        let env = match &asked["env"] {
            Value::Null => Vec::new(),
            Value::Object(named) => named
                .iter()
                .map(|(name, value)| env_pair(name, value))
                .collect::<Result<_, String>>()?,
            other => return Err(format!("env {other} is no object of texts")),
        };
        let inputs = match &asked["inputs"] {
            Value::Null => Vec::new(),
            Value::Array(inputs) => inputs.iter().map(input).collect::<Result<_, String>>()?,
            other => return Err(format!("inputs {other} is no list")),
        };
        apart(&inputs)?;
        let command = texts(&asked["command"]);
        if command.is_empty() {
            return Err("the run names no command".into());
        }
        let workdir = match optional(&asked["workdir"]) {
            Some(path) => Some(within(WORK, &path)?),
            None => None,
        };
        Ok(Workload {
            toolchain: optional(&asked["toolchain"]),
            command,
            env,
            workdir,
            inputs,
            outputs: outputs(&asked["keep"])?,
            cache: cache(&asked["cache"])?,
        })
    }
}

pub fn steps(
    name: String,
    run: &Workload,
    requester: u64,
    chain: &str,
    offer: &Offer,
) -> Result<Steps, String> {
    let chain: ducklink::ChainId =
        (chain.parse()).map_err(|_| format!("this network's id {chain:?} names no chain"))?;
    let (line, writes) = match &run.cache {
        Some((line, writes)) => (format!("{requester} {line}"), *writes),
        None => (requester.to_string(), true),
    };
    let mut lines = vec![Line {
        name: line,
        at: CACHE.into(),
    }];
    let mut places = Vec::new();
    let mut steps = Vec::new();
    for (index, input) in run.inputs.iter().enumerate() {
        let path = input.at.clone();
        match &input.source {
            Source::Chunks(chunks) => places.push(placed(path, Content::Chunks(chunks.clone()))),
            Source::Blob(blob) => places.push(placed(path, Content::Blob(*blob))),
            Source::Forge(asked) => {
                let pack = match asked.pack.is_empty() {
                    true => String::new(),
                    false => {
                        let at = format!("{HANDED}/{index}.pack");
                        places.push(placed(at.clone(), Content::Chunks(asked.pack.clone())));
                        at
                    }
                };
                let url = forge::repo_link(&chain.authority(), &asked.repo)
                    .ok_or("forge's id is no link segment")?;
                steps.push(fetch(&input.at, &url, asked, &pack));
            }
        }
    }
    if !steps.is_empty() {
        lines.push(Line {
            name: GIT_LINE.into(),
            at: GIT.into(),
        });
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
        lines: vec![LineUse { line: 0, writes }],
        lend: vec![LENT.into()],
    });
    steps.push(shell(PACK, "pack", Vec::new(), Vec::new()));
    Ok(Steps {
        name,
        read: offer.read.clone(),
        toolchains: offer.toolchains.clone(),
        connect: offer.connect.clone(),
        lines,
        places,
        steps,
        keep: vec![
            Keep {
                folder: OUT.into(),
                kept: run.outputs.clone(),
            },
            Keep {
                folder: PACKS.into(),
                kept: KeptAs::Files,
            },
        ],
    })
}

pub fn taken(tags: &[u8]) -> bool {
    let empty = Steps {
        name: String::new(),
        read: Vec::new(),
        toolchains: Vec::new(),
        connect: None,
        lines: Vec::new(),
        places: Vec::new(),
        steps: Vec::new(),
        keep: Vec::new(),
    };
    tags.contains(&abi::encode(&ProcessAsk::Steps(empty))[0])
}

pub fn kept_at(keep: &str, path: &str, passed: bool) -> String {
    let pack = (path.strip_prefix("packs/"))
        .filter(|_| passed)
        .and_then(|rest| rest.split_once('/'));
    let packed = pack.and_then(|(repo, file)| {
        let commit = file.strip_suffix(".pack")?;
        let named = forge::valid_repo_name(repo) && object_id(commit);
        named.then(|| format!("{}/{repo}/{commit}.pack", compute::PACKS))
    });
    packed.unwrap_or_else(|| format!("{}/{path}", keep.trim_end_matches('/')))
}

pub fn output_at(path: &str) -> String {
    path.strip_prefix("out/").unwrap_or(path).to_owned()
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

fn fetch(at: &str, url: &str, asked: &Forge, pack: &str) -> Step {
    let count = |depth: Option<u32>| depth.map(|depth| depth.to_string()).unwrap_or_default();
    let target = asked.target.as_ref();
    let args = vec![
        at.to_owned(),
        url.to_owned(),
        asked.commit.clone(),
        count(asked.depth),
        format!("{GIT}/{}.git", asked.repo),
        pack.to_owned(),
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
    shell(FETCH, "fetch", args, vec![git])
}

fn env_pair(name: &str, value: &Value) -> Result<(String, String), String> {
    let value = value
        .as_str()
        .ok_or_else(|| format!("env {name} is no text"))?;
    let named = !name.is_empty() && !name.contains(['=', '\0']);
    match named && !value.contains('\0') {
        true => Ok((name.to_owned(), value.to_owned())),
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

fn cache(asked: &Value) -> Result<Option<(String, bool)>, String> {
    let named = (asked["line"].as_str()).zip(asked["writes"].as_bool());
    match (asked, named) {
        (Value::Null, _) => Ok(None),
        (_, Some((name, writes))) => Ok(Some((name.to_owned(), writes))),
        (other, None) => Err(format!(
            "cache {other} is no {{\"line\": text, \"writes\": true or false}}"
        )),
    }
}

fn outputs(keep: &Value) -> Result<KeptAs, String> {
    let how = match &keep["outputs"] {
        Value::Null => None,
        Value::String(how) => Some(how.as_str()),
        other => return Err(format!("keep.outputs {other} is neither files nor blobs")),
    };
    let kind = optional(&keep["kind"]);
    if !kind.as_deref().is_none_or(blob::is_kind) {
        return Err("keep.kind is a blob kind: one non-empty word without spaces or NUL".into());
    }
    match (how, kind) {
        (None | Some("files"), None) => Ok(KeptAs::Files),
        (None | Some("blobs"), Some(kind)) => Ok(KeptAs::Blobs { kind }),
        (Some("blobs"), None) => Ok(KeptAs::Blobs {
            kind: OUTPUT.to_owned(),
        }),
        (Some("files"), Some(_)) => Err(
            "keep.kind is the kind each file in out is put as a blob, so it does not go with \
             outputs files"
                .into(),
        ),
        (Some(other), _) => Err(format!("keep.outputs {other:?} is neither files nor blobs")),
    }
}

fn optional(value: &Value) -> Option<String> {
    value.as_str().map(str::to_owned)
}

fn texts(value: &Value) -> Vec<String> {
    let items = value.as_array().map(Vec::as_slice).unwrap_or_default();
    items.iter().filter_map(optional).collect()
}

fn text(value: &Value, field: &str) -> Result<String, String> {
    optional(&value[field]).ok_or_else(|| format!("an input has no {field}"))
}

fn input(value: &Value) -> Result<Input, String> {
    let path = text(value, "path")?;
    let at = within(WORK, &path)?;
    let named: Vec<&str> = (["forge", "chunks", "blob"].into_iter())
        .filter(|source| !value[*source].is_null())
        .collect();
    let source = match named.as_slice() {
        ["forge"] => Source::Forge(forge_of(&value["forge"])?),
        ["chunks"] => Source::Chunks(blobs_of(&value["chunks"])?),
        ["blob"] => Source::Blob(blob_of(&value["blob"])?),
        _ => {
            return Err(format!(
                "input {path} names not exactly one of forge, chunks and blob"
            ));
        }
    };
    Ok(Input { path, at, source })
}

fn forge_of(value: &Value) -> Result<Forge, String> {
    Ok(Forge {
        repo: checked(value, "repo", forge::valid_repo_name, "repository name")?,
        commit: checked(value, "commit", object_id, OBJECT_ID)?,
        depth: depth_of(&value["depth"])?,
        target: target_of(&value["target"])?,
        pack: blobs_of(&value["pack"])?,
    })
}

fn blobs_of(value: &Value) -> Result<Vec<BlobId>, String> {
    match value {
        Value::Null => Ok(Vec::new()),
        Value::Array(ids) => ids.iter().map(blob_of).collect(),
        other => Err(format!("{other} is no list of blob ids")),
    }
}

fn depth_of(value: &Value) -> Result<Option<u32>, String> {
    if value.is_null() {
        return Ok(None);
    }
    let above_zero = value.as_u64().filter(|commits| *commits > 0);
    (above_zero.and_then(|commits| u32::try_from(commits).ok()))
        .map(Some)
        .ok_or_else(|| format!("a forge input's depth {value} is no count of commits above 0"))
}

fn target_of(value: &Value) -> Result<Option<Target>, String> {
    if value.is_null() {
        return Ok(None);
    }
    Ok(Some(Target {
        branch: checked(value, "branch", branch_name, "branch name git takes")?,
        commit: checked(value, "commit", object_id, OBJECT_ID)?,
        depth: depth_of(&value["depth"])?,
    }))
}

fn checked(
    value: &Value,
    field: &str,
    valid: fn(&str) -> bool,
    what: &str,
) -> Result<String, String> {
    let read = text(value, field)?;
    match valid(&read) {
        true => Ok(read),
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
