//! Which program accounts are told as computers': whoever made one, in whichever order its keys came,
//! and those an identity from before kept as agents.
use identity_contract::Sort;
use programs_contract::mock::Renamer;

use super::finding::{among, founded, links};
use super::nodes::{NODE, told_by_halo};
use super::*;

const SEAT: [u8; 32] = [0x41; 32];
const LISTED: [u8; 32] = [0x42; 32];

/// The computers this network has: `members` as valset keeps them, `nodes` as halo lists them.
pub(super) fn has_computers(store: &MockHost, members: &[[u8; 32]], nodes: &[[u8; 32]]) {
    use halo_contract as halo;
    use valset_contract as valset;
    let (members, nodes) = (members.to_vec(), nodes.to_vec());
    let seated = move |_: Env, asked: &[u8]| match abi::decode(asked).unwrap() {
        valset::Query::Membership { key } => {
            let is_one = members.iter().any(|member| member == key.as_slice());
            let membership = is_one.then(|| valset::Membership {
                key,
                address: None,
                halo: String::new(),
                role: valset::Role::Resident,
            });
            Ok(abi::encode(&valset::Reply::Membership(membership)))
        }
        valset::Query::QueryPolicy => {
            let policy = valset::QueryPolicy::Signed;
            Ok(abi::encode(&valset::Reply::QueryPolicy(policy)))
        }
        other => panic!("identity asks whether a key is a member's, and no {other:?}"),
    };
    let listed = move |_: Env, asked: &[u8]| match abi::decode(asked).unwrap() {
        halo::Query::Node { key } => {
            let is_one = nodes.iter().any(|node| node == key.as_slice());
            let node = is_one.then_some(halo::Node {
                key,
                owner: None,
                asks: None,
                since: 1,
            });
            Ok(abi::encode(&halo::Reply::Node(node)))
        }
        other => panic!("identity asks whether a key is a node's, and no {other:?}"),
    };
    let role = MockHost::role;
    let mut state = store.borrow_mut();
    let siblings = &mut state.siblings;
    siblings.insert(role(abi::role::VALIDATORS), Box::new(seated));
    siblings.insert(role(abi::role::HALO), Box::new(listed));
}

fn category(store: &MockHost, number: u64) -> Category {
    match get(store, number).control {
        Control::Program { category, .. } => category,
        other => panic!("{other:?}"),
    }
}

fn runs_on(store: &MockHost, account: u64, program: Option<&str>) {
    let script = program.map(|calls| Script {
        calls: calls.into(),
        config: String::new(),
    });
    let op = Op::SetScript { account, script };
    run(store, &signed(store, ALICE), op).unwrap();
}

#[test]
fn an_account_only_computers_act_as_is_a_computers_whoever_made_it() {
    let store = memory();
    has_computers(&store, &[SEAT], &[LISTED]);
    create(&store, ALICE, "Alice");
    let seat = create_agent(&store, ALICE, "validator");
    assert_eq!(category(&store, seat), Category::Agent, "no key says whose");
    add_agent_key(&store, ALICE, seat, &SEAT).unwrap();
    assert_eq!(category(&store, seat), Category::Computer);
    add_agent_key(&store, ALICE, seat, &LISTED).unwrap();
    assert_eq!(category(&store, seat), Category::Computer);
    add_agent_key(&store, ALICE, seat, BOT).unwrap();
    assert_eq!(category(&store, seat), Category::Agent, "a bot acts as it");
    let bot_goes = Op::RemoveKey {
        account: seat,
        key: BOT.to_vec(),
    };
    run(&store, &signed(&store, ALICE), bot_goes).unwrap();
    assert_eq!(category(&store, seat), Category::Computer);
    account_of(&store, "harness");
    runs_on(&store, seat, Some("harness"));
    assert_eq!(category(&store, seat), Category::Agent, "a program runs it");
    runs_on(&store, seat, None);
    assert_eq!(category(&store, seat), Category::Computer);
}

#[test]
fn a_computers_account_that_loses_its_key_or_its_place_waits_as_the_computers_it_was() {
    let store = memory();
    has_computers(&store, &[SEAT], &[]);
    create(&store, ALICE, "Alice");
    let seat = create_agent(&store, ALICE, "validator");
    add_agent_key(&store, ALICE, seat, &SEAT).unwrap();
    has_computers(&store, &[], &[]);
    assert_eq!(told_by_halo(&store, &SEAT, false), None);
    assert_eq!(category(&store, seat), Category::Computer);
    let key_goes = Op::RemoveKey {
        account: seat,
        key: SEAT.to_vec(),
    };
    run(&store, &signed(&store, ALICE), key_goes).unwrap();
    assert_eq!(category(&store, seat), Category::Computer);
}

#[test]
fn an_account_whose_computer_joins_later_is_its_once_halo_tells_of_it() {
    let store = memory();
    create(&store, ALICE, "Alice");
    let shed = create_agent(&store, ALICE, "shed");
    add_agent_key(&store, ALICE, shed, &LISTED).unwrap();
    assert_eq!(category(&store, shed), Category::Agent);
    has_computers(&store, &[], &[LISTED]);
    assert_eq!(told_by_halo(&store, &LISTED, true), None);
    assert_eq!(category(&store, shed), Category::Computer);
}

#[test]
fn whoever_looks_for_somebody_meets_no_computer() {
    for store in [founded(), memory()] {
        has_computers(&store, &[SEAT], &[]);
        create(&store, ALICE, "Alice");
        let scout = create_agent(&store, ALICE, "valet");
        let seat = create_agent(&store, ALICE, "validator");
        add_agent_key(&store, ALICE, seat, &SEAT).unwrap();
        assert_eq!(among(&store, Sort::Agent), [scout]);
        assert_eq!(among(&store, Sort::Computer), [seat]);
        let named = |programs| {
            let asked = Query::Named {
                starts: "val".into(),
                programs,
                page: PageRequest::first(20),
            };
            let Reply::Found(page) = query(&store, asked) else {
                panic!("Named answers a page of faces");
            };
            let faces = page.items.iter().map(|face| face.read().unwrap().number);
            faces.collect::<Vec<u64>>()
        };
        assert_eq!(named(false), [scout]);
        assert_eq!(named(true), [scout, seat]);
        let links = links(&store, "val");
        let links: Vec<&str> = links.iter().map(|(_, name, _)| name.as_str()).collect();
        assert_eq!(links, ["valet"]);
    }
}

#[test]
fn an_upgrade_tells_the_computers_an_older_identity_kept_as_agents() {
    let store = memory();
    let renamer = MockHost::default();
    store.sibling::<Renamer>(MockHost::role(abi::role::PROGRAMS), &renamer);
    Renamer::execute(&renamer.exec(MockHost::env("programs")), Vec::new()).unwrap();
    has_computers(&store, &[SEAT], &[]);
    create(&store, ALICE, "Alice");
    let machine = told_by_halo(&store, &NODE, true).unwrap();
    let [scout, seat] = [(BOT, "Scout"), (SEAT.as_slice(), "validator")].map(|(key, name)| {
        let account = create_agent(&store, ALICE, name);
        add_agent_key(&store, ALICE, account, key).unwrap();
        account
    });
    let upgrade = || store.exec(MockHost::env(crate::PROGRAM));
    for number in [machine, seat] {
        let mut account = get(&store, number);
        if let Control::Program { category, .. } = &mut account.control {
            *category = Category::Agent;
        }
        crate::finding::keep(&upgrade(), &account).unwrap();
    }
    assert_eq!(among(&store, Sort::Agent), [machine, scout, seat]);
    moves::walked(upgrade, crate::upgrade::MOVES);
    assert_eq!(among(&store, Sort::Agent), [scout]);
    assert_eq!(among(&store, Sort::Computer), [machine, seat]);
}
