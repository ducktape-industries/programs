//! What a founding leaves for its founder's yes, only where the pack recommends a network: a channel
//! shared with that network, and phone notices that come through it. Each is asked by the founder of
//! themselves, in words that say what it does and how it is taken back.

use abi::role;
use approvals_contract::{ProgramOp, Target};
use conversations_contract::parse_message;
use crosspond_contract::{Decision, Op as Crosspond};
use halo_contract::{Capability, Op as Halo};
use push_contract::Op as Push;
use valset_contract as valset;

use super::super::network::moved;
use super::super::pack::Recommended;
use super::Day;

pub const MESSAGING: &str = "crosspond/messaging";
const NOTICES: &str = push_contract::PROGRAM;

pub struct Request {
    pub target: Target,
    pub why: String,
}

#[derive(Default)]
pub struct Requests {
    pub room: Option<Request>,
    pub phone: Option<Request>,
}

pub fn of(day: Day<'_>) -> Requests {
    let Some(linked) = day.linked else {
        return Requests::default();
    };
    Requests {
        room: Some(room(day, linked)),
        phone: phone(day, linked).filter(|_| day.runs_push),
    }
}

fn room(day: Day<'_>, linked: Recommended) -> Request {
    let Recommended {
        network: there,
        name: linked,
        ..
    } = linked;
    let network = day.network;
    let greeting = parse_message(&say!(shared_channel_greeting, network, linked));
    let decided = Crosspond::Decide {
        network: there,
        decision: Decision::Take {
            role: MESSAGING.to_owned(),
            welcome: Some(chat_contract::pond_welcome(greeting)),
        },
    };
    let why = [
        say!(shared_channel_request, linked),
        say!(shared_channel_who, network, linked),
        say!(shared_channel_if_approved, network, linked),
        say!(shared_channel_keeps_closed, linked),
        say!(shared_channel_worth_it).to_owned(),
        say!(shared_channel_if_declined, linked),
        say!(
            shared_channel_taken_back,
            linked,
            page = say!(set_up, network)
        ),
    ];
    Request {
        target: Target::Vote {
            role: role::CROSSPOND.to_owned(),
            op: abi::encode(&decided),
        },
        why: why.join("\n"),
    }
}

fn phone(day: Day<'_>, linked: Recommended) -> Option<Request> {
    let Recommended {
        network: there,
        name: linked,
        ..
    } = linked;
    let node = day.node.to_vec();
    let key = day.node.try_into().ok()?;
    let lets_it = Halo::AllowProgram {
        node: node.clone(),
        program: NOTICES.to_owned(),
        add: vec![Capability::Secrets],
        remove: Vec::new(),
    };
    let places_it = Halo::PlaceOn {
        node,
        program: NOTICES.to_owned(),
        folder: None,
    };
    let route = moved(
        notifications_contract::CARRIER,
        &Push::RouteThrough {
            network: there,
            key,
        },
    );
    let ops = [
        (halo_contract::PROGRAM, abi::encode(&lets_it)),
        (halo_contract::PROGRAM, abi::encode(&places_it)),
        (valset::PROGRAM, abi::encode(&valset::Op::Vote(route))),
    ];
    let ops = ops.map(|(program, payload)| ProgramOp {
        program: program.to_owned(),
        payload,
    });
    let why = [
        say!(phone_notices_request).to_owned(),
        say!(phone_notices_here, network = day.network, linked),
        say!(phone_notices_there, linked),
        say!(phone_notices_why_there, linked),
        say!(phone_notices_if_declined).to_owned(),
        say!(phone_notices_taken_back).to_owned(),
    ];
    Some(Request {
        target: Target::Ops(ops.into()),
        why: why.join("\n"),
    })
}
