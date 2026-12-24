// Operators: the members of the group ownership names as the network's owners. What they suspend, a
// user or an agent, keeps its keys and acts for no one until they or the vote resume it, and every
// account it manages stops with it.

use super::*;
const OWNERS_GROUP: u64 = 1;

pub(super) fn seat_owners(store: &MockHost, member: u64) {
    let answer = move |env: Env, request: &[u8]| {
        use ownership_contract::{Query, Reply};
        let reply = match abi::decode::<Query>(request).unwrap() {
            Query::Owners => Reply::Owners(Some(OWNERS_GROUP)),
            Query::InGroup { group, account } => {
                Reply::InGroup(group == OWNERS_GROUP && account == member)
            }
            Query::Members { group, .. } => {
                assert_eq!(group, OWNERS_GROUP);
                Reply::Members(PageResponse {
                    height: env.height,
                    items: vec![member],
                    next: None,
                })
            }
            other => panic!("identity asks ownership who the owners are, not {other:?}"),
        };
        Ok(abi::encode(&reply))
    };
    store
        .borrow_mut()
        .siblings
        .insert(MockHost::role(abi::role::OWNERSHIP), Box::new(answer));
}

/// Alice, who runs the network.
fn run_by_alice() -> (MockHost, u64) {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    seat_owners(&store, alice);
    (store, alice)
}

fn operates(store: &MockHost, account: u64) -> bool {
    match query(store, Query::Operates { account }) {
        Reply::Operates(operates) => operates,
        other => panic!("{other:?}"),
    }
}

fn standing(store: &MockHost, account: u64) -> Option<Standing> {
    let accounts = vec![account];
    match query(store, Query::Standings { accounts }) {
        Reply::Standings(standings) => standings[0],
        other => panic!("{other:?}"),
    }
}

fn told(store: &MockHost, manager: u64, agent: u64) -> Vec<Standing> {
    let page = PageRequest::every;
    let Reply::Profile(Some(profile)) = query(store, Query::Profile { number: agent }) else {
        panic!("the agent has a profile");
    };
    let all = Query::Profiles {
        after: None,
        limit: 20,
    };
    let Reply::Profiles { profiles, .. } = query(store, all) else {
        panic!("Profiles answers profiles");
    };
    let Reply::Account(Some(got)) = query(store, Query::Get { number: agent }) else {
        panic!("the agent is held");
    };
    let accounts = |asked| match query(store, asked) {
        Reply::Accounts(page) => page.items,
        other => panic!("a page of accounts: {other:?}"),
    };
    let listed = accounts(Query::List { page: page() });
    let managed = accounts(Query::Managed {
        by: manager,
        page: page(),
    });
    let faces = Query::Faces {
        accounts: vec![agent],
    };
    let Reply::Faces(faces) = query(store, faces) else {
        panic!("Faces answers faces");
    };
    let faces = faces.into_iter().flatten().filter_map(|face| face.read());
    let profiles = std::iter::once(profile).chain(profiles);
    let held = std::iter::once(got).chain(listed).chain(managed);
    profiles
        .map(|profile| (profile.number, profile.kind))
        .chain(faces.map(|face| (face.number, face.kind)))
        .chain(held.map(|account| (account.number, account.kind())))
        .filter(|(number, _)| *number == agent)
        .map(|(_, kind)| match kind {
            Kind::Program { standing, .. } => standing,
            other => panic!("an agent is a program account, not {other:?}"),
        })
        .collect()
}

fn suspend(account: u64) -> Op {
    Op::Suspend { account }
}

fn resume(account: u64) -> Op {
    Op::Resume { account }
}

#[test]
fn the_owners_ownership_names_operate_and_nobody_while_it_names_none() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let bob = create(&store, BOB, "Bob");
    let listed = || {
        let page = PageRequest::first(20);
        match query(&store, Query::Operators { page }) {
            Reply::Operators(listed) => listed.items,
            other => panic!("Operators answers a page: {other:?}"),
        }
    };
    assert!(!operates(&store, alice));
    assert_eq!(listed(), Vec::<u64>::new());
    seat_owners(&store, alice);
    assert!(operates(&store, alice));
    assert!(!operates(&store, bob));
    assert_eq!(listed(), [alice]);
}

#[test]
fn an_operator_suspends_a_user_whose_keys_then_act_for_no_one() {
    let (store, alice) = run_by_alice();
    let bob = create(&store, BOB, "Bob");
    let operator = signed(&store, ALICE);

    let access = |env: Env| Identity::access(&store.query(env), &suspend(bob)).unwrap();
    assert_eq!(access(operator.clone()), []);
    assert_eq!(
        access(signed(&store, BOB)),
        [::program::Need::write(crate::account_key(bob))]
    );
    let by_himself = refused(&store, &signed(&store, BOB), suspend(bob));
    assert_eq!(by_himself.code, code::UNAUTHORIZED);

    assert_eq!(standing(&store, bob), Some(Standing::Active));
    run(&store, &operator, suspend(bob)).unwrap();
    assert_eq!(standing(&store, bob), Some(Standing::Suspended));
    assert_eq!(standing(&store, alice), Some(Standing::Active));
    assert_eq!(standing(&store, 99), None);
    let stopped = signed_at(&store, BOB, 100).unwrap_err();
    assert_eq!(stopped.code, code::UNAUTHORIZED);
    assert!(get(&store, bob).holds(BOB), "its keys stay");
    let again = refused(&store, &operator, suspend(bob));
    assert_eq!(again.code, code::WRONG_STATE);

    run(&store, &operator, resume(bob)).unwrap();
    assert_eq!(standing(&store, bob), Some(Standing::Active));
    assert_eq!(
        query(&store, Query::OfKey { key: BOB.to_vec() }),
        Reply::Number(Some(bob))
    );
    let active = refused(&store, &operator, resume(bob));
    assert_eq!(active.code, code::WRONG_STATE);
}

#[test]
fn a_manager_lifts_its_own_pause_and_never_the_networks_suspension() {
    let (store, _) = run_by_alice();
    create(&store, BOB, "Bob");
    let agent = create_agent(&store, BOB, "Scout");
    let (operator, manager) = (signed(&store, ALICE), signed(&store, BOB));

    run(&store, &operator, suspend(agent)).unwrap();
    assert_eq!(standing(&store, agent), Some(Standing::Suspended));
    let by_its_manager = refused(&store, &manager, resume(agent));
    assert_eq!(by_its_manager.code, code::UNAUTHORIZED);
    assert_eq!(standing(&store, agent), Some(Standing::Suspended));

    run(&store, &manager, suspend(agent)).unwrap();
    run(&store, &operator, resume(agent)).unwrap();
    assert_eq!(standing(&store, agent), Some(Standing::Suspended));
    let the_pause = refused(&store, &operator, resume(agent));
    assert_eq!(the_pause.code, code::UNAUTHORIZED);
    run(&store, &manager, resume(agent)).unwrap();
    assert_eq!(standing(&store, agent), Some(Standing::Active));
}

#[test]
fn a_suspended_persons_agents_stop_and_come_back_with_them() {
    let (store, _) = run_by_alice();
    let bob = create(&store, BOB, "Bob");
    let agent = create_agent(&store, BOB, "Scout");
    add_agent_key(&store, BOB, agent, BOT).unwrap();
    let of_the_agent = create_agent(&store, BOT, "Helper");
    let operator = signed(&store, ALICE);
    let standings = || [bob, agent, of_the_agent].map(|account| standing(&store, account));

    run(&store, &operator, suspend(bob)).unwrap();
    assert_eq!(standings(), [Some(Standing::Suspended); 3]);
    assert_eq!(told(&store, bob, agent), [Standing::Suspended; 6]);
    assert_eq!(told(&store, agent, of_the_agent), [Standing::Suspended; 6]);
    let why = refused(&store, &operator, resume(agent));
    assert!(
        why.message.contains(&format!("with account {bob}")),
        "{why:?}"
    );
    run(&store, &operator, resume(bob)).unwrap();
    assert_eq!(standings(), [Some(Standing::Active); 3]);
    assert_eq!(told(&store, bob, agent), [Standing::Active; 6]);

    run(&store, &operator, suspend(bob)).unwrap();
    let validators = MockHost::role(abi::role::VALIDATORS);
    account_of(&store, &validators);
    let vote = from_program(&store, &validators);
    run(&store, &vote, Op::Revoke { account: bob }).unwrap();
    assert_eq!(
        standings(),
        [
            Some(Standing::Revoked),
            Some(Standing::Suspended),
            Some(Standing::Suspended)
        ],
        "revoking them starts none of their agents again"
    );
}

#[test]
fn a_key_the_network_stopped_acted_until_the_first_height_it_was_stopped_at() {
    use super::revoke::acting;
    let (store, _) = run_by_alice();
    let bob = create(&store, BOB, "Bob");
    let agent = create_agent(&store, BOB, "Scout");
    add_agent_key(&store, BOB, agent, BOT).unwrap();
    let at = |key: &[u8], height| Env {
        height,
        ..signed(&store, key)
    };
    let (operator, manager) = (|height| at(ALICE, height), |height| at(BOB, height));
    let acted = || (acting(&store, bob, BOB), acting(&store, agent, BOT));

    run(&store, &operator(7), suspend(agent)).unwrap();
    assert_eq!(acted(), (Acting::Now, Acting::Until(7)));
    run(&store, &manager(8), suspend(agent)).unwrap();
    assert_eq!(acted(), (Acting::Now, Acting::Until(7)));
    run(&store, &operator(9), resume(agent)).unwrap();
    assert_eq!(acted(), (Acting::Now, Acting::Until(7)));
    run(&store, &manager(10), resume(agent)).unwrap();
    assert_eq!(acted(), (Acting::Now, Acting::Now));

    run(&store, &operator(11), suspend(bob)).unwrap();
    assert_eq!(acted(), (Acting::Until(11), Acting::Until(11)));
    run(&store, &operator(12), suspend(agent)).unwrap();
    assert_eq!(acted(), (Acting::Until(11), Acting::Until(11)));
    let validators = MockHost::role(abi::role::VALIDATORS);
    account_of(&store, &validators);
    let vote = Env {
        height: 13,
        ..from_program(&store, &validators)
    };
    let accounts = vec![bob, agent];
    run(&store, &vote, Op::RevokeMany { accounts }).unwrap();
    assert_eq!(acted(), (Acting::Until(11), Acting::Until(11)));
}

#[test]
fn a_suspended_account_takes_no_other_over() {
    let (store, _) = run_by_alice();
    let bob = create(&store, BOB, "Bob");
    let bobs = create_agent(&store, BOB, "Scout");
    let account = create_agent(&store, ALICE, "Helper");
    let operator = signed(&store, ALICE);
    run(&store, &operator, suspend(bob)).unwrap();
    for manager in [bob, bobs] {
        let handed = refused(&store, &operator, Op::SetManager { account, manager });
        assert_eq!(handed.code, code::WRONG_STATE);
    }
    assert_eq!(standing(&store, account), Some(Standing::Active));
    run(&store, &operator, resume(bob)).unwrap();
    let manager = bob;
    run(&store, &operator, Op::SetManager { account, manager }).unwrap();
}
