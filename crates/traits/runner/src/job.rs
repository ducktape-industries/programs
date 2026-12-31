//! What a run does: the JSON `Run::job` carries, saying the command, its inputs, and how what it
//! leaves in `out` is kept. A field this build does not know is refused by its name, so no run
//! starts as less than its asker wrote; an optional field may be left out or null.
use std::collections::BTreeMap;
use std::num::NonZeroU32;

use abi::BlobId;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Job {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toolchain: Option<String>,
    pub command: Vec<String>,
    #[serde(default, deserialize_with = "given")]
    pub env: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workdir: Option<String>,
    #[serde(default, deserialize_with = "given")]
    pub inputs: Vec<Input>,
    #[serde(default, deserialize_with = "given")]
    pub keep: Keep,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache: Option<Cache>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ahead: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<Turn>,
}

/// When a waiting run goes among its account's others, by who waits on it. The two ends reach past the
/// account: `last` is a run nobody waits on, which goes after every account's others too, and `first` is
/// one that others wait behind, for which alone a computer may keep places. The asker's word is taken as
/// it is. `ahead: true` in a job is `Turn::Ahead`.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum Turn {
    First,
    Ahead,
    #[default]
    Usual,
    Last,
}

impl Turn {
    pub const ALL: [Turn; 4] = [Turn::First, Turn::Ahead, Turn::Usual, Turn::Last];
}

impl Job {
    pub fn read(job: &[u8]) -> Result<Job, String> {
        let read: Job = serde_json::from_slice(job)
            .map_err(|fault| format!("the run's job does not read: {fault}"))?;
        match (read.command.is_empty(), read.ahead, read.turn) {
            (true, _, _) => Err("the run's job names no command".to_owned()),
            (_, Some(_), Some(_)) => {
                Err("the run's job says both ahead and turn: say turn alone".to_owned())
            }
            _ => Ok(read),
        }
    }

    pub fn written(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_default()
    }

    pub fn blobs(&self) -> Vec<BlobId> {
        let named = self.inputs.iter().flat_map(|input| match &input.source {
            Source::Blob(blob) => std::slice::from_ref(blob),
            Source::Chunks(chunks) => chunks.as_slice(),
            Source::Forge(_) | Source::Files(_) => &[],
        });
        named.map(|Id(blob)| *blob).collect()
    }
}

#[derive(Default, Deserialize)]
struct Named {
    #[serde(default)]
    toolchain: Option<String>,
}

pub fn toolchain_of(job: &[u8]) -> Option<String> {
    let named: Named = serde_json::from_slice(job).unwrap_or_default();
    named.toolchain
}

#[derive(Default, Deserialize)]
struct Labelled {
    #[serde(default)]
    label: Option<String>,
}

pub fn label_of(job: &[u8]) -> Option<String> {
    let labelled: Labelled = serde_json::from_slice(job).unwrap_or_default();
    labelled.label
}

#[derive(Default, Deserialize)]
struct Placed {
    #[serde(default)]
    ahead: Option<bool>,
    #[serde(default)]
    turn: Option<Turn>,
}

pub fn turn_of(job: &[u8]) -> Turn {
    let placed: Placed = serde_json::from_slice(job).unwrap_or_default();
    match (placed.turn, placed.ahead) {
        (Some(turn), _) => turn,
        (None, Some(true)) => Turn::Ahead,
        (None, _) => Turn::Usual,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Written", into = "Written")]
pub struct Input {
    pub path: String,
    pub source: Source,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Forge(Forge),
    Files(File),
    Chunks(Vec<Id>),
    Blob(Id),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Forge {
    pub repo: String,
    pub commit: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth: Option<NonZeroU32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<Target>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub branch: String,
    pub commit: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth: Option<NonZeroU32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct File {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<Id>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Keep {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outputs: Option<Outputs>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Outputs {
    /// Under `out` in the folder the run keeps to.
    Files,
    /// Each a blob, held for as long as that folder stands.
    Blobs,
    /// Each a blob the asker holds itself as it is told the run's end, or lets go.
    Handed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cache {
    pub line: String,
    pub writes: bool,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    forge: Option<Forge>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    files: Option<File>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    chunks: Option<Vec<Id>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    blob: Option<Id>,
}

impl TryFrom<Written> for Input {
    type Error = String;

    fn try_from(written: Written) -> Result<Input, String> {
        let sources = [
            written.forge.map(Source::Forge),
            written.files.map(Source::Files),
            written.chunks.map(Source::Chunks),
            written.blob.map(Source::Blob),
        ];
        let path = written.path;
        let named: Vec<Source> = sources.into_iter().flatten().collect();
        let [source] = <[Source; 1]>::try_from(named).map_err(|_| {
            format!("input {path} names not exactly one of forge, files, chunks and blob")
        })?;
        Ok(Input { path, source })
    }
}

impl From<Input> for Written {
    fn from(input: Input) -> Written {
        let mut written = Written {
            path: input.path,
            ..Written::default()
        };
        match input.source {
            Source::Forge(forge) => written.forge = Some(forge),
            Source::Files(file) => written.files = Some(file),
            Source::Chunks(chunks) => written.chunks = Some(chunks),
            Source::Blob(blob) => written.blob = Some(blob),
        }
        written
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Id(pub BlobId);

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Hashed {
    Sha256(String),
    Sha1(String),
}

#[derive(Deserialize)]
#[serde(
    untagged,
    expecting = "a blob id: its sha256 hex digest, {\"sha256\": hex} or {\"sha1\": hex}"
)]
enum Digest {
    Sha256(String),
    Hashed(Hashed),
}

impl Serialize for Id {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let hashed = match &self.0 {
            BlobId::Sha256(digest) => Hashed::Sha256(abi::hex(digest)),
            BlobId::Sha1(digest) => Hashed::Sha1(abi::hex(digest)),
        };
        hashed.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Id {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Id, D::Error> {
        let read = match Digest::deserialize(deserializer)? {
            Digest::Sha256(hex) | Digest::Hashed(Hashed::Sha256(hex)) => {
                bytes(&hex).map(BlobId::Sha256)
            }
            Digest::Hashed(Hashed::Sha1(hex)) => bytes(&hex).map(BlobId::Sha1),
        };
        read.map(Id).map_err(serde::de::Error::custom)
    }
}

fn bytes<const N: usize>(hex: &str) -> Result<[u8; N], String> {
    let pairs = (0..hex.len()).step_by(2).map(|at| {
        let pair = hex.get(at..at + 2)?;
        u8::from_str_radix(pair, 16).ok()
    });
    let read: Option<Vec<u8>> = pairs.collect();
    let sized = read.and_then(|read| read.try_into().ok());
    sized.ok_or_else(|| format!("{hex} is no {N}-byte hex digest"))
}

fn given<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Option::unwrap_or_default)
}
