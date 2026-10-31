// Revoke by the validators' vote: a user's account or any program account stops for good and
// keeps its number and card; only the vote revokes a user, and one vote revokes a list.

use super::managers::writers;
use super::*;

#[test]
fn only_the_vote_revokes_a_user_and_its_number_and_name_stay() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let bob = create(&store, BOB, "Bob");
    let validators = MockHost::role(abi::role::VALIDATORS);
    account_of(&store, &validators);
    let vote = from_program(&store, &validators);
    let revoke = || Op::Revoke { account: bob };

    let bob_key = writers(&store, bob);
    assert!(bob_key.allows(&[Party::Account(bob)]));
    assert!(bob_key.allows(&[Party::Program(validators.clone())]));
    assert!(!bob_key.allows(&[Party::Account(alice)]));

    let by_itself = refused(&store, &signed(&store, BOB), revoke());
    assert_eq!(by_itself.code, code::UNAUTHORIZED);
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
    assert!(!get(&store, bob).revoked());

    run(&store, &vote, revoke()).unwrap();
    let gone = get(&store, bob);
    assert!(gone.revoked());
    assert!(gone.keys().is_empty());
    assert_eq!(gone.number, bob);
    assert_eq!(gone.card.name, "Bob");
    assert_eq!(gone.kind(), Kind::User);
    assert_eq!(
        query(&store, Query::OfKey { key: BOB.to_vec() }),
        Reply::Number(None)
    );
    assert!(!get(&store, alice).revoked());

    assert_eq!(refused(&store, &vote, revoke()).code, code::WRONG_STATE);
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
