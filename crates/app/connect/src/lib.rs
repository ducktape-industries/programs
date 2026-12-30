//! The `connect` program: an outside agent product that speaks remote MCP and OAuth acts as an agent
//! account its user approved once. The chain keeps requests and token hashes (`rules.rs`) and what the
//! ops sent through it came to (`calls.rs`); its node serves the door (`halo-extension-connect`).
mod calls;
mod program;
mod retired;
mod rules;
mod state;
#[cfg(test)]
mod tests;
mod upgrade;

pub use connect_contract::*;
use identity_role::{Kind, Known, Standing};
pub use program::Connect;

/// Whether `account` is one that acts, goes by `name` and is run by `program`.
pub fn runs_named(account: &Known, program: &str, name: &str) -> bool {
    let runs = matches!(
        account.kind(),
        Some(Kind::Program {
            standing: Standing::Active,
            script: Some(script),
            ..
        }) if script.calls == program
    );
    runs & (account.name == name)
}

pub fn host_of(url: &str) -> Option<&str> {
    let (_, rest) = url.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host = authority.rsplit('@').next()?;
    (!host.is_empty()).then_some(host)
}

pub fn redirects(registered: &[String], asked: &str) -> bool {
    let anywhere = portless(asked);
    registered.iter().any(|uri| {
        let loopback = anywhere.is_some() && portless(uri) == anywhere;
        uri == asked || loopback
    })
}

const LOOPBACK: [&str; 3] = ["127.0.0.1", "[::1]", "localhost"];

fn portless(uri: &str) -> Option<(&str, &str)> {
    let rest = uri.strip_prefix("http://")?;
    let (authority, path) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
    let host = LOOPBACK
        .into_iter()
        .find(|host| authority.starts_with(host))?;
    let port = authority.strip_prefix(host)?;
    let numbered = port
        .strip_prefix(':')
        .is_some_and(|port| port.bytes().all(|byte| byte.is_ascii_digit()));
    (port.is_empty() || numbered).then_some((host, path))
}

#[allow(deprecated)]
pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let (title, fields) = match op {
        Op::Request(asking) => (
            "Ask to connect an outside agent product".to_owned(),
            vec![field("user", Value::Account(asking.user))],
        ),
        Op::Approve { id } => (
            format!("Approve connecting an outside agent (request {id})"),
            vec![field("request", Value::count(*id))],
        ),
        Op::Decline { id } => (
            format!("Decline connecting an outside agent (request {id})"),
            vec![field("request", Value::count(*id))],
        ),
        Op::Issue(issuing) => (
            format!("Issue the tokens of connection request {}", issuing.request),
            vec![field("request", Value::count(issuing.request))],
        ),
        Op::Refresh { .. } => ("Refresh a connection's tokens".to_owned(), Vec::new()),
        Op::Act {
            target, payload, ..
        }
        | Op::Send {
            target, payload, ..
        } => (
            format!("Act on {target} for a connected agent"),
            vec![
                field("program", Value::Program(target.clone())),
                field("op", Value::bytes(payload)),
            ],
        ),
        Op::Disconnect { account } => (
            format!("Disconnect agent account {account}"),
            vec![field("agent", Value::Account(*account))],
        ),
        Op::Revoke { .. } => ("Revoke a connection token".to_owned(), Vec::new()),
        Op::Reader { .. } => (
            "Let a connection's door read as its agent".to_owned(),
            Vec::new(),
        ),
        Op::OpenLanes => ("Open connect's door lane".to_owned(), Vec::new()),
        Op::Handed { call, .. } => (
            format!("Drop what a connected agent has read of call {call}"),
            vec![field("call", Value::count(*call))],
        ),
        Op::Brought { brought } => (
            format!(
                "Hear what came of a connected agent's call to {}",
                brought.call.program
            ),
            vec![
                field("program", Value::Program(brought.call.program.clone())),
                field("call", Value::count(brought.call.ticket)),
            ],
        ),
        Op::Beside => (
            "Tell connect whether its call was answered".to_owned(),
            Vec::new(),
        ),
        Op::CarryOn => (
            "Take connect's older rows over by a page".to_owned(),
            Vec::new(),
        ),
    };
    describe::Description { title, fields }
}
