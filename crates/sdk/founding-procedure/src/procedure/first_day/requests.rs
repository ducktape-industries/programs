//! What a founding leaves for its founder's yes, only where the pack recommends a network: phone notices
//! that come through it, asked by the founder of themselves, in words that say what it does and how it is
//! taken back.

use abi::role;
use approvals_contract::{ProgramOp, Target};
use halo_contract::{Callers, Capability, Op as Halo};
use push_contract::Op as Push;
use valset_contract::{self as valset, Motion, Part};

use super::super::pack::Recommended;
use super::switches::reach;
use super::{Day, PUSH};

pub struct Request {
    pub target: Target,
    pub why: String,
}

/// The link is asked for in the same vote, as a part of its own: it may stand already.
pub fn phone(day: Day<'_>) -> Option<Request> {
    let linked = day.linked.filter(|_| day.runs_push)?;
    let places_it = Halo::Place {
        node: day.node.to_vec(),
        program: PUSH.to_owned(),
        does: vec![Capability::Secrets],
        callers: Callers::Named(Vec::new()),
    };
    let route = Push::RouteThrough {
        network: linked.network,
        key: day.node.try_into().ok()?,
    };
    let parts = [
        (role::CROSSPOND, abi::encode(&reach(linked))),
        (notifications_contract::CARRIER, abi::encode(&route)),
    ];
    let parts = parts.map(|(role, op)| Part::Role {
        role: role.to_owned(),
        op,
        with: Vec::new(),
    });
    let votes = valset::Op::Vote(Motion::Together(parts.into()));
    let ops = [
        (halo_contract::PROGRAM, abi::encode(&places_it)),
        (valset::PROGRAM, abi::encode(&votes)),
    ];
    let ops = ops.map(|(program, payload)| ProgramOp {
        program: program.to_owned(),
        payload,
    });
    Some(Request {
        target: Target::Ops(ops.into()),
        why: why(day.network, linked).join("\n"),
    })
}

fn why(network: &str, Recommended { name: linked, .. }: Recommended) -> [String; 7] {
    [
        say!(phone_notices_request).to_owned(),
        say!(phone_notices_here, network, linked),
        say!(phone_notices_there, linked),
        say!(phone_notices_why_there, linked),
        say!(phone_notices_connect, network, linked),
        say!(phone_notices_if_declined).to_owned(),
        say!(phone_notices_taken_back).to_owned(),
    ]
}
