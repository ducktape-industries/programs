//! Code on computers follows whose a key is and whom an agent answers, so an answer names the rows it was read
//! from and a change writes one of them.
use conformance::heard_to_change;

use super::*;

#[test]
fn whoever_follows_an_account_hears_it_change() {
    let store = memory();
    let hears = |query: Query, change: &dyn Fn()| {
        heard_to_change::<Identity>(&store, &root(), &query, change);
    };
    let of_alice = Query::OfKey { key: ALICE.into() };
    hears(of_alice, &|| {
        create(&store, ALICE, "Alice");
    });
    let Some(Principal::Account(alice)) = signed(&store, ALICE).sender else {
        panic!("Alice's key acts as her account");
    };
    let bot = create_agent(&store, ALICE, "Bot");
    let by_alice = |op: Op| {
        run(&store, &signed(&store, ALICE), op).unwrap();
    };
    let narrow = Op::SetOwnership {
        account: bot,
        ownership: Ownership::Owner,
    };
    hears(Query::Answers { account: bot }, &|| {
        by_alice(narrow.clone())
    });
    let acts_for_her = Query::ActsFor {
        account: bot,
        any_of: vec![alice],
    };
    let hand_over = Op::SetManager {
        account: bot,
        manager: create(&store, BOB, "Bob"),
    };
    hears(acts_for_her, &|| by_alice(hand_over.clone()));
}
