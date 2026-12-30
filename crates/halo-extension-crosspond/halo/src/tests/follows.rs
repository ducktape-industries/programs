//! What the placement asks to hear of once a role's program moves, run call by call.
use std::collections::BTreeSet;

use abi::role;
use abi::role::halo::{FOLLOW, FollowAsk, PLACEMENT, QUERY, QueryAsk};
use program::awaiting::{Step, resume, start};
use program::{Env, MockHost};

use super::fetched::{a_halo_with_a_claimed_request, placement};
use crate::follows::RUNS;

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

fn runs_nowhere(program: &str, query: &[u8]) -> Option<Vec<u8>> {
    let nowhere = halo_role::Reply::Slots {
        slots: Vec::new(),
        next: None,
    };
    followed_trait::mock::answered(program, query, |_| Ok(abi::encode(&nowhere)))
}

#[test]
fn a_role_another_program_comes_to_fill_is_followed_there() {
    let host = a_halo_with_a_claimed_request();
    let moved = followed_trait::mock::moved(RUNS);
    let mut step = start::<crate::CrosspondHalo>(host.exec(env()), &abi::encode(&moved));
    let mut followed = BTreeSet::new();
    while let Step::Parked(parked) = step {
        let called = host.take_calls().remove(0);
        let answer = match called.target.as_str() {
            PLACEMENT => abi::encode(&placement()),
            FOLLOW => {
                let ask: FollowAsk = abi::decode(&called.payload).unwrap();
                followed.insert(ask.program);
                Vec::new()
            }
            QUERY => {
                let QueryAsk { program, query } = abi::decode(&called.payload).unwrap();
                let answered = match program == role::PROGRAMS {
                    true => followed_trait::mock::roster(&program, &query, &env().roles),
                    false => runs_nowhere(&program, &query),
                };
                answered.unwrap()
            }
            _ => break,
        };
        step = resume(parked, env(), called.ticket, Ok(answer));
    }
    assert!(followed.contains(NEWER_HALO), "{followed:?}");
}
