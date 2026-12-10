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
pub use rules::{
    Placed, placed_assigned, placed_endpoint, placed_endpoints, placed_follow, placed_injects,
    placed_request, placed_sender, placed_served, service_key,
};
pub use store::{PageRequest, PageResponse};

// The table of the services egress claims, for what reads its owned kinds.
pub mod tables {
    pub use crate::state::SERVICES;
}

pub const BOX: &str = "box-";

pub fn box_service(key: &[u8]) -> String {
    format!("{BOX}{}", abi::hex(key))
}

pub fn box_key(service: &str) -> Option<Vec<u8>> {
    let hex = service.strip_prefix(BOX)?.as_bytes();
    if hex.len() != 64 {
        return None;
    }
    let nibble = |byte: u8| match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    };
    hex.chunks(2)
        .map(|pair| Some(nibble(pair[0])? << 4 | nibble(pair[1])?))
        .collect()
}

pub fn names_a_key(service: &str) -> bool {
    box_key(service).is_some()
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
    let names = |names: &[String]| Value::List(names.iter().map(Value::text).collect());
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
        Op::Serve { services } if services.is_empty() => ("Stop serving".to_owned(), Vec::new()),
        Op::Serve { services } => ("Serve".to_owned(), vec![field("services", names(services))]),
        Op::Endpoint {
            service,
            endpoint: None,
        } => (format!("Forward service {service}"), Vec::new()),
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
                Answer::Declined(reason) => field("declined", Value::text(reason)),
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
        Op::RequestInjecting {
            request, inject, ..
        } => (
            format!("Request {} with secrets", request.service()),
            vec![field("secrets", Value::count(inject.len() as u64))],
        ),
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

describe::export!(Op, describe);

#[test]
fn op_variants_follow_the_roles_order() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "Register",
            "Assign",
            "Serve",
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
