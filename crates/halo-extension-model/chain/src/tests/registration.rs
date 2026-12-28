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
    direct(&chain, OTHER, vec![used]);
    assert_eq!(submit(&chain, entries).unwrap(), [Registration::Kept]);
    assert_eq!(accounts(&chain), [("a".into(), OTHER.to_vec(), Some(30))]);
    assert!(waiting(&chain, NODE).is_empty());
    assert_eq!(held(&chain)[0].state, State::Ready);
}

fn one_account(chain: &MockChain) -> AccountStatus {
    let query = Query::Status {
        page: PageRequest::first(1),
    };
    let Reply::Status(page) = chain.query(PROGRAM, &query).unwrap() else {
        panic!("Status answers Status");
    };
    assert!(page.next.is_none());
    page.items.into_iter().next().unwrap()
}

#[test]
fn a_display_name_neither_replaces_a_login_nor_crosses_a_registration() {
    let chain = chain();
    let add = Op::Register {
        node: NODE.to_vec(),
        name: "stable".into(),
        base: BASE.into(),
        kind: Kind::Key,
        sealed: b"sealed".to_vec(),
        label: "Work".into(),
    };
    let owner = Origin::Signed(OWNER_KEY.to_vec());
    chain.submit(owner.clone(), PROGRAM, &add).unwrap();
    let initial = one_account(&chain);
    assert_eq!(initial.label.as_deref(), Some("Work"));
    assert!(initial.registration.is_some());
    assert!(chain.submit(owner.clone(), PROGRAM, &add).is_err());
    let rename = Op::Label {
        account: Registered {
            name: "stable".into(),
            provider: "anthropic".into(),
            number: initial.registration,
        },
        label: "Studio".into(),
    };
    let stranger = Origin::Signed(OTHER_KEY.to_vec());
    let refused = chain.submit(stranger, PROGRAM, &rename).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    assert!(refused.message.ends_with(" to send this op"), "{refused}");
    chain.submit(owner.clone(), PROGRAM, &rename).unwrap();
    let labelled = one_account(&chain);
    assert_eq!(labelled.label.as_deref(), Some("Studio"));
    assert_eq!(labelled.registration, initial.registration);
    assert_eq!(labelled.account, initial.account);
    assert_eq!(order(&chain), ["stable"]);
    add_as(&chain, OWNER_KEY, NODE, "stable", BASE).unwrap();
    let again = one_account(&chain);
    assert_ne!(again.registration, initial.registration);
    assert_eq!(again.label, labelled.label);
    let now = format!("which is {} now", again.registration.unwrap());
    let stranger = Origin::Signed(OTHER_KEY.to_vec());
    for sender in [owner.clone(), stranger] {
        let stale = chain.submit(sender, PROGRAM, &rename).unwrap_err();
        assert_eq!(stale.code, code::WRONG_STATE, "before whose it is");
        assert!(stale.message.contains(&now), "{stale}");
    }
    let as_it_stands = Op::Label {
        account: Registered {
            name: "stable".into(),
            provider: "anthropic".into(),
            number: None,
        },
        label: "Desk".into(),
    };
    chain.submit(owner, PROGRAM, &as_it_stands).unwrap();
    assert_eq!(one_account(&chain).label.as_deref(), Some("Desk"));
    remove_as(&chain, OWNER_KEY, "anthropic", "stable").unwrap();
    add_as(&chain, OWNER_KEY, NODE, "stable", BASE).unwrap();
    let another = one_account(&chain);
    assert_ne!(again.registration, another.registration);
    assert_eq!(another.label, None);
}

#[test]
fn a_late_node_report_does_not_ready_a_replacement_on_the_same_node() {
    let chain = chain();
    add_as(&chain, OWNER_KEY, NODE, "team", BASE).unwrap();
    let before = one_account(&chain);
    let id = Registered {
        provider: "anthropic".into(),
        name: "team".into(),
        number: before.registration,
    };
    add_as(&chain, OWNER_KEY, NODE, "team", BASE).unwrap();
    node_says(&chain, NODE, &Op::Checked(vec![(id, State::Ready)])).unwrap();
    assert_eq!(one_account(&chain).account.state, State::Waiting);
    took(&chain, NODE, "anthropic", "team", State::Ready).unwrap();
    assert_eq!(one_account(&chain).account.state, State::Ready);
}

#[allow(deprecated)]
#[test]
fn work_for_a_program_is_refused_whoever_hands_it_over_and_no_way_to_it_is_listed() {
    let chain = chain();
    let hand = Op::Hand {
        owner: account_of(&chain, OWNER_KEY),
        work: crate::handed::Work {
            prompt: "Name each test that depends on the time of day.".into(),
            model: "gemini-4-hydrogen-high".into(),
            code: None,
        },
        delivery: Delivery::Whole,
    };
    let sender = Origin::Signed(OWNER_KEY.to_vec());
    let by_a_person = chain.submit(sender.clone(), PROGRAM, &hand).unwrap_err();
    assert_eq!(by_a_person.code, code::INVALID_INPUT);
    chain.submit(sender, HARNESS, &Fake::Call(hand)).unwrap();
    assert!(answers(&chain, HARNESS)[0].is_err());
    let ways = Query::WaysHanded {
        languages: Vec::new(),
        page: PageRequest::every(),
    };
    let Reply::WaysHanded(listed) = chain.query(PROGRAM, &ways).unwrap() else {
        panic!("WaysHanded answers WaysHanded");
    };
    assert!(listed.items.is_empty());
}
