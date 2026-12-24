//! What the placement asks to hear of once a role's program moves, run call by call.
use std::collections::BTreeMap;

use abi::role;
use abi::role::halo::{Event, FOLLOW, FollowAsk, PLACEMENT};
use program::awaiting::{Step, resume, start};
use program::{Env, MockHost};

use super::fetched::{a_halo_with_a_claimed_request, placement};
use crate::follows::{HALO, PROGRAMS};

const NEWER_HALO: &str = "a-newer-halo";

fn env() -> Env {
    let roles = MockHost::roles_with(role::CROSSPOND, "crosspond");
    let refilled = roles
        .iter()
        .map(|(name, program)| match name == role::HALO {
            true => (name.to_owned(), NEWER_HALO.to_owned()),
            false => (name.to_owned(), program.clone()),
        });
    Env {
        roles: refilled.collect(),
        ..MockHost::env("crosspond")
    }
}

#[test]
fn a_role_another_program_comes_to_fill_is_followed_there() {
    let host = a_halo_with_a_claimed_request();
    let moved = Event::Changed {
        id: PROGRAMS,
        since: 1,
        height: 2,
        writes: Vec::new(),
    };
    let mut step = start::<crate::CrosspondHalo>(host.exec(env()), &abi::encode(&moved));
    let mut followed = BTreeMap::new();
    while let Step::Parked(parked) = step {
        let called = host.take_calls().remove(0);
        let answer = match called.target.as_str() {
            PLACEMENT => abi::encode(&placement()),
            FOLLOW => {
                let ask: FollowAsk = abi::decode(&called.payload).unwrap();
                followed.insert(ask.id, ask.program);
                Vec::new()
            }
            _ => break,
        };
        step = resume(parked, env(), called.ticket, Ok(answer));
    }
    assert_eq!(followed.get(&HALO).map(String::as_str), Some(NEWER_HALO));
}
