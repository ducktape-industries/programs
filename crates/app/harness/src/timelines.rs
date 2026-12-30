//! A conversation's place as harness keys it, harness's own `Place` being its one encoder: a chat
//! room's own timeline by its channel id, any other place by '/' and its conversations root key,
//! so harness hears, routes and posts at a resource's part as it does at a chat room.
pub(crate) use harness_contract::{address_of, of, thread_at};

use ::program::QueryCtx;
use ::program::within::filled_by;
use harness_contract::rooms::{named_now, program_now};
use messaging_trait::{Address, Message};

use crate::{Body, HarnessNotice, Spot};

/// The timeline a message is said in, a thread's reply too.
pub(crate) fn address(said: &Message) -> Address {
    Address::at(said.at.resource.clone(), said.at.timeline().to_vec())
}

pub(crate) fn room(said: &Message) -> String {
    of(&address(said))
}

/// A body for whoever reads it as words: whoever keeps the rooms by the name it runs under now. None
/// where it names nothing otherwise than harness's rows do.
pub(crate) fn body_now(ctx: &QueryCtx, body: &Body) -> Option<Body> {
    let rooms = filled_by::<rooms_trait::Op>(ctx);
    let rooms = rooms.as_deref();
    let is_spelled_otherwise = |spot: &Spot| {
        let in_rows = &spot.resource.program;
        program_now(in_rows, rooms) != in_rows
    };
    if !spots(body).into_iter().any(is_spelled_otherwise) {
        return None;
    }
    let mut body = body.clone();
    for spot in spots_mut(&mut body) {
        spot.resource = named_now(spot.resource.clone(), rooms);
        if let Some(post) = &mut spot.post {
            post.resource = named_now(post.resource.clone(), rooms);
        }
    }
    Some(body)
}

fn spots(body: &Body) -> Vec<&Spot> {
    match body {
        Body::Heard { items } => {
            let each = items.iter().map(|item| &item.envelope);
            each.flat_map(|heard| {
                let named = heard.names.as_ref().map(|named| &named.place);
                [&heard.place].into_iter().chain(named)
            })
            .collect()
        }
        Body::Harness {
            notice: HarnessNotice::Unanswered { calls },
        } => calls.iter().map(|call| &call.place).collect(),
        _ => Vec::new(),
    }
}

fn spots_mut(body: &mut Body) -> Vec<&mut Spot> {
    match body {
        Body::Heard { items } => {
            let each = items.iter_mut().map(|item| &mut item.envelope);
            each.flat_map(|heard| {
                let named = heard.names.as_mut().map(|named| &mut named.place);
                [&mut heard.place].into_iter().chain(named)
            })
            .collect()
        }
        Body::Harness {
            notice: HarnessNotice::Unanswered { calls },
        } => calls.iter_mut().map(|call| &mut call.place).collect(),
        _ => Vec::new(),
    }
}
