//! The `egress` program, bound to the egress role (`egress_contract`): a program's call to a
//! registered service or the public internet, answered whole or as `text/event-stream` events by
//! the elected node, or ended by its caller, its node's leaving or the wait its caller named. Its first queries are the role's.
mod kept;
mod program;
mod rules;
#[cfg(test)]
mod tests;
mod upgrade;

pub use egress_contract::*;
pub use program::Egress;
pub use rules::{Placed, placed_assigned, placed_endpoint, placed_follow, service_key};

pub const EXPIRED: &str = halo_queue::EXPIRED;
pub const STREAM_CUT: &str = halo_queue::CUT;
pub const NODE_LOST: &str = halo_queue::NODE_LOST;
pub const REJOINED: &str = halo_queue::REJOINED;
pub const WITHDRAWN: &str = halo_queue::WITHDRAWN;

fn served_by(servers: &Servers) -> String {
    match servers {
        Servers::Nobody => "nobody".to_owned(),
        Servers::Anyone => "anyone".to_owned(),
        Servers::Policy(policy) => format!("policy {policy}"),
    }
}

const TURNED_ON: &str = "agents here can open public web addresses, through every node that runs egress with the web permission and takes their requests, other people's computers among them";
const TURNED_OFF: &str = "agents here can't open public web addresses; a service someone registered still reaches the web";

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let (title, fields) = match op {
        Op::Register { service } => (format!("Register service {service}"), Vec::new()),
        Op::Assign { service, nodes } => (
            format!("Assign service {service}"),
            vec![field("nodes", Value::count(nodes.len() as u64))],
        ),
        Op::Servers {
            service,
            servers: Servers::Anyone,
        } if service == HTTP => (
            "Turn web access on".to_owned(),
            vec![field("then", Value::text(TURNED_ON))],
        ),
        Op::Servers {
            service,
            servers: Servers::Nobody,
        } if service == HTTP => (
            "Turn web access off".to_owned(),
            vec![field("then", Value::text(TURNED_OFF))],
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
                field("wait", waited(*wait)),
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
                field("wait", waited(*wait)),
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
                field("wait", waited(*wait)),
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
        Op::RequestInjecting { .. } => ("A retired request with secrets".to_owned(), Vec::new()),
        Op::Rejoin { delivery } => (
            "Wait again on a request".to_owned(),
            vec![field("delivery", Value::text(delivered(delivery)))],
        ),
        Op::Withdraw { delivery } => (
            "Withdraw a request".to_owned(),
            vec![field("delivery", Value::text(delivered(delivery)))],
        ),
        Op::Lost { node, limit } => (
            "End the requests a node left".to_owned(),
            vec![
                field("node", Value::Hash(node.clone())),
                field("limit", Value::count(*limit)),
            ],
        ),
        Op::Hear => (
            "Hear from halo each node that stops running egress".to_owned(),
            Vec::new(),
        ),
        Op::CarryOn => (
            "Move egress's older rows on by a page".to_owned(),
            Vec::new(),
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

fn waited(wait: Option<u64>) -> describe::Value {
    match wait {
        Some(wait) => describe::Value::count(wait),
        None => describe::Value::text("until it ends"),
    }
}

fn delivered(delivery: &Delivery) -> &'static str {
    match delivery {
        Delivery::Whole | Delivery::Named { .. } => "whole",
        Delivery::Events { .. } => "events",
        Delivery::Batches { .. } => "event batches",
    }
}
