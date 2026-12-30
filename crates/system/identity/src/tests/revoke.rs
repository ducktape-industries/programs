// Revoke: a user stops its own account, the validators' vote stops any account, one vote revokes
// a list; a revoked account keeps its number and name and nothing else it showed.

use super::managers::may_change;
use super::*;

#[test]
fn a_user_revokes_itself_and_keeps_only_its_number_and_name() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let bob = create(&store, BOB, "Bob");
    let validators = MockHost::role(abi::role::VALIDATORS);
    account_of(&store, &validators);
    let vote = from_program(&store, &validators);
    let revoke = || Op::Revoke { account: bob };

    assert!(may_change(&store, bob, Party::Account(bob)));
    let by_the_vote = Party::Program(validators.clone());
    assert!(may_change(&store, bob, by_the_vote));
    assert!(!may_change(&store, bob, Party::Account(alice)));

    let by_another = refused(&store, &signed(&store, ALICE), revoke());
    assert_eq!(by_another.code, code::UNAUTHORIZED);
    let rename_by_vote = Op::SetName {
        account: bob,
        name: "Bobby".into(),
    };
    assert_eq!(
        refused(&store, &vote, rename_by_vote).code,
        code::UNAUTHORIZED,
        "the vote revokes a user, it does not edit one"
    );
    let face = super::foreign::picture(&store, b"bob at the pond");
    run(
        &store,
        &signed(&store, BOB),
        Op::SetProfile {
            account: bob,
            avatar: Some(face),
            bio: Some("Bob's bio".into()),
        },
    )
    .unwrap();
    assert_eq!(super::foreign::picture_on_line(&store, bob), Some(face));
    run(
        &store,
        &signed(&store, BOB),
        Op::SetStatus {
            account: bob,
            text: Some("away".into()),
        },
    )
    .unwrap();
    assert!(!get(&store, bob).revoked());

    run(&store, &signed(&store, BOB), revoke()).unwrap();
    let gone = get(&store, bob);
    assert!(gone.revoked());
    assert!(gone.keys().is_empty());
    assert_eq!(gone.number, bob);
    assert_eq!(gone.card.name, "Bob");
    assert_eq!(gone.card.bio, None);
    assert_eq!(gone.card.avatar, None);
    assert_eq!(super::foreign::picture_on_line(&store, bob), None);
    assert_eq!(
        query(&store, Query::Status { account: bob }),
        Reply::Status(None)
    );
    assert_eq!(gone.kind(), Kind::User);
    assert_eq!(
        query(&store, Query::OfKey { key: BOB.to_vec() }),
        Reply::Number(None)
    );
    assert!(!get(&store, alice).revoked());

    run(&store, &vote, revoke()).unwrap();
    assert_eq!(get(&store, bob), gone, "revoked already, it stays as it is");
    let agent = create_agent(&store, ALICE, "Scout");
    let to_the_revoked = Op::SetManager {
        account: agent,
        manager: bob,
    };
    assert_eq!(
        refused(&store, &signed(&store, ALICE), to_the_revoked).code,
        code::WRONG_STATE,
        "a revoked user manages nothing"
    );
    let key_back = consented_by(BOB, bob, SPARE, 0);
    assert_eq!(
        refused(&store, &signed(&store, SPARE), key_back).code,
        code::WRONG_STATE,
        "no key joins a revoked user"
    );

    run(&store, &vote, Op::Revoke { account: alice }).unwrap();
    assert!(get(&store, alice).revoked(), "the vote revokes a user");
}

#[test]
fn the_vote_resumes_and_hands_on_an_account_whose_manager_is_revoked() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let bob = create(&store, BOB, "Bob");
    let validators = MockHost::role(abi::role::VALIDATORS);
    account_of(&store, &validators);
    let vote = from_program(&store, &validators);
    let agent = create_agent(&store, ALICE, "Scout");
    let suspend = || Op::Suspend { account: agent };
    let resume = || Op::Resume { account: agent };
    let to_bob = || Op::SetManager {
        account: agent,
        manager: bob,
    };
    run(&store, &signed(&store, ALICE), suspend()).unwrap();
    assert_eq!(
        refused(&store, &vote, resume()).code,
        code::UNAUTHORIZED,
        "a manager that acts rules its own agent"
    );

    run(&store, &vote, Op::Revoke { account: alice }).unwrap();
    for by_bob in [resume(), to_bob()] {
        let refusal = refused(&store, &signed(&store, BOB), by_bob);
        assert_eq!(refusal.code, code::UNAUTHORIZED);
    }
    let by_the_vote = Party::Program(validators.clone());
    assert!(may_change(&store, agent, by_the_vote));
    assert!(!may_change(&store, agent, Party::Account(alice)));
    run(&store, &vote, resume()).unwrap();
    run(&store, &vote, to_bob()).unwrap();

    run(&store, &signed(&store, BOB), suspend()).unwrap();
    assert_eq!(refused(&store, &vote, resume()).code, code::UNAUTHORIZED);
    run(&store, &signed(&store, BOB), resume()).unwrap();
}

#[test]
fn one_vote_revokes_users_and_agents_all_or_none() {
    let store = memory();
    create(&store, ALICE, "Alice");
    let bob = create(&store, BOB, "Bob");
    let validators = MockHost::role(abi::role::VALIDATORS);
    account_of(&store, &validators);
    let forge = account_of(&store, "forge");
    let vote = from_program(&store, &validators);
    let agent = create_agent(&store, ALICE, "Scout");
    add_agent_key(&store, ALICE, agent, BOT).unwrap();
    let itself = create_agent(&store, ALICE, "Rotor");
    run(
        &store,
        &signed(&store, ALICE),
        Op::SetManager {
            account: itself,
            manager: itself,
        },
    )
    .unwrap();
    store.take_emissions();

    let with_a_program_account = Op::RevokeMany {
        accounts: vec![bob, agent, forge],
    };
    assert_eq!(
        refused(&store, &vote, with_a_program_account).code,
        code::WRONG_STATE
    );
    let by_a_manager = Op::RevokeMany {
        accounts: vec![agent, bob],
    };
    assert_eq!(
        refused(&store, &signed(&store, ALICE), by_a_manager).code,
        code::UNAUTHORIZED,
        "a manager revokes its agent, not a user"
    );
    assert!(!get(&store, bob).revoked());
    assert!(!get(&store, agent).revoked());

    let listed = Op::RevokeMany {
        accounts: vec![agent, bob, itself, bob],
    };
    assert_eq!(
        needs(&store, &listed),
        [agent, bob, itself, bob].map(|number| ::program::Need::write(crate::account_key(number)))
    );
    run(&store, &vote, listed).unwrap();
    for number in [bob, agent, itself] {
        assert!(get(&store, number).revoked(), "{number}");
    }
    assert_eq!(
        query(&store, Query::OfKey { key: BOT.to_vec() }),
        Reply::Number(None)
    );
}

pub(super) fn acting(store: &MockHost, account: u64, key: &[u8]) -> Acting {
    let asked = Query::Acts {
        account,
        key: key.to_vec(),
    };
    match query(store, asked) {
        Reply::Acts(acting) => acting,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_key_that_stopped_acting_says_until_which_height_it_did() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let agent = create_agent(&store, ALICE, "Scout");
    add_agent_key(&store, ALICE, agent, BOT).unwrap();
    add_agent_key(&store, ALICE, agent, SPARE).unwrap();
    assert_eq!(acting(&store, agent, BOT), Acting::Now);
    assert_eq!(acting(&store, alice, BOT), Acting::Never);
    let alice_at = |height| Env {
        height,
        ..signed(&store, ALICE)
    };
    let remove = Op::RemoveKey {
        account: agent,
        key: SPARE.to_vec(),
    };
    run(&store, &alice_at(7), remove).unwrap();
    assert_eq!(acting(&store, agent, SPARE), Acting::Until(7));
    run(&store, &alice_at(8), Op::Suspend { account: agent }).unwrap();
    assert_eq!(acting(&store, agent, BOT), Acting::Until(8));
    run(&store, &alice_at(9), Op::Resume { account: agent }).unwrap();
    assert_eq!(acting(&store, agent, BOT), Acting::Now);
    run(&store, &alice_at(10), Op::Suspend { account: agent }).unwrap();
    run(&store, &alice_at(11), Op::Revoke { account: agent }).unwrap();
    assert_eq!(acting(&store, agent, BOT), Acting::Until(10));
}
