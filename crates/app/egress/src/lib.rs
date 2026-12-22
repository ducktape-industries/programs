//! The `egress` program, bound to the egress role (`egress_contract`): a program's call to a
//! registered service or the public internet, answered whole or as `text/event-stream` events by
//! the elected node, or expired by its own scheduled run. Its first queries are the role's.
mod program;
mod rules;
#[cfg(test)]
mod tests;

pub use ::program::{BlobId, ProgramId};
pub use abi::role::halo::Capability;
pub use egress_contract::*;
pub use identity_contract::AccountNumber;
pub use program::Egress;
pub use rules::{Placed, placed_assigned, placed_endpoint, placed_follow, service_key};
pub use store::{PageRequest, PageResponse};

// The table of the services egress claims, for what reads its owned kinds.
pub mod tables {
    pub use crate::state::SERVICES;
}

pub const EXPIRED: &str = halo_queue::EXPIRED;
pub const STREAM_CUT: &str = halo_queue::CUT;

fn served_by(servers: &Servers) -> String {
    match servers {
        Servers::Nobody => "nobody".to_owned(),
        Servers::Anyone => "anyone".to_owned(),
        Servers::Policy(policy) => format!("policy {policy}"),
    }
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let (title, fields) = match op {
        Op::Register { service } => (format!("Register service {service}"), Vec::new()),
        Op::Assign { service, nodes } => (
            format!("Assign service {service}"),
            vec![field("nodes", Value::count(nodes.len() as u64))],
        ),
        Op::Servers { service, servers } => (
            format!("Choose who serves service {service}"),
            vec![field("servers", Value::text(served_by(servers)))],
        ),
        Op::Endpoint {
            service,
            endpoint: None,
        } => (format!("Clear service {service}'s endpoint"), Vec::new()),
        Op::Endpoint {
            service,
            endpoint: Some(endpoint),
        } => (
            format!("Run service {service} as wasm"),
            vec![
                field("code", Value::Hash(endpoint.code.digest().to_vec())),
                field("needs", Value::count(endpoint.needs.len() as u64)),
            ],
        ),
        Op::Request {
            request: Request::Relay { note },
            delivery,
            wait,
        } => (
            "Request a relay".to_owned(),
            vec![
                field("note", Value::count(note.len() as u64)),
                field("delivery", Value::text(delivered(delivery))),
                field("wait", Value::count(wait.unwrap_or(DEFAULT_WAIT))),
            ],
        ),
        Op::Request {
            request: Request::Crosspond { link },
            delivery,
            wait,
        } => (
            "Request a crosspond relay".to_owned(),
            vec![
                field("network", Value::Hash(link.to_vec())),
                field("delivery", Value::text(delivered(delivery))),
                field("wait", Value::count(wait.unwrap_or(DEFAULT_WAIT))),
            ],
        ),
        Op::Request {
            request:
                Request::Http {
                    service,
                    head,
                    body,
                },
            delivery,
            wait,
        } => (
            format!("Request {service}"),
            vec![
                field("method", Value::text(head.method.as_str())),
                field("target", Value::text(&head.target)),
                field("body", Value::count(body.len() as u64)),
                field("delivery", Value::text(delivered(delivery))),
                field("wait", Value::count(wait.unwrap_or(DEFAULT_WAIT))),
            ],
        ),
        Op::Answer { id, answer } => {
            let field = match answer {
                Answer::Output(output) => field("output", Value::count(output.len() as u64)),
                Answer::Failed(reason) => field("failed", Value::text(reason)),
            };
            (format!("Answer request {id}"), vec![field])
        }
        Op::Events(events) => {
            let requests: std::collections::BTreeSet<u64> =
                events.iter().map(|event| event.id).collect();
            let named: Vec<String> = requests.iter().map(u64::to_string).collect();
            let data: usize = events.iter().map(|event| event.data.len()).sum();
            (
                format!("{} streamed events", events.len()),
                vec![
                    field("requests", Value::text(named.join(", "))),
                    field("data", Value::count(data as u64)),
                ],
            )
        }
        Op::EndStream { id, events, end } => {
            let end = match end {
                StreamEnd::Complete { status, .. } => {
                    field("status", Value::count(u64::from(*status)))
                }
                StreamEnd::Cut { reason } => field("cut", Value::text(reason)),
            };
            (
                format!("End request {id}'s stream"),
                vec![field("events", Value::count(*events)), end],
            )
        }
        Op::Expire { id } => (format!("Expire request {id}"), Vec::new()),
        Op::RequestInjecting { .. } => ("A retired request with secrets".to_owned(), Vec::new()),
        Op::Unregister { service } => (format!("Unregister service {service}"), Vec::new()),
        Op::Migrate {
            height,
            first,
            last,
        } => {
            let bound = |bound: &Option<u64>, open: &str| {
                bound.map_or_else(|| Value::text(open), Value::count)
            };
            (
                "Migrate".to_owned(),
                vec![
                    field("height", Value::count(*height)),
                    field("first", bound(first, "the first")),
                    field("last", bound(last, "the last")),
                ],
            )
        }
    };
    describe::Description { title, fields }
}

fn delivered(delivery: &Delivery) -> &'static str {
    match delivery {
        Delivery::Whole => "whole",
        Delivery::Events { .. } => "events",
        Delivery::Batches { .. } => "event batches",
    }
}

#[test]
fn op_variants_follow_the_roles_order() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "Register",
            "Assign",
            "-",
            "Request",
            "Answer",
            "Events",
            "EndStream",
            "Expire",
            "Unregister",
            "Migrate",
            "Endpoint",
            "Servers",
            "RequestInjecting"
        ]
    );
}

#[test]
fn a_retired_ops_or_answers_tag_is_refused() {
    let serve = (2u8, vec!["pods".to_owned()]);
    assert!(abi::decode::<Op>(&abi::encode(&serve)).is_err());
    let declined = (2u8, "not mine".to_owned());
    assert!(abi::decode::<Answer>(&abi::encode(&declined)).is_err());
    let node = (1u8, vec![7u8; 32]);
    let nodes = (3u8, PageRequest::first(1));
    assert!(abi::decode::<Query>(&abi::encode(&node)).is_err());
    assert!(abi::decode::<Query>(&abi::encode(&nodes)).is_err());
}
