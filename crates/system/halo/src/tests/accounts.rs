//! A claimed node's key acts as the account identity keeps for it at halo's word, and stops acting
//! once the node leaves the list.

use ::program::{Error, MockChain, Origin, Scheme, code};
use identity::Identity;

use super::{as_key, key};
use crate::{Genesis, Halo, NODES, Node, Op, PROGRAM, Query, Reply, Writes};

const OWNER: u8 = 60;
const NODE: u8 = 70;
const LEAVING: u8 = 71;

fn seated(mut chain: MockChain) -> MockChain {
    chain.seat::<Identity>(identity::PROGRAM);
    let halo = abi::kernel::identity::Ask::RegisterProgram {
        program: PROGRAM.into(),
    };
    chain
        .kernel(identity::PROGRAM, abi::kernel::Ask::Identity(halo))
        .unwrap();
    chain
}

fn founded() -> MockChain {
    let mut chain = MockChain::default();
    chain.seat::<Halo>(PROGRAM);
    let genesis = Genesis {
        lanes: Vec::new(),
        grants: Vec::new(),
        optional: Vec::new(),
    };
    chain.init(PROGRAM, &genesis).unwrap();
    chain
}

fn person(chain: &MockChain, n: u8) -> u64 {
    let create = identity::Op::Create {
        name: format!("owner {n}"),
        scheme: Scheme::Ed25519,
    };
    let made = chain.submit(as_key(n), identity::PROGRAM, &create).unwrap();
    abi::decode(&made).unwrap()
}

fn acts_as(chain: &MockChain, n: u8) -> Result<Option<u64>, Error> {
    let asked = identity::Query::OfKey { key: key(n) };
    match chain.query(identity::PROGRAM, &asked)? {
        identity::Reply::Number(number) => Ok(number),
        other => panic!("OfKey answers a number, not {other:?}"),
    }
}

fn halo_account(chain: &MockChain) -> u64 {
    let asked = identity::Query::OfProgram {
        program: PROGRAM.into(),
    };
    match chain.query(identity::PROGRAM, &asked).unwrap() {
        identity::Reply::Number(Some(number)) => number,
        other => panic!("halo holds its own account, not {other:?}"),
    }
}

fn manager_of(chain: &MockChain, number: u64) -> u64 {
    let asked = identity::Query::Get { number };
    let account = match chain.query(identity::PROGRAM, &asked).unwrap() {
        identity::Reply::Account(Some(account)) => account,
        other => panic!("account {number} is kept, not {other:?}"),
    };
    match account.control {
        identity::Control::Program { manager, .. } => manager,
        other => panic!("account {number} is a program account, not {other:?}"),
    }
}

fn registered(chain: &MockChain, node: u8, owner: u64) -> Result<(), Error> {
    let register = Op::Register { owner };
    chain.submit(as_key(node), PROGRAM, &register).map(drop)
}

fn claimed(chain: &MockChain, node: u8) -> Result<(), Error> {
    let claim = Op::Claim { node: key(node) };
    chain.submit(as_key(OWNER), PROGRAM, &claim).map(drop)
}

fn writes(chain: &MockChain, node: u8) -> Option<Writes> {
    let asked = Query::Writes { key: key(node) };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::Writes(writes) => writes,
        other => panic!("Writes answers what a node writes as, not {other:?}"),
    }
}

#[test]
fn a_claimed_nodes_key_acts_as_an_account_halo_manages() {
    let chain = seated(founded());
    let owner = person(&chain, OWNER);
    registered(&chain, NODE, owner).unwrap();
    assert_eq!(acts_as(&chain, NODE).unwrap(), None);
    let unclaimed = Writes {
        account: None,
        why: None,
    };
    assert_eq!(writes(&chain, NODE), Some(unclaimed));
    assert_eq!(writes(&chain, LEAVING), None);
    claimed(&chain, NODE).unwrap();
    let machine = acts_as(&chain, NODE)
        .unwrap()
        .expect("the claimed node's key acts");
    let as_the_machine = Writes {
        account: Some(machine),
        why: None,
    };
    assert_eq!(writes(&chain, NODE), Some(as_the_machine));
    assert_eq!(manager_of(&chain, machine), halo_account(&chain));
    claimed(&chain, NODE).unwrap();
    assert_eq!(acts_as(&chain, NODE).unwrap(), Some(machine));
}

#[test]
fn a_claim_that_gave_no_account_says_why_until_one_does() {
    let chain = founded();
    let owner = 2;
    chain.hold(key(OWNER), owner);
    registered(&chain, NODE, owner).unwrap();
    claimed(&chain, NODE).unwrap();
    let chain = seated(chain);
    assert_eq!(person(&chain, OWNER), owner);
    assert_eq!(acts_as(&chain, NODE).unwrap(), None);
    let without = writes(&chain, NODE).expect("a listed node");
    assert_eq!(without.account, None);
    assert_eq!(without.why.as_deref(), Some(identity::PROGRAM));
    claimed(&chain, NODE).unwrap();
    let machine = acts_as(&chain, NODE)
        .unwrap()
        .expect("the owner's claim gives the key its account");
    let given = Writes {
        account: Some(machine),
        why: None,
    };
    assert_eq!(writes(&chain, NODE), Some(given));
    assert_eq!(manager_of(&chain, machine), halo_account(&chain));
}

#[test]
fn a_node_taken_off_the_list_or_leaving_it_stops_acting() {
    let chain = seated(founded());
    let owner = person(&chain, OWNER);
    for node in [NODE, LEAVING] {
        registered(&chain, node, owner).unwrap();
        claimed(&chain, node).unwrap();
    }
    let unlist = Op::Unlist { node: key(NODE) };
    chain.submit(as_key(OWNER), PROGRAM, &unlist).unwrap();
    assert_eq!(acts_as(&chain, NODE).unwrap_err().code, code::UNAUTHORIZED);
    chain.submit(as_key(LEAVING), PROGRAM, &Op::Leave).unwrap();
    assert_eq!(
        acts_as(&chain, LEAVING).unwrap_err().code,
        code::UNAUTHORIZED
    );
    let again = registered(&chain, NODE, owner).unwrap_err();
    assert_eq!(again.code, code::UNAUTHORIZED);
}

fn owned_since_before_claims_gave_accounts(chain: &MockChain, node: Vec<u8>, owner: u64) {
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let row = Node {
        key: node.clone(),
        owner: Some(owner),
        asks: None,
        since: 2,
    };
    NODES.put(&ctx, &node, &row);
}

#[test]
fn an_upgrade_gives_each_owned_node_on_no_account_its_own() {
    const ASKING: u8 = 72;
    const STOPPED: u8 = 73;
    let no_nodes_key = vec![7; 8];
    let chain = seated(founded());
    let owner = person(&chain, OWNER);
    owned_since_before_claims_gave_accounts(&chain, key(NODE), owner);
    owned_since_before_claims_gave_accounts(&chain, no_nodes_key.clone(), owner);
    registered(&chain, ASKING, owner).unwrap();
    registered(&chain, STOPPED, owner).unwrap();
    claimed(&chain, STOPPED).unwrap();
    let stop = identity::Op::NodeAccount {
        key: key(STOPPED),
        active: false,
    };
    let as_halo = Origin::Program(PROGRAM.into());
    chain.submit(as_halo, identity::PROGRAM, &stop).unwrap();
    assert_eq!(acts_as(&chain, NODE).unwrap(), None);

    moves::begin_again(
        &chain.host(PROGRAM).exec(chain.env(PROGRAM)),
        crate::upgrade::MOVES,
        "accounts of nodes owned before a claim gave one",
    );
    chain.submit(as_key(OWNER), PROGRAM, &Op::CarryOn).unwrap();

    let machine = acts_as(&chain, NODE)
        .unwrap()
        .expect("the owned node's key acts");
    assert_eq!(manager_of(&chain, machine), halo_account(&chain));
    assert_eq!(acts_as(&chain, ASKING).unwrap(), None);
    let stopped = acts_as(&chain, STOPPED).unwrap_err();
    assert_eq!(stopped.code, code::UNAUTHORIZED);
    let asked = Query::Writes { key: no_nodes_key };
    let Reply::Writes(Some(refused)) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Writes answers what a listed node writes as");
    };
    assert_eq!(refused.account, None);
    assert!(refused.why.is_some(), "identity's reason is kept");
}
