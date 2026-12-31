//! An agent's reach on a node: confined with nothing opened until the node's owner sets it, set or
//! cleared by that owner alone and counted while it owns the node, and what taking it back ends.
use ::program::{Blob, Error, MockChain, Origin, code, interface_code};

use super::route::{
    NODE_A, agent, agent_of, bash, claimed, codes, streamed, terms, through_harness, to_stop, world,
};
use super::{AccountNumber, HARNESS, OTHER_KEY, OWNER_KEY};
use crate::*;

pub(super) const AGENT: AccountNumber = 66;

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
    set_for(chain, key, AGENT, reach)
}

fn set_for(
    chain: &MockChain,
    key: &[u8],
    agent: AccountNumber,
    reach: Option<Reach>,
) -> Result<Vec<u8>, Error> {
    let op = Op::Reach {
        node: NODE_A.to_vec(),
        agent,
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
    assert!(refused.message.ends_with(" to send this op"), "{refused}");
    assert_eq!(reach_of(&world.chain), nothing_opened());
}

#[test]
fn closing_what_an_agent_reaches_asks_for_that_and_names_what_takes_it_off_the_computer() {
    let world = world();
    let chain = &world.chain;
    let slot = world.placed[0];
    let scout = agent(chain, "scout");
    terms(chain, slot, &[], Some(vec![scout]));
    let refused = |op: Op| {
        let other = Origin::Signed(OTHER_KEY.to_vec());
        let refused = chain.submit(other, PROGRAM, &op).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED);
        assert!(refused.message.ends_with(" to send this op"), "{refused}");
        refused.message
    };
    let close = Op::ChangeReach {
        node: NODE_A.to_vec(),
        agent: scout,
        open: Vec::new(),
        close: vec!["/data".into()],
        connect: Vec::new(),
        disconnect: Vec::new(),
    };
    let cleared = Op::Reach {
        node: NODE_A.to_vec(),
        agent: scout,
        reach: None,
    };
    let takes_it_off = "take it off there in place of this: the guide of halo";
    for op in [close, cleared] {
        let said = refused(op);
        assert!(said.contains(takes_it_off), "{said}");
    }
    let opened = Op::Reach {
        node: NODE_A.to_vec(),
        agent: scout,
        reach: Some(open_to(&[("/data", false)])),
    };
    assert!(!refused(opened).contains(takes_it_off), "it is given more");
}

fn open_to(paths: &[(&str, bool)]) -> Reach {
    let opened = |(path, writable): &(&str, bool)| Opened {
        path: (*path).into(),
        writable: *writable,
    };
    Reach::Confined {
        opened: paths.iter().map(opened).collect(),
    }
}

#[test]
fn nobody_opens_more_as_the_owner_and_whoever_they_entrusted_closes() {
    let world = world();
    let chain = &world.chain;
    let code = Blob {
        kind: "program".into(),
        body: interface_code::<Workspace>(),
    };
    let named = programs_role::mock::ROSTERED;
    let mut roster = chain.host(abi::role::PROGRAMS).borrow_mut();
    roster.blobs.insert(named, code);
    drop(roster);
    let owner = account_of(chain, OWNER_KEY);
    let helper = agent_of(chain, OWNER_KEY, "helper");
    let ops = ["reach", "change_reach"].map(|op| identity::NamedOp {
        program: PROGRAM.into(),
        op: op.into(),
    });
    let entrusts = identity::Op::Entrust {
        to: identity::Holder::Account(helper),
        managed_by: Some(owner),
        ops: ops.to_vec(),
    };
    let signed = Origin::Signed(OWNER_KEY.to_vec());
    chain.submit(signed, identity::PROGRAM, &entrusts).unwrap();
    let as_the_owner = |op: Op| {
        let sent = identity::Op::ActFor {
            account: owner,
            program: PROGRAM.into(),
            op: abi::encode(&op),
        };
        chain.submit_acting(HARNESS, helper, identity::PROGRAM, &sent)
    };
    let whole = |reach: Option<Reach>| Op::Reach {
        node: NODE_A.to_vec(),
        agent: helper,
        reach,
    };
    let change = |open: &[&str], close: &[&str]| Op::ChangeReach {
        node: NODE_A.to_vec(),
        agent: helper,
        open: (open.iter())
            .map(|path| Opened {
                path: (*path).into(),
                writable: false,
            })
            .collect(),
        close: close.iter().map(|path| (*path).into()).collect(),
        connect: Vec::new(),
        disconnect: Vec::new(),
    };
    for more in [whole(Some(Reach::Unconfined)), change(&["/letters"], &[])] {
        let refused = as_the_owner(more).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED);
        assert!(refused.message.contains("in person"), "{refused}");
    }
    assert_eq!(listed(chain), []);
    let both = open_to(&[("/letters", false), ("/notes", false)]);
    set_for(chain, OWNER_KEY, helper, Some(both)).unwrap();
    as_the_owner(change(&[], &["/letters"])).unwrap();
    let left = Reached {
        agent: helper,
        reach: open_to(&[("/notes", false)]),
    };
    assert_eq!(listed(chain), [left]);
    as_the_owner(whole(None)).unwrap();
    assert_eq!(listed(chain), []);

    let others = vec![helper];
    let agrees = identity::Op::AgreeAhead { others };
    let signed = Origin::Signed(OWNER_KEY.to_vec());
    chain.submit(signed, identity::PROGRAM, &agrees).unwrap();
    as_the_owner(change(&["/notes"], &[])).unwrap();
    let opened = Reached {
        agent: helper,
        reach: open_to(&[("/notes", false)]),
    };
    assert_eq!(listed(chain), [opened], "that switch's card named this");
}

fn listed(chain: &MockChain) -> Vec<Reached> {
    let asked = Query::Reaches {
        node: NODE_A.to_vec(),
        page: PageRequest::first(10),
    };
    let Reply::Reaches(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Reaches answers a page")
    };
    page.items
}

#[test]
fn taking_back_reach_ends_the_calls_that_began_with_more_and_their_node_is_asked_to_stop_them() {
    let world = world();
    let chain = &world.chain;
    let scout = agent(chain, "scout");
    let other = agent(chain, "other");
    let narrows = |reach| set_for(chain, OWNER_KEY, scout, reach).unwrap();
    narrows(Some(open_to(&[("/a", false)])));
    through_harness(chain, scout, streamed(bash(false), 1));
    through_harness(chain, other, streamed(bash(false), 2));
    for id in [1, 2] {
        claimed(chain, &NODE_A, id).unwrap();
    }
    narrows(Some(open_to(&[("/a", true), ("/b", false)])));
    narrows(Some(Reach::Unconfined));
    assert!(codes(chain).is_empty(), "wider ends nothing");
    through_harness(chain, scout, streamed(bash(true), 3));
    claimed(chain, &NODE_A, 3).unwrap();
    narrows(Some(open_to(&[("/a", false)])));
    assert_eq!(codes(chain), [halo_queue::WITHDRAWN]);
    assert_eq!(to_stop(chain), [3]);
    narrows(None);
    assert_eq!(codes(chain), [halo_queue::WITHDRAWN; 2]);
    assert_eq!(to_stop(chain), [1, 3]);
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    let began_with = RUNS_AS.get(&ctx, &3).unwrap();
    assert_eq!(
        began_with,
        Some(Reach::Unconfined),
        "kept until its node stopped it, which finds it by the reach it runs with"
    );
}

#[test]
fn a_reach_counts_while_the_account_that_set_it_owns_the_node_and_is_listed_to_be_read() {
    let world = world();
    let chain = &world.chain;
    set(chain, OWNER_KEY, Some(Reach::Unconfined)).unwrap();
    let reached = Reached {
        agent: AGENT,
        reach: Reach::Unconfined,
    };
    assert_eq!(listed(chain), std::slice::from_ref(&reached));
    owned_by(chain, OTHER_KEY);
    assert_eq!(reach_of(chain), nothing_opened());
    assert!(listed(chain).is_empty());
    owned_by(chain, OWNER_KEY);
    assert_eq!(listed(chain), [reached]);
}

#[test]
fn a_computer_off_halos_list_takes_every_reach_on_it_along_and_one_without_its_slot_keeps_them() {
    let world = world();
    let chain = &world.chain;
    for agent in [AGENT, AGENT + 1] {
        set_for(chain, OWNER_KEY, agent, Some(Reach::Unconfined)).unwrap();
    }
    let by_its_key = |op: halo::Op| {
        let its_key = Origin::Signed(NODE_A.to_vec());
        chain.submit(its_key, halo::PROGRAM, &op).unwrap();
    };
    let lost = || {
        let anyone = Origin::Signed(OTHER_KEY.to_vec());
        let lost = Op::Lost {
            node: NODE_A.to_vec(),
            limit: 1,
        };
        chain.submit(anyone, PROGRAM, &lost).unwrap();
        let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
        REACHES.all(&ctx).unwrap().len()
    };
    by_its_key(halo::Op::Unplace {
        id: world.placed[0],
    });
    assert_eq!(lost(), 2);
    by_its_key(halo::Op::Leave);
    assert_eq!([lost(), lost(), lost()], [1, 0, 0]);
}

pub(super) fn account_of(chain: &MockChain, key: &[u8]) -> AccountNumber {
    let of = identity_role::Query::OfKey { key: key.to_vec() };
    let reply = chain.query(identity::PROGRAM, &of).unwrap();
    let identity_role::Reply::Number(Some(account)) = reply else {
        panic!("the key is an account's")
    };
    account
}

fn owned_by(chain: &MockChain, key: &[u8]) {
    let node = NODE_A.to_vec();
    let owner = account_of(chain, key);
    let vote = Origin::Program("valset".into());
    let unlist = halo::Op::Unlist { node: node.clone() };
    chain.submit(vote, halo::PROGRAM, &unlist).unwrap();
    let register = halo::Op::Register { owner };
    chain
        .submit(Origin::Signed(node.clone()), halo::PROGRAM, &register)
        .unwrap();
    let claim = halo::Op::Claim { node };
    chain
        .submit(Origin::Signed(key.to_vec()), halo::PROGRAM, &claim)
        .unwrap();
}

#[test]
fn a_reach_kept_before_owners_were_counts_and_becomes_its_nodes_present_owners() {
    let world = world();
    let chain = &world.chain;
    let gone = vec![9u8; 32];
    for node in [NODE_A.to_vec(), gone] {
        let row = (
            crate::reach::BEFORE.key(&(node, AGENT)),
            abi::encode(&Reach::Unconfined),
        );
        chain.host(PROGRAM).borrow_mut().state.extend([row]);
    }
    assert_eq!(reach_of(chain), Reach::Unconfined);
    moves::walked(
        || chain.host(PROGRAM).exec(chain.env(PROGRAM)),
        crate::upgrade::MOVES,
    );
    assert_eq!(reach_of(chain), Reach::Unconfined);
    assert_eq!(listed(chain).len(), 1);
    owned_by(chain, OTHER_KEY);
    assert_eq!(reach_of(chain), nothing_opened());
}

#[test]
fn the_request_shows_each_permission_on_its_own_path_or_port() {
    use describe::{Value, field};
    let open = vec![
        Opened {
            path: "/work/invoices, paid".into(),
            writable: true,
        },
        Opened {
            path: "/work/archive".into(),
            writable: false,
        },
    ];
    let mut change = Op::ChangeReach {
        node: NODE_A.to_vec(),
        agent: AGENT,
        open: open.clone(),
        close: vec![],
        connect: vec![],
        disconnect: vec![],
    };
    let fields = describe(&change).fields;
    assert_eq!(
        fields,
        [
            field(&format!("Agent #{AGENT}"), Value::Account(AGENT)),
            field("Computer", Value::Key(NODE_A.to_vec())),
            field("Allow read and write", Value::text("/work/invoices, paid")),
            field("Allow read only", Value::text("/work/archive")),
        ]
    );
    let Op::ChangeReach {
        close,
        connect,
        disconnect,
        ..
    } = &mut change
    else {
        unreachable!()
    };
    close.push("/work/old".into());
    connect.push(5432);
    disconnect.push(8080);
    let mixed = describe(&change).fields;
    assert_eq!(mixed[2], field("Remove access", Value::text("/work/old")));
    assert_eq!(mixed[3], field("Remove TCP port", Value::text("8080")));
    assert_eq!(mixed[4..6], fields[2..]);
    assert_eq!(mixed[6], field("Allow TCP port", Value::text("5432")));
    let replace = Op::Reach {
        node: NODE_A.to_vec(),
        agent: AGENT,
        reach: Some(Reach::Full {
            opened: open,
            connect: vec![5432],
        }),
    };
    let all = describe(&replace);
    assert_ne!(all.title, describe(&change).title);
    assert_eq!(all.fields[3..], mixed[4..]);
}
