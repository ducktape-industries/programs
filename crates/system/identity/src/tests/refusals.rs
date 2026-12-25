//! Whom a refusal sends an account to that may not change another.
use super::*;

fn by(store: &MockHost, key: &[u8]) -> Env {
    Env {
        roles: MockHost::roles_with(abi::role::APPROVALS, "o/approvals"),
        ..signed(store, key)
    }
}

fn status(account: u64) -> Op {
    Op::SetStatus {
        account,
        text: Some("away".into()),
    }
}

#[test]
fn whoever_may_not_change_an_account_is_told_who_may_and_where_to_ask() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let bob = create(&store, BOB, "Bob");
    let agent = create_agent(&store, ALICE, "Scout");
    let ask_alice = format!("Ask Alice (account {alice}) through o/approvals to sign this op");
    let bobs = by(&store, BOB);
    let hand_over = Op::SetManager {
        account: agent,
        manager: bob,
    };
    let remove_her_key = Op::RemoveKey {
        account: alice,
        key: ALICE.to_vec(),
    };
    let manager = format!("changed by its manager, account {alice}, or by itself");
    let managed = format!(
        "Bob (account {bob}) does not manage Scout (account {agent}): account {alice} does"
    );
    for (op, why) in [
        (status(alice), "is changed by itself alone"),
        (status(agent), manager.as_str()),
        (hand_over, managed.as_str()),
        (remove_her_key, "one of its keys"),
    ] {
        let said = refused(&store, &bobs, op);
        assert_eq!(said.code, code::UNAUTHORIZED);
        assert!(said.message.contains(why), "{said:?}");
        assert!(said.message.ends_with(&ask_alice), "{said:?}");
    }
}

#[test]
fn an_agent_that_hands_on_itself_for_another_reads_its_own_name() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let bob = create(&store, BOB, "Bob");
    let agent = create_agent(&store, ALICE, "Scout");
    add_agent_key(&store, ALICE, agent, BOT).unwrap();
    let hand_over = Op::SetManager {
        account: agent,
        manager: bob,
    };
    let said = refused(&store, &by(&store, BOT), hand_over).message;
    let why = format!("Scout (account {agent}) does not manage itself: account {alice} does");
    assert!(said.starts_with(&why), "{said}");
}

#[test]
fn an_account_or_a_program_that_is_not_here_is_told_how_to_find_one() {
    let store = memory();
    create(&store, ALICE, "Alice");
    let agent = create_agent(&store, ALICE, "Scout");
    let alices = by(&store, ALICE);
    let block = Op::Block {
        account: 99,
        blocked: true,
    };
    for op in [status(99), block] {
        let said = refused(&store, &alices, op);
        assert_eq!(said.code, code::NOT_FOUND);
        assert!(said.message.contains("no account 99"), "{said:?}");
        assert!(said.message.contains("Named"), "{said:?}");
    }
    let script = Op::SetScript {
        account: agent,
        script: Some(Script {
            calls: "harness".into(),
            config: "/home/scout/scout.md".into(),
        }),
    };
    let said = refused(&store, &alices, script);
    assert_eq!(said.code, code::NOT_FOUND);
    assert!(said.message.contains("whole id"), "{said:?}");
}

#[test]
fn an_account_nobody_can_sign_for_sends_no_one_to_ask_it() {
    const LIBRARY: &str = "tidepool/library";
    let store = memory();
    create(&store, ALICE, "Alice");
    let keeper = account_of(&store, LIBRARY);
    let shelf = Op::ResourceAccount {
        kind: "shelf".into(),
        id: "7".into(),
        name: "Tidepool Shelf".into(),
    };
    let shelf: u64 = run(&store, &from_program(&store, LIBRARY), shelf).unwrap();
    let away = super::foreign::issue(&store, 1, 18, "eddy");
    let alices = by(&store, ALICE);
    for (account, why) in [
        (shelf, "it is the program tidepool/library's own"),
        (keeper, "it is the program tidepool/library's own"),
        (away, "it is an account of another network"),
    ] {
        let said = refused(&store, &alices, status(account));
        assert_eq!(said.code, code::UNAUTHORIZED);
        assert!(said.message.ends_with(why), "{said:?}");
        assert!(!said.message.contains("Ask "), "{said:?}");
    }
}
