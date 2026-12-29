//! What a run tells its caller while it runs and as it ends, each an event of its stream. The word
//! before an event's value says which it is: a reader passes over one it does not know, and over a
//! field it does not know in one it does.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use pending_trait::stream;
use serde::de::IntoDeserializer;
use serde::de::value::Error as Unknown;
use serde::{Deserialize, Deserializer, Serialize};

use crate::Id;

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Passed,
    Failed,
    /// The runner or what it runs on broke, not what was run.
    Errored,
    Cancelled,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Told {
    Alive(Alive),
    Note(Note),
    Ended(Ended),
    Refused(Refused),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Alive {
    pub run: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub log: Option<Logged>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Logged {
    pub bytes: u64,
    pub line: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub line: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accepted: Option<Accepted>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requeued: Option<Requeued>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Accepted {
    pub run: u64,
    /// Where a person finds the run, a `duck://` path of its runner's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
    /// Why no computer has it yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waits: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Requeued {
    pub run: u64,
    pub node: String,
    pub why: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ended {
    pub run: u64,
    #[serde(deserialize_with = "outcome")]
    pub outcome: Outcome,
    #[serde(default)]
    pub exit_code: Option<i32>,
    pub line: String,
    #[serde(default)]
    pub tail: Option<String>,
    #[serde(default)]
    pub kept: Option<KeptAt>,
    #[serde(default)]
    pub outputs: Option<Vec<Put>>,
    #[serde(default)]
    pub node: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeptAt {
    pub path: String,
    pub snapshot: Id,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Put {
    pub path: String,
    pub blob: Id,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Refused {
    pub run: u64,
    pub error: String,
}

impl Told {
    pub fn event(&self) -> Vec<u8> {
        let (word, data) = match self {
            Told::Alive(alive) => (stream::ALIVE, serde_json::to_string(alive)),
            Told::Note(note) => (stream::NOTE, serde_json::to_string(note)),
            Told::Ended(ended) => (stream::ENDED, serde_json::to_string(ended)),
            Told::Refused(refused) => (stream::REFUSED, serde_json::to_string(refused)),
        };
        stream::event(word, &data.unwrap_or_default())
    }

    pub fn read(event: &[u8]) -> Result<Option<Told>, String> {
        let (word, data) = stream::read(event);
        let told = match word.as_str() {
            stream::ALIVE => serde_json::from_str(&data).map(Told::Alive),
            stream::NOTE => serde_json::from_str(&data).map(Told::Note),
            stream::ENDED => serde_json::from_str(&data).map(Told::Ended),
            stream::REFUSED => serde_json::from_str(&data).map(Told::Refused),
            _ => return Ok(None),
        };
        told.map(Some)
            .map_err(|fault| format!("its run told a `{word}` that does not read: {fault}"))
    }
}

fn outcome<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Outcome, D::Error> {
    let word = <String as Deserialize>::deserialize(deserializer)?;
    let known: Result<Outcome, Unknown> =
        <Outcome as Deserialize>::deserialize(word.as_str().into_deserializer());
    Ok(known.unwrap_or(Outcome::Errored))
}
