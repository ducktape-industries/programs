//! What a run's body has its computer do, read apart from any computer: each input at its place in the
//! work tree, each forge input one git can fetch, how what the command leaves is kept. compute reads it
//! as the run is asked, so a body no computer could start is said to whoever asks; a run's halo builds
//! its steps from the same reading, and knows there which names a repository may have, as forge says.
use abi::role::halo::KeptAs;
use contract::{Cache, Forge, Job, Keep, Outputs, Source};

pub const WORK: &str = "work";
pub const OUTPUT: &str = "output";
const OBJECT_ID: &str = "full object id in lowercase hex";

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

fn outputs(keep: Keep) -> Result<KeptAs, String> {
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

fn input(asked: contract::Input) -> Result<Input, String> {
    let contract::Input { path, source } = asked;
    if let Source::Forge(forge) = &source {
        fetchable(forge)?;
    }
    let at = within(WORK, &path)?;
    Ok(Input { path, at, source })
}

fn fetchable(asked: &Forge) -> Result<(), String> {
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
