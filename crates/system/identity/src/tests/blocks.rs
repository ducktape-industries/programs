// Blocks: each account's own list, answered for any pairs a program asks of, taken back by whoever
// made it.

use super::*;

fn blocks(store: &MockHost, pairs: &[(u64, u64)]) -> Vec<bool> {
    let pairs = pairs.to_vec();
    match query(store, Query::Blocks { pairs }) {
        Reply::Blocks(held) => held,
        other => panic!("{other:?}"),
    }
}

fn blocked(store: &MockHost, by: u64) -> Vec<(u64, String)> {
    let page = PageRequest::first(20);
    match query(store, Query::Blocked { by, page }) {
        Reply::Blocked(page) => (page.items.into_iter())
            .map(|(account, card)| (account, card.name))
            .collect(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_account_blocks_another_until_it_takes_that_back() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let bob = create(&store, BOB, "Bob");
    let set = |account, blocked| Op::Block { account, blocked };

    run(&store, &signed(&store, ALICE), set(bob, true)).unwrap();
    run(&store, &signed(&store, ALICE), set(bob, true)).unwrap();
    assert_eq!(
        blocks(&store, &[(alice, bob), (bob, alice), (alice, 99)]),
        [true, false, false]
    );
    assert_eq!(blocked(&store, alice), [(bob, "Bob".to_owned())]);
    assert_eq!(blocked(&store, bob), []);

    let itself = refused(&store, &signed(&store, ALICE), set(alice, true));
    assert_eq!(itself.code, code::INVALID_INPUT);
    let nobody = refused(&store, &signed(&store, ALICE), set(99, true));
    assert_eq!(nobody.code, code::NOT_FOUND);

    run(&store, &signed(&store, ALICE), set(bob, false)).unwrap();
    assert_eq!(blocks(&store, &[(alice, bob)]), [false]);
    assert_eq!(blocked(&store, alice), []);
}
