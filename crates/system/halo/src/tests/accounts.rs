//! A claimed node's key acts as the account identity keeps for it at halo's word, one that came by
//! its owner's invite does at once, and each stops acting once the node leaves the list. Nothing runs
//! on one before its owner said so by name, however it became theirs.

use ::program::{Error, MockChain, Origin, Scheme, code};
use identity::Identity;

use super::slots::lets;
use super::waiting::after_a_round_of_every_place;
use super::{Roster, as_key, key, seat_validators};
use crate::placements::INVITED;
use crate::{
    Capability, Genesis, Grants, Halo, LONGEST_COMPUTER_NAME, NODES, Node, Op, PROGRAM, Query,
    Reply, Writes,
};

const OWNER: u8 = 60;
const NODE: u8 = 70;
const LEAVING: u8 = 71;

fn seated(mut chain: MockChain) -> MockChain {
    chain.seat::<Identity>(identity::PROGRAM);
    seat_validators(&mut chain);
    for program in [identity::PROGRAM, PROGRAM] {
        let host = chain.host(program);
        host.borrow_mut().verifier = Some(Box::new(|_, _, namespace, message, signature| {
            signature == [namespace, message].concat()
        }));
    }
    let halo = abi::kernel::identity::Ask::RegisterProgram {
        program: PROGRAM.into(),
    };
    chain
        .kernel(identity::PROGRAM, abi::kernel::Ask::Identity(halo))
        .unwrap();
    chain
}

fn founded() -> MockChain {
    founded_with(Vec::new(), Vec::new())
}

fn founded_with(grants: Vec<(String, Grants)>, for_owners: Vec<(String, bool)>) -> MockChain {
    let mut chain = MockChain::default();
    chain.seat::<Halo>(PROGRAM);
    chain.seat::<Roster>(programs_contract::PROGRAM);
    let genesis = Genesis {
        lanes: Vec::new(),
        grants,
        optional: Vec::new(),
        for_owners,
    };
    chain.init(PROGRAM, &genesis).unwrap();
    chain
}

fn founded_with_work_for_owners() -> MockChain {
    let needs = Grants {
        grants: vec![Capability::Shell],
        targets: Vec::new(),
    };
    let grants = vec![("workspace".to_owned(), needs)];
    founded_with(grants, vec![("workspace".to_owned(), true)])
}

fn works_for_its_owner(chain: &MockChain, node: u8) -> bool {
    let asked = Query::Does {
        node: key(node),
        after: None,
        limit: None,
    };
    let programs = match chain.query(PROGRAM, &asked).unwrap() {
        Reply::Does { programs, .. } => programs,
        other => panic!("Does answers what a computer does, not {other:?}"),
    };
    let mut stands = (programs.iter()).filter_map(|does| does.read().unwrap().stands);
    stands.any(|stands| stands.for_its_owner)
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

const INVITE: [u8; 32] = [9; 32];
const STRANGER: u8 = 72;

fn invites_a_node(chain: &MockChain) {
    invites_for(chain, OWNER, None);
}

fn invites_for(chain: &MockChain, maker: u8, owner: Option<u64>) {
    let invite = identity::Op::InviteNode {
        key: Some(INVITE.to_vec()),
        owner,
    };
    chain
        .submit(as_key(maker), identity::PROGRAM, &invite)
        .unwrap();
}

fn withdraws(chain: &MockChain, maker: u8) {
    let withdraw = identity::Op::WithdrawInvite {
        key: INVITE.to_vec(),
    };
    chain
        .submit(as_key(maker), identity::PROGRAM, &withdraw)
        .unwrap();
}

fn asks(chain: &MockChain, account: u64) -> Vec<crate::Asking> {
    let asked = Query::Asking {
        account,
        after: None,
        limit: None,
    };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::Asking { nodes, .. } => nodes.iter().map(|node| node.read().unwrap()).collect(),
        other => panic!("Asking answers who asks, not {other:?}"),
    }
}

fn comes_invited(chain: &MockChain, node: u8, proves: u8) -> Result<(), Error> {
    comes_invited_as(chain, node, proves, "shed")
}

fn comes_invited_as(chain: &MockChain, node: u8, proves: u8, name: &str) -> Result<(), Error> {
    let bound = identity::InviteUse {
        network: b"net".to_vec(),
        scheme: Scheme::Ed25519,
        key: key(proves),
    };
    let register = Op::RegisterInvited {
        name: name.into(),
        invite: INVITE.to_vec(),
        proof: [identity::INVITE_NAMESPACE, &bound.preimage()].concat(),
    };
    chain.submit(as_key(node), PROGRAM, &register).map(drop)
}

fn listed(chain: &MockChain, node: u8) -> Option<Node> {
    let asked = Query::Node { key: key(node) };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::Node(node) => node,
        other => panic!("Node answers one node, not {other:?}"),
    }
}

fn owned(chain: &MockChain, owner: u64) -> Vec<Vec<u8>> {
    let asked = Query::NodesOf {
        owner,
        after: None,
        limit: None,
    };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::Nodes { nodes, .. } => nodes.into_iter().map(|node| node.key).collect(),
        other => panic!("NodesOf answers nodes, not {other:?}"),
    }
}

#[test]
fn a_node_no_account_vouches_for_may_ask_so_a_closed_network_tells_it_which_ops_there_are() {
    let for_anyone = <Halo as ::program::Program>::anyone();
    assert_eq!(for_anyone.queries, ["Node"]);
}

#[test]
fn a_node_that_proves_its_owners_invite_is_theirs_and_acts_at_once() {
    let chain = seated(founded());
    let owner = person(&chain, OWNER);
    invites_a_node(&chain);
    comes_invited(&chain, NODE, NODE).unwrap();
    let node = listed(&chain, NODE).expect("the invited node is listed");
    assert_eq!((node.owner, node.asks), (Some(owner), None));
    assert_eq!(owned(&chain, owner), [key(NODE)]);
    let machine = acts_as(&chain, NODE).unwrap().expect("its key acts");
    assert_eq!(manager_of(&chain, machine), halo_account(&chain));
    let as_the_machine = Writes {
        account: Some(machine),
        why: None,
    };
    assert_eq!(writes(&chain, NODE), Some(as_the_machine));
    let used = comes_invited(&chain, STRANGER, STRANGER).unwrap_err();
    assert_eq!(used.code, code::NOT_FOUND);
    assert_eq!(listed(&chain, STRANGER), None);
}

#[test]
fn a_node_that_proves_nothing_or_brings_a_persons_invite_is_not_listed_at_all() {
    let chain = seated(founded());
    let owner = person(&chain, OWNER);
    invites_a_node(&chain);
    let unproven = comes_invited(&chain, STRANGER, NODE).unwrap_err();
    assert_eq!(unproven.code, code::UNAUTHORIZED);
    assert_eq!(listed(&chain, STRANGER), None);
    withdraws(&chain, OWNER);
    let a_persons = identity::Op::Invite {
        key: INVITE.to_vec(),
    };
    chain
        .submit(as_key(OWNER), identity::PROGRAM, &a_persons)
        .unwrap();
    let refused = comes_invited(&chain, NODE, NODE).unwrap_err();
    assert_eq!(refused.code, code::NOT_FOUND);
    assert_eq!(listed(&chain, NODE), None);
    assert_eq!(owned(&chain, owner), Vec::<Vec<u8>>::new());
}

#[test]
fn a_node_another_account_owns_is_not_moved_by_an_invite_and_the_invite_stands() {
    let chain = seated(founded());
    let inviter = person(&chain, OWNER);
    let other = person(&chain, STRANGER);
    registered(&chain, NODE, other).unwrap();
    let claim = Op::Claim { node: key(NODE) };
    chain.submit(as_key(STRANGER), PROGRAM, &claim).unwrap();
    invites_a_node(&chain);
    let refused = comes_invited(&chain, NODE, NODE).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    assert_eq!(owned(&chain, other), [key(NODE)]);
    comes_invited(&chain, LEAVING, LEAVING).unwrap();
    assert_eq!(owned(&chain, inviter), [key(LEAVING)]);
}

#[test]
fn a_node_that_already_asks_becomes_the_inviters_and_waits_for_nobody() {
    let chain = seated(founded());
    let owner = person(&chain, OWNER);
    let other = person(&chain, STRANGER);
    registered(&chain, NODE, other).unwrap();
    let since = listed(&chain, NODE).unwrap().since;
    invites_a_node(&chain);
    comes_invited(&chain, NODE, NODE).unwrap();
    let node = listed(&chain, NODE).unwrap();
    assert_eq!(
        (node.owner, node.asks, node.since),
        (Some(owner), None, since)
    );
    assert_eq!(asks(&chain, other), Vec::new());
}

#[test]
fn a_node_somebody_elses_line_brought_is_its_owners_only_once_they_say_so_and_brings_in_one() {
    let chain = seated(founded());
    let owner = person(&chain, OWNER);
    person(&chain, STRANGER);
    invites_for(&chain, STRANGER, Some(owner));
    comes_invited(&chain, NODE, NODE).unwrap();
    comes_invited(&chain, LEAVING, LEAVING).unwrap();
    assert_eq!(owned(&chain, owner), Vec::<Vec<u8>>::new());
    assert_eq!(acts_as(&chain, NODE).unwrap(), None);
    let waiting = asks(&chain, owner);
    let named: Vec<_> = (waiting.iter())
        .map(|node| (node.key.clone(), node.name.as_deref()))
        .collect();
    let shed = Some("shed");
    assert_eq!(named, [(key(NODE), shed), (key(LEAVING), shed)]);
    claimed(&chain, NODE).unwrap();
    assert_eq!(owned(&chain, owner), [key(NODE)]);
    let machine = acts_as(&chain, NODE).unwrap().expect("its key acts");
    let asked = identity::Query::Get { number: machine };
    let identity::Reply::Account(Some(account)) = chain.query(identity::PROGRAM, &asked).unwrap()
    else {
        panic!("the machine's account is kept");
    };
    assert_eq!(account.card.name, "shed");
    let one_line_one_computer = claimed(&chain, LEAVING).unwrap_err();
    assert_eq!(one_line_one_computer.code, code::NOT_FOUND);
    assert_eq!(owned(&chain, owner), [key(NODE)]);
    let turned_away = Op::Unlist { node: key(LEAVING) };
    chain.submit(as_key(OWNER), PROGRAM, &turned_away).unwrap();
    assert_eq!(asks(&chain, owner), Vec::new());
}

#[test]
fn a_node_whose_line_was_withdrawn_is_not_let_in_by_a_yes() {
    let chain = seated(founded());
    let owner = person(&chain, OWNER);
    person(&chain, STRANGER);
    invites_for(&chain, STRANGER, Some(owner));
    comes_invited(&chain, NODE, NODE).unwrap();
    withdraws(&chain, STRANGER);
    assert_eq!(claimed(&chain, NODE).unwrap_err().code, code::NOT_FOUND);
    assert_eq!(owned(&chain, owner), Vec::<Vec<u8>>::new());
}

#[test]
fn a_node_that_asks_by_a_line_holds_its_secret_and_leaves_a_name_no_longer_than_a_computers() {
    let chain = seated(founded());
    let owner = person(&chain, OWNER);
    person(&chain, STRANGER);
    invites_for(&chain, STRANGER, Some(owner));
    let names = [LONGEST_COMPUTER_NAME, LONGEST_COMPUTER_NAME + 1].map(|long| "n".repeat(long));
    let [longest, longer] = &names;
    let unproven = comes_invited(&chain, NODE, LEAVING).unwrap_err();
    assert_eq!(unproven.code, code::UNAUTHORIZED);
    for no_computers in [longer.as_str(), " "] {
        let refused = comes_invited_as(&chain, NODE, NODE, no_computers).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT);
    }
    assert_eq!(asks(&chain, owner), Vec::new());
    comes_invited_as(&chain, NODE, NODE, longest).unwrap();
    assert_eq!(asks(&chain, owner)[0].name.as_ref(), Some(longest));
}

#[test]
fn a_node_that_asks_anew_with_no_line_leaves_the_one_it_brought() {
    let chain = seated(founded());
    let owner = person(&chain, OWNER);
    person(&chain, STRANGER);
    invites_for(&chain, STRANGER, Some(owner));
    comes_invited(&chain, NODE, NODE).unwrap();
    withdraws(&chain, STRANGER);
    registered(&chain, NODE, owner).unwrap();
    assert_eq!(asks(&chain, owner)[0].name, None);
    claimed(&chain, NODE).unwrap();
    assert_eq!(owned(&chain, owner), [key(NODE)]);
}

#[test]
fn a_node_a_line_brought_leaves_nothing_once_its_place_is_taken_and_may_bring_the_line_again() {
    let chain = seated(founded());
    let owner = person(&chain, OWNER);
    person(&chain, STRANGER);
    invites_for(&chain, STRANGER, Some(owner));
    comes_invited(&chain, NODE, NODE).unwrap();
    after_a_round_of_every_place(&chain);
    registered(&chain, LEAVING, owner).unwrap();
    let waiting: Vec<_> = asks(&chain, owner)
        .into_iter()
        .map(|node| node.key)
        .collect();
    assert_eq!(waiting, [key(LEAVING)]);
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    assert_eq!(INVITED.get(&ctx, &key(NODE)).unwrap(), None);
    comes_invited(&chain, NODE, NODE).unwrap();
    claimed(&chain, NODE).unwrap();
    assert_eq!(owned(&chain, owner), [key(NODE)]);
}

#[test]
fn a_node_its_owners_own_line_brought_takes_the_place_of_none_that_waits() {
    let chain = seated(founded());
    let owner = person(&chain, OWNER);
    registered(&chain, LEAVING, owner).unwrap();
    after_a_round_of_every_place(&chain);
    invites_a_node(&chain);
    comes_invited(&chain, NODE, NODE).unwrap();
    assert_eq!(owned(&chain, owner), [key(NODE)]);
    assert_eq!(listed(&chain, LEAVING).unwrap().asks, Some(owner));
}

/// What the owner sends to have commands run on the computer for them and their agents.
fn has_it_work_for_its_owner(chain: &MockChain) -> Result<(), Error> {
    let place = Op::PlaceFor {
        node: key(NODE),
        program: "workspace".into(),
        callers: None,
    };
    chain.submit(as_key(OWNER), PROGRAM, &place).map(drop)
}

fn only_its_owners_yes_by_name_has_it_run_anything(chain: &MockChain) {
    assert!(!works_for_its_owner(chain, NODE), "nobody was asked yet");
    let unasked = has_it_work_for_its_owner(chain).unwrap_err();
    assert_eq!(unasked.code, code::WRONG_STATE);
    assert!(unasked.message.contains("allow_program"), "{unasked:?}");
    lets(chain, OWNER, NODE, "workspace", &[Capability::Shell]).unwrap();
    has_it_work_for_its_owner(chain).unwrap();
    assert!(works_for_its_owner(chain, NODE));
}

#[test]
fn a_computer_the_owners_own_line_brought_runs_nothing_until_they_say_yes_to_it_by_name() {
    let chain = seated(founded_with_work_for_owners());
    person(&chain, OWNER);
    invites_a_node(&chain);
    comes_invited(&chain, NODE, NODE).unwrap();
    only_its_owners_yes_by_name_has_it_run_anything(&chain);
}

fn runs_nothing_as_it_is_claimed(comes: impl Fn(&MockChain, u64) -> Result<(), Error>) {
    let chain = seated(founded_with_work_for_owners());
    let owner = person(&chain, OWNER);
    comes(&chain, owner).unwrap();
    assert!(!asks(&chain, owner)[0].starts);
    claimed(&chain, NODE).unwrap();
    only_its_owners_yes_by_name_has_it_run_anything(&chain);
}

#[test]
fn a_computer_that_asked_runs_nothing_as_it_is_claimed_whether_a_line_brought_it_or_none() {
    runs_nothing_as_it_is_claimed(|chain, owner| registered(chain, NODE, owner));
    runs_nothing_as_it_is_claimed(|chain, owner| {
        person(chain, STRANGER);
        invites_for(chain, STRANGER, Some(owner));
        comes_invited(chain, NODE, NODE)
    });
}

#[test]
fn a_line_run_again_on_an_owners_computer_starts_nothing_they_switched_off_and_is_used_up() {
    let chain = seated(founded_with_work_for_owners());
    let owner = person(&chain, OWNER);
    person(&chain, STRANGER);
    invites_a_node(&chain);
    comes_invited(&chain, NODE, NODE).unwrap();
    lets(&chain, OWNER, NODE, "workspace", &[Capability::Shell]).unwrap();
    has_it_work_for_its_owner(&chain).unwrap();
    let switch_off = Op::Unplace { id: 0 };
    chain.submit(as_key(OWNER), PROGRAM, &switch_off).unwrap();
    for maker in [OWNER, STRANGER] {
        invites_for(&chain, maker, Some(owner));
        comes_invited(&chain, NODE, NODE).unwrap();
        assert!(!works_for_its_owner(&chain, NODE), "it stays switched off");
        let used = comes_invited(&chain, LEAVING, LEAVING).unwrap_err();
        assert_eq!(used.code, code::NOT_FOUND);
    }
}
