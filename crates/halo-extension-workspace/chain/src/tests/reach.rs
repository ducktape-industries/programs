//! An agent's reach on a node: confined with nothing opened until the node's owner sets it, and set
//! or cleared by that owner alone.
use ::program::{Error, MockChain, Origin, code};

use super::route::{NODE_A, world};
use super::{AccountNumber, OTHER_KEY, OWNER_KEY};
use crate::*;

const AGENT: AccountNumber = 66;

fn reach_of(chain: &MockChain) -> Reach {
    let asked = Query::Reach {
        node: NODE_A.to_vec(),
        agent: AGENT,
    };
    let Reply::Reach(reach) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Reach answers a reach")
    };
    reach
}

fn set(chain: &MockChain, key: &[u8], reach: Option<Reach>) -> Result<Vec<u8>, Error> {
    let op = Op::Reach {
        node: NODE_A.to_vec(),
        agent: AGENT,
        reach,
    };
    chain.submit(Origin::Signed(key.to_vec()), PROGRAM, &op)
}

fn nothing_opened() -> Reach {
    Reach::Confined { opened: Vec::new() }
}

#[test]
fn an_agent_is_confined_with_nothing_opened_until_the_nodes_owner_sets_its_reach() {
    let world = world();
    let chain = &world.chain;
    assert_eq!(reach_of(chain), nothing_opened());
    let opened = Reach::Confined {
        opened: vec![Opened {
            path: "/home/o/.kube".into(),
            writable: false,
        }],
    };
    set(chain, OWNER_KEY, Some(opened.clone())).unwrap();
    assert_eq!(reach_of(chain), opened);
    set(chain, OWNER_KEY, Some(Reach::Unconfined)).unwrap();
    assert_eq!(reach_of(chain), Reach::Unconfined);
    set(chain, OWNER_KEY, None).unwrap();
    assert_eq!(reach_of(chain), nothing_opened());
}

#[test]
fn only_the_nodes_owner_sets_an_agents_reach_on_it() {
    let world = world();
    let refused = set(&world.chain, OTHER_KEY, Some(Reach::Unconfined)).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED, "{}", refused.message);
    assert_eq!(reach_of(&world.chain), nothing_opened());
}
