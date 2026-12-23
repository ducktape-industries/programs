//! The `connect` program: an outside agent product that speaks remote MCP and OAuth acts as an
//! agent account its user approved once. The chain keeps clients, requests and token hashes
//! (`rules.rs`); the node that places it serves the door (`halo-extension-connect`).
mod program;
mod retired;
mod rules;
mod state;
#[cfg(test)]
mod tests;

pub use connect_contract::*;
pub use program::Connect;

pub const LANE: &str = "ducktape-industries/connect/mcp";

pub fn host_of(url: &str) -> Option<&str> {
    let (_, rest) = url.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host = authority.rsplit('@').next()?;
    (!host.is_empty()).then_some(host)
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let (title, fields) = match op {
        Op::RegisterClient {
            name,
            redirect_uris,
        } => (
            format!("Register the outside agent product {name}"),
            vec![field(
                "redirect URIs",
                Value::count(redirect_uris.len() as u64),
            )],
        ),
        Op::Request(asking) => (
            "Ask to connect an outside agent product".to_owned(),
            vec![field("user", Value::Account(asking.user))],
        ),
        Op::Approve { id } => (
            format!("Approve connecting an outside agent (request {id})"),
            vec![field("request", Value::count(*id))],
        ),
        Op::Issue(issuing) => (
            format!("Issue the tokens of connection request {}", issuing.request),
            vec![field("request", Value::count(issuing.request))],
        ),
        Op::Refresh { .. } => ("Refresh a connection's tokens".to_owned(), Vec::new()),
        Op::Act {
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
    };
    describe::Description { title, fields }
}
