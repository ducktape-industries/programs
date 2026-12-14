//! Batch registration keeps each permitted success in input order, without replacing an existing login.
use super::*;

fn login(name: &str, base: &str) -> Addition {
    Addition {
        name: name.into(),
        base: base.into(),
        kind: Kind::Key,
        sealed: name.as_bytes().to_vec(),
        allow_failure: true,
    }
}

fn submit(chain: &MockChain, accounts: Vec<Addition>) -> Result<Vec<Registration>, Error> {
    let op = Op::AddMany {
        node: NODE.to_vec(),
        accounts,
    };
    let result = chain.submit(Origin::Signed(OWNER_KEY.to_vec()), PROGRAM, &op)?;
    Ok(abi::decode(&result).unwrap())
}

#[test]
fn one_failed_entry_neither_undoes_the_previous_one_nor_skips_the_next() {
    use Registration::*;
    let chain = chain();
    say(&chain, OTHER_KEY, OTHER, "taken");
    let entries = vec![
        login("z", BASE),
        login("taken", BASE),
        login("a", BASE),
        login("bad", "https://other.example"),
        login("z", "https://api.openai.com"),
        Addition {
            sealed: vec![],
            ..login("empty", BASE)
        },
        login("a", BASE),
    ];
    let results = submit(&chain, entries.clone()).unwrap();
    let [
        Added,
        Rejected(occupied),
        Added,
        Rejected(invalid),
        Added,
        Rejected(empty),
        Kept,
    ] = results.as_slice()
    else {
        panic!("unexpected registration results {results:?}");
    };
    assert!(occupied.contains("taken"));
    assert!(invalid.contains("provider"));
    assert!(empty.contains("sealed"));
    assert_eq!(order(&chain), ["taken", "z", "a"]);
    assert_eq!(on(&chain, OTHER), ["taken"]);
    let before = held(&chain);
    let results = submit(&chain, entries).unwrap();
    assert!(matches!(
        results.as_slice(),
        [
            Kept,
            Rejected(_),
            Kept,
            Rejected(_),
            Kept,
            Rejected(_),
            Kept
        ]
    ));
    assert_eq!(held(&chain), before);
}

#[test]
fn required_failure_refuses_the_frame_including_prior_successes() {
    let chain = chain();
    let mut required = login("bad", "https://other.example");
    required.allow_failure = false;
    let result = submit(&chain, vec![login("a", BASE), required]);
    assert_eq!(result.unwrap_err().code, code::INVALID_INPUT);
    assert!(held(&chain).is_empty());
    assert!(waiting(&chain, NODE).is_empty());
    assert!(order(&chain).is_empty());
}

#[test]
fn a_resumed_batch_does_not_move_a_replacement_or_clear_its_limit() {
    let chain = chain();
    let entries = vec![login("a", BASE)];
    submit(&chain, entries.clone()).unwrap();
    say(&chain, OWNER_KEY, OTHER, "a");
    chain.at(2, 10);
    let reading = Reading::Windows(vec![UsageWindow {
        name: "five_hour".into(),
        used: 1_000_000,
        reset: 30,
    }]);
    let used = Used {
        provider: "anthropic".into(),
        name: "a".into(),
        reading,
        at: 10,
    };
    node_says(&chain, OTHER, &Op::Usage(vec![used])).unwrap();
    assert_eq!(submit(&chain, entries).unwrap(), [Registration::Kept]);
    assert_eq!(accounts(&chain), [("a".into(), OTHER.to_vec(), Some(30))]);
    assert!(waiting(&chain, NODE).is_empty());
    assert_eq!(held(&chain)[0].state, State::Ready);
}
