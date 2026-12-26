//! The `speech` program, the speech extension's chain side: a person talks to an agent through a
//! full-duplex voice model. Open hands the app's sealed WebRTC offer to a node its owner names, whose
//! placement opens the session and seals its answer to the app; Ring calls a person back.
mod kept;
mod program;
mod rules;
#[cfg(test)]
mod tests;
pub mod told;

use ::program::AccountNumber;
use abi::role::halo::http;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use program::Speech;
use serde_json::{Value, json};
pub use speech_contract::*;

pub const RING_MS: u64 = 45 * 1000;

pub const CLIENT_EVENTS: &[&str] = &[
    "session.instructions.append",
    "session.commentary.append",
    "session.thinking.append",
    "session.input_audio.mute",
    "session.input_audio.unmute",
    "session.close",
    "response.item.create",
    "response.create",
];

pub const SERVER_EVENTS: &[&str] = &[
    "session.started",
    "session.closed",
    "session.delegation.created",
    "session.input_transcript.delta",
    "session.output_transcript.delta",
    "session.instructions.appended",
    "session.commentary.appended",
    "session.thinking.appended",
    "session.input_audio.muted",
    "session.input_audio.unmuted",
    "session.usage.updated",
    "error",
];

pub const FIRST_SETUP: &str = include_str!("first_setup.json");

pub const AGENT: &str = "{agent}";

pub const RESPONSE_EVENTS: &[&str] = &["response.output_item.done"];

/// `init`'s params, when a network names any: the service's name, the keys' owner, and a setup of its own, or empty for `FIRST_SETUP`.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Config {
    pub service: String,
    pub owner: AccountNumber,
    pub setup: String,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Created {
    pub live: String,
    pub sealed: Vec<u8>,
}

pub fn body(setup: &str, offer: &str) -> Result<Vec<u8>, String> {
    let session: Value = serde_json::from_str(setup)
        .map_err(|error| format!("the session setup is not JSON: {error}"))?;
    let body = json!({
        "session": session,
        "transport": { "type": "webrtc", "sdp": offer },
    });
    serde_json::to_vec(&body).map_err(|error| error.to_string())
}

pub fn created(response: &http::Response) -> Result<(String, String), String> {
    let parsed: Option<Value> = serde_json::from_slice(&response.body).ok();
    let succeeded = (200..300).contains(&response.status);
    if !succeeded {
        let message = parsed
            .as_ref()
            .and_then(|body| body["error"]["message"].as_str())
            .map(str::to_owned)
            .unwrap_or_else(|| String::from_utf8_lossy(&response.body).into_owned());
        return Err(format!(
            "the service answered {}: {message}",
            response.status
        ));
    }
    let body = parsed.ok_or("the service answered a body that is not JSON")?;
    let live = body["session"]["id"].as_str();
    let answer = body["transport"]["sdp"].as_str();
    match (live, answer) {
        (Some(live), Some(answer)) => Ok((live.to_owned(), answer.to_owned())),
        _ => Err("the service answered no session id and answer sdp".to_owned()),
    }
}

pub fn seconds(time_ms: u64) -> u64 {
    time_ms / 1000
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let (title, fields) = match op {
        Op::Open { session, room, .. } => (
            format!("Open speech session {session}"),
            vec![field("room", Value::text(room))],
        ),
        Op::Close { session } => (format!("Close speech session {session}"), Vec::new()),
        Op::Ring { to, reason, .. } => (
            format!("Ring account {to}"),
            vec![field("reason", Value::text(reason))],
        ),
        Op::Decline { ring } => (format!("Decline ring {ring}"), Vec::new()),
        Op::SetSetup { setup } => (
            "Replace the speech session setup".to_owned(),
            vec![field("setup", Value::count(setup.len() as u64))],
        ),
        Op::WriteSetup { setup, .. } => (
            "Write the speech session setup".to_owned(),
            vec![field("setup", Value::count(setup.len() as u64))],
        ),
        Op::RewordSetup { find, with } => (
            "Change what the speech session setup says".to_owned(),
            vec![
                field("from", Value::text(find)),
                field("to", Value::text(with)),
            ],
        ),
        Op::Expire { ring } => (format!("Ring {ring} runs out"), Vec::new()),
        Op::Bill { session, seconds } => (
            format!("Bill speech session {session}"),
            vec![field("seconds", Value::count(*seconds))],
        ),
        Op::SetBudget { cents } => (
            "Set the speech budget".to_owned(),
            vec![field("cents", Value::count(cents.unwrap_or_default()))],
        ),
        Op::SetOpeners { accounts } => (
            "Set who may open a speech session".to_owned(),
            vec![field("accounts", Value::count(accounts.len() as u64))],
        ),
        Op::SetOpener { account, may } => (
            match may {
                true => format!("Let account {account} open a speech session"),
                false => format!("Account {account} opens no speech session"),
            },
            Vec::new(),
        ),
        Op::Serve { node, endpoint } => (
            match endpoint {
                Some(_) => "Name a node that opens speech sessions".to_owned(),
                None => "Name a node no more for speech sessions".to_owned(),
            },
            vec![field("node", Value::Hash(node.clone()))],
        ),
        Op::Relay { asked, .. } => (
            format!("Hand speech session {} to its node", asked.id),
            Vec::new(),
        ),
        Op::Answer { id, .. } => (format!("Answer speech ask {id}"), Vec::new()),
        Op::Lapse { id } => (format!("Speech ask {id} lapses"), Vec::new()),
        Op::Discuss => (
            "Register the names speech answers with conversations".to_owned(),
            Vec::new(),
        ),
        Op::Hear => (
            "Hear from halo each node that stops running speech".to_owned(),
            Vec::new(),
        ),
        Op::Lost { node, limit } => (
            "End the session asks a node left".to_owned(),
            vec![
                field("node", Value::Hash(node.clone())),
                field("limit", Value::count(*limit)),
            ],
        ),
    };
    describe::Description { title, fields }
}
