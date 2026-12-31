use program::{Error, MockChain, Origin, code};

use crate::{NAME_AT_MOST, Op, PROGRAM, PageRequest, Query, Reply, Tally, Thing};

const ADA: u64 = 1;
const BO: u64 = 2;

fn key_of(account: u64) -> Vec<u8> {
    vec![account as u8; 32]
}

fn chain() -> MockChain {
    let mut chain = MockChain::default();
    chain.seat::<Tally>(PROGRAM);
    chain.hold(key_of(ADA), ADA);
    chain.hold(key_of(BO), BO);
    chain
}

fn submit(chain: &MockChain, account: u64, op: Op) -> Result<Vec<u8>, Error> {
    chain.submit(Origin::Signed(key_of(account)), PROGRAM, &op)
}

fn add(chain: &MockChain, account: u64, name: &str) -> Result<Vec<u8>, Error> {
    let (name, note) = (name.to_owned(), String::new());
    submit(chain, account, Op::Add { name, note })
}

fn count(chain: &MockChain, account: u64, id: u64, by: u64) -> Result<Vec<u8>, Error> {
    submit(chain, account, Op::Count { id, by })
}

fn thing(chain: &MockChain, id: u64) -> Option<Thing> {
    match chain.query::<Query, Reply>(PROGRAM, &Query::Thing { id }) {
        Ok(Reply::Thing(thing)) => thing,
        other => panic!("{other:?}"),
    }
}

fn names(chain: &MockChain) -> Vec<String> {
    let page = PageRequest::first(10);
    match chain.query::<Query, Reply>(PROGRAM, &Query::Things { page }) {
        Ok(Reply::Things(page)) => page.items.into_iter().map(|thing| thing.name).collect(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_thing_is_added_and_anyone_counts_it() {
    let chain = chain();
    assert_eq!(
        add(&chain, ADA, " Cups of coffee ").unwrap(),
        program::abi::encode(&1u64)
    );
    add(&chain, BO, "Books read").unwrap();
    assert_eq!(names(&chain), ["Cups of coffee", "Books read"]);
    count(&chain, ADA, 1, 2).unwrap();
    assert_eq!(
        count(&chain, BO, 1, 3).unwrap(),
        program::abi::encode(&5u64)
    );
    let coffee = thing(&chain, 1).unwrap();
    assert_eq!((coffee.count, coffee.by), (5, ADA));
}

#[test]
fn a_change_keeps_the_count_and_a_removed_id_is_not_given_again() {
    let chain = chain();
    add(&chain, ADA, "Coffee").unwrap();
    count(&chain, ADA, 1, 4).unwrap();
    let (name, note) = ("Cups of coffee".to_owned(), "Both machines".to_owned());
    submit(&chain, BO, Op::Change { id: 1, name, note }).unwrap();
    let changed = thing(&chain, 1).unwrap();
    assert_eq!(
        (changed.name.as_str(), changed.count),
        ("Cups of coffee", 4)
    );
    submit(&chain, BO, Op::Remove { id: 1 }).unwrap();
    assert_eq!(thing(&chain, 1), None);
    assert_eq!(
        add(&chain, ADA, "Tea").unwrap(),
        program::abi::encode(&2u64)
    );
}

#[test]
fn what_cannot_be_kept_is_refused_and_changes_nothing() {
    let chain = chain();
    let refused = |answer: Result<Vec<u8>, Error>| answer.unwrap_err().code;
    assert_eq!(refused(add(&chain, ADA, "  ")), code::INVALID_INPUT);
    let long = "a".repeat(NAME_AT_MOST + 1);
    assert_eq!(refused(add(&chain, ADA, &long)), code::INVALID_INPUT);
    assert_eq!(refused(count(&chain, ADA, 1, 1)), code::NOT_FOUND);
    add(&chain, ADA, "Coffee").unwrap();
    count(&chain, ADA, 1, u64::MAX).unwrap();
    assert_eq!(refused(count(&chain, BO, 1, 1)), code::INVALID_INPUT);
    assert_eq!(thing(&chain, 1).unwrap().count, u64::MAX);
}

#[test]
fn a_key_that_holds_no_account_adds_nothing() {
    let chain = chain();
    let (name, note) = ("Coffee".to_owned(), String::new());
    let refused = chain
        .submit(
            Origin::Signed(vec![9; 32]),
            PROGRAM,
            &Op::Add { name, note },
        )
        .unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    assert!(names(&chain).is_empty());
}

#[test]
fn bytes_that_are_no_op_of_tally_are_refused() {
    let refused = chain()
        .submit_raw(Origin::Signed(key_of(ADA)), PROGRAM, [70])
        .unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
}

#[test]
fn op_variants_only_append() {
    let ops = describe::variants::<Op>();
    assert_eq!(ops, ["Add", "Count", "Change", "Remove"]);
}
