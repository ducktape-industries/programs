//! A server of a computer's owner that needs no key, on a computer whose owner lets model keep no
//! secrets: it is taken, and named for a call, by what the chain says of it alone. And the one secret a
//! computer that lets model keep them lets go of as it loads model.
use abi::role::halo::{Capability, Event, HOLD, LAND, PLACEMENT, SECRETS, SecretAsk};
use model::{ACCOUNTS, Generation, Kept, NUMBER, ON_NODE, State, WAITING};
use program::{Awaiting, Ctx, Error, MockHost, Program, QueryCtx};

use super::renewal::Chain;
use super::signing_in::{NODE, placed_with};
use super::*;

const BASE: &str = "http://127.0.0.1:9009";
const ADDED: u64 = 4;

pub(super) fn key() -> (String, String) {
    ("llamacpp".to_owned(), "desk".to_owned())
}

pub(super) fn chain_beside(state: State) -> Chain {
    let chain = Chain::of(&[], State::Ready);
    let held = chain.0.clone();
    let ctx = held.exec(MockHost::env(contract::PROGRAM));
    let row = (NODE.to_vec(), BASE, Kind::None, 1_u64, &state);
    let kept: Kept = abi::decode(&abi::encode(&row)).unwrap();
    let here = (NODE.to_vec(), key());
    ACCOUNTS.put(&ctx, &key(), &kept);
    let number = ADDED;
    NUMBER.put(&ctx, &key(), &Generation { number, added: 1 });
    ON_NODE.insert(&ctx, &here);
    if state == State::Waiting {
        WAITING.insert(&ctx, &here);
    }
    chain
}

fn node_beside(state: State) -> MockHost {
    let host = MockHost::placed();
    chain_beside(state).read_by(&host);
    host
}

fn without_secrets() -> Vec<u8> {
    placed_with(vec![Capability::Loopback])
}

#[test]
fn a_server_that_needs_no_key_is_taken_where_model_keeps_no_secrets() {
    let event = Event::Changed {
        id: taking::FOLLOWED,
        since: 1,
        height: 2,
        writes: vec![(WAITING.key(&(NODE.to_vec(), key())), Some(Vec::new()))],
    };
    let mut landed = Vec::new();
    let host = node_beside(State::Waiting);
    let (ran, _) = host.run_placed::<crate::ModelHalo>(&event, |call| match call.target.as_str() {
        PLACEMENT => Ok(without_secrets()),
        HOLD => Ok(Vec::new()),
        LAND => {
            let (_, op): (String, Vec<u8>) = abi::decode(&call.payload).unwrap();
            landed.push(abi::decode::<Op>(&op).unwrap());
            Ok(Vec::new())
        }
        other => panic!("{other}"),
    });
    ran.unwrap();
    let ready = (model::registered(&key(), Some(ADDED)), State::Ready);
    assert_eq!(landed, [Op::Checked(vec![ready])]);
}

struct Naming;

impl Program for Naming {
    const NAME: &'static str = contract::PROGRAM;
    type Op = ();
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl Awaiting for Naming {
    async fn execute(ctx: Ctx, (): ()) -> Result<(), Error> {
        let named = |number| model::registered(&key(), Some(number));
        let account = accounts::named(&ctx, &named(ADDED)).await?;
        let account = account.expect("the chain says all there is of it");
        assert_eq!((account.base.as_str(), &account.auth), (BASE, &Auth::None));
        assert_eq!(accounts::named(&ctx, &named(ADDED + 1)).await?, None);
        Ok(())
    }
}

#[test]
fn a_call_finds_a_server_that_needs_no_key_where_model_keeps_no_secrets() {
    let host = node_beside(State::Ready);
    let (ran, _) = host.run_placed::<Naming>(&(), |call| match call.target.as_str() {
        PLACEMENT => Ok(without_secrets()),
        other => panic!("{other}"),
    });
    ran.unwrap();
}

/// The secrets a computer whose `placement` this is lets go of as it loads model.
fn forgotten_on_loading(placement: &[u8]) -> Vec<String> {
    let mut forgotten = Vec::new();
    let host = node_beside(State::Ready);
    let _ = host.run_placed::<crate::ModelHalo>(&Event::Placed { id: 4 }, |call| {
        if call.target == SECRETS
            && let SecretAsk::Remove { name } = abi::decode(&call.payload).unwrap()
        {
            forgotten.push(name);
            return Ok(Vec::new());
        }
        match call.target.as_str() {
            PLACEMENT => Ok(placement.to_vec()),
            _ => Err(program::invalid("only its secrets are asked about here")),
        }
    });
    forgotten
}

#[test]
fn a_computer_that_loads_model_lets_go_of_the_key_that_opened_screenshots() {
    let keeps_secrets = placed_with(vec![Capability::Secrets]);
    assert_eq!(forgotten_on_loading(&keeps_secrets), ["opener"]);
    assert!(forgotten_on_loading(&without_secrets()).is_empty());
}
