//! For the tests of a program or a view that links things outside: what it told, and its questions answered
//! without a program that keeps any. An address is the thing of its own letters, and of those named here something is
//! kept.
use abi::open::Open;
use program::implements::Called;

use crate::{Op, Query, Reply, THING, Tail, Thing};

const LINK_AT_MOST: usize = 200;

pub fn told(payload: &[u8]) -> Op {
    Called::opened::<Op, Op>(payload).expect("whoever keeps what is outside is told by the trait")
}

pub fn answers(request: &[u8], kept: &[&str]) -> Vec<u8> {
    answers_with(request, |address| {
        kept.contains(&address).then(|| thing(address))
    })
}

/// The answer to a question of a program, with what is kept of each address.
pub fn answers_with(request: &[u8], thing: impl Fn(&str) -> Option<Thing>) -> Vec<u8> {
    let asked = Called::opened::<Op, Query>(request);
    let asked = asked.expect("whoever keeps what is outside is asked by the trait");
    abi::encode(&answered(&asked, thing))
}

/// The answer to a question of a view, with what is kept of each address.
pub fn answered(asked: &Query, thing: impl Fn(&str) -> Option<Thing>) -> Reply {
    match asked {
        Query::Tails { addresses } => Reply::Tails(addresses.iter().map(|one| tail(one)).collect()),
        Query::Things { addresses } => {
            let thing = |address: &String| thing(address).map(Open::from);
            Reply::Things(addresses.iter().map(thing).collect())
        }
    }
}

fn tail(address: &str) -> Tail {
    let Some(place) = address.strip_prefix("https://") else {
        return Tail::Not {
            why: "it is no address of the web".to_owned(),
        };
    };
    let is_a_hash = address.len() > LINK_AT_MOST;
    let steps = match is_a_hash {
        true => vec!["#hash"],
        false => place.split('/').collect(),
    };
    let steps = std::iter::once(THING).chain(steps);
    Tail::Is {
        tail: steps.map(str::to_owned).collect(),
        is_a_hash,
    }
}

/// The thing at an address, called by its letters, of which its page says nothing.
pub fn thing(address: &str) -> Thing {
    let steps = match tail(address) {
        Tail::Is { tail, .. } => tail,
        Tail::Not { .. } => Vec::new(),
    };
    Thing {
        tail: steps,
        opens: address.to_owned(),
        site: String::new(),
        title: address.to_owned(),
        about: None,
        picture: None,
        stands: None,
        is_left: false,
        wants_page: false,
        by: 1,
        since: 0,
    }
}
