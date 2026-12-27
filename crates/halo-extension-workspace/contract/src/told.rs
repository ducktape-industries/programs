//! What a call answers. Whole, its `Answered` holds an HTTP response whose JSON body is one of the
//! types here, or the text or search result its tool read; streamed, the call tells `Told`
//! event by event, then answers `stream::end`. A reader passes over a word or field it does not know.
use halo_queue::stream;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Told {
    Note(Note),
    Ended(Value),
    Refused(Refused),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Refused {
    pub status: u16,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fault {
    pub error: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ran {
    pub id: u64,
    pub node: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub log: Option<String>,
    pub exit_code: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signal: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stdout: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stdout_hex: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stderr: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stderr_hex: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stdout_long: Option<Long>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stderr_long: Option<Long>,
}

/// An output longer than a call answers: only its end is, and all of it is the file `at`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Long {
    pub bytes: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unkept: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub line: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started: Option<Begun>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Begun {
    pub id: u64,
    pub node: String,
    pub pid: u32,
    pub log: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stopped {
    pub id: u64,
    pub stopped: bool,
    pub exit_code: Option<i32>,
    pub signal: Option<i32>,
}

/// An image a `read` found or a PDF's page it drew, of type `media`: `size` bytes, in the `chunk`
/// blobs named here in hex, each files' chunk size but the last. The node put them and lets them go
/// once this answer has landed, so whoever wants the picture holds them in the call it hears it in. Where
/// `plain` is true it is a JPEG any reader takes, whole and of a common coding, so whoever shows it by its
/// sides and size need not read it first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Picture {
    pub media: String,
    pub size: u64,
    pub chunks: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(default)]
    pub plain: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Written {
    pub path: String,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Edited {
    pub path: String,
    pub replaced: u64,
}

impl Told {
    pub fn event(&self) -> Vec<u8> {
        let (word, data) = match self {
            Told::Note(note) => (stream::NOTE, serde_json::to_string(note)),
            Told::Ended(said) => (stream::ENDED, serde_json::to_string(said)),
            Told::Refused(refused) => (stream::REFUSED, serde_json::to_string(refused)),
        };
        stream::event(word, &data.unwrap_or_default())
    }
}
