// Who answers the people of other networks: nobody named and every agent does, one named and it alone.
use super::foreign::issue;
use super::operators::seat_owners;
use super::*;

fn named(store: &MockHost) -> Option<u64> {
    match query(store, Query::GuestsAnsweredBy) {
        Reply::Number(agent) => agent,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_guest_is_heard_by_the_agent_named_for_guests_alone() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let (front, builder) = (
        create_agent(&store, ALICE, "Front"),
        create_agent(&store, ALICE, "Builder"),
    );
    let guest = issue(&store, 1, 7, "mina");
    assert_eq!(named(&store), None);
    assert!(hears(&store, builder, guest).unwrap(), "nobody is named");

    let vote = from_program(&store, &MockHost::role(abi::role::VALIDATORS));
    let by = |agent| Op::AnswerGuestsBy { agent };
    run(&store, &vote, by(Some(front))).unwrap();
    assert_eq!(named(&store), Some(front));
    assert!(hears(&store, front, guest).unwrap());
    assert!(!hears(&store, builder, guest).unwrap());
    assert!(
        hears(&store, builder, alice).unwrap(),
        "who is of this network"
    );
    let later = create_agent(&store, ALICE, "Later");
    assert!(!hears(&store, later, guest).unwrap(), "one made afterwards");

    let listed = Op::SetOwnership {
        account: builder,
        ownership: Ownership::Listed(vec![Party::Account(guest)]),
    };
    run(&store, &signed(&store, ALICE), listed).unwrap();
    assert!(hears(&store, builder, guest).unwrap(), "it is on its list");

    run(&store, &vote, by(None)).unwrap();
    assert_eq!(named(&store), None);
    assert!(hears(&store, later, guest).unwrap());
}

#[test]
fn an_agent_is_named_for_guests_by_who_owns_the_network() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let bob = create(&store, BOB, "Bob");
    let agent = create_agent(&store, ALICE, "Front");
    let by = |agent| Op::AnswerGuestsBy { agent: Some(agent) };
    seat_owners(&store, alice);

    let refused = run(&store, &signed(&store, BOB), by(agent)).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    let refused = run(&store, &signed(&store, ALICE), by(bob)).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT, "a person answers nobody");
    run(&store, &signed(&store, ALICE), by(agent)).unwrap();
    assert_eq!(named(&store), Some(agent));
}
