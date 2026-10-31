//! Grida's room protocol as JSON text: what the page's sync client sends a room server
//! (`Inbound`) and what the server answers (`Outbound`).
use serde::{Deserialize, Serialize, Serializer};
use serde_json::value::RawValue;

#[derive(Debug, PartialEq)]
pub enum Inbound {
    Connect { last_clock: u64 },
    Push { client_clock: u64, diff: Diff },
    Ping,
    PresenceUpdate,
    Other,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Connect,
    Push,
    Ping,
    PresenceUpdate,
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
struct Head {
    #[serde(rename = "type")]
    kind: Kind,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConnectBody {
    #[serde(default)]
    last_clock: Option<u64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PushBody {
    client_clock: u64,
    diff: Box<RawValue>,
}

pub fn parse(text: &str) -> Result<Inbound, serde_json::Error> {
    let head: Head = serde_json::from_str(text)?;
    Ok(match head.kind {
        Kind::Connect => {
            let body: ConnectBody = serde_json::from_str(text)?;
            Inbound::Connect {
                last_clock: body.last_clock.unwrap_or_default(),
            }
        }
        Kind::Push => {
            let body: PushBody = serde_json::from_str(text)?;
            Inbound::Push {
                client_clock: body.client_clock,
                diff: Diff(body.diff),
            }
        }
        Kind::Ping => Inbound::Ping,
        Kind::PresenceUpdate => Inbound::PresenceUpdate,
        Kind::Other => Inbound::Other,
    })
}

#[derive(Debug)]
pub struct Diff(Box<RawValue>);

impl Diff {
    pub fn parse(text: String) -> Option<Diff> {
        RawValue::from_string(text).ok().map(Diff)
    }

    pub fn text(&self) -> &str {
        self.0.get()
    }
}

impl PartialEq for Diff {
    fn eq(&self, other: &Diff) -> bool {
        self.text() == other.text()
    }
}

impl Serialize for Diff {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    Commit,
    Discard,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum Outbound {
    ConnectOk {
        clock: u64,
        #[serde(skip_serializing_if = "Option::is_none")]
        state: Option<Empty>,
        #[serde(skip_serializing_if = "Option::is_none")]
        scenes: Option<Vec<String>>,
    },
    PushOk {
        server_clock: u64,
        client_clock: u64,
        result: Verdict,
    },
    Patch {
        server_clock: u64,
        diff: Diff,
    },
    Pong,
    Error {
        code: String,
        message: String,
    },
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Empty {}

impl Outbound {
    pub fn connected(clock: u64) -> Outbound {
        Outbound::ConnectOk {
            clock,
            state: None,
            scenes: None,
        }
    }

    pub fn emptied(clock: u64) -> Outbound {
        Outbound::ConnectOk {
            clock,
            state: Some(Empty {}),
            scenes: Some(Vec::new()),
        }
    }

    pub fn error(code: &str, message: &str) -> Outbound {
        Outbound::Error {
            code: code.into(),
            message: message.into(),
        }
    }

    pub fn text(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(self)
    }
}

#[cfg(test)]
mod tests;
