use super::*;

fn availability(chain: &MockChain, provider: &str) -> Availability {
    check(chain, provider, UsageCheck::Known)
}

fn check(chain: &MockChain, provider: &str, usage: UsageCheck) -> Availability {
    let query = Query::Availability {
        usage,
        provider: provider.into(),
    };
    let Reply::Availability(status) = chain.query(PROGRAM, &query).unwrap() else {
        panic!("expected provider availability");
    };
    status
}

fn window(name: &str, used: u64, reset: u64) -> UsageWindow {
    UsageWindow {
        name: name.into(),
        used,
        reset,
    }
}

fn report(chain: &MockChain, node: [u8; 32], name: &str, windows: Vec<UsageWindow>) {
    let read = Used {
        provider: "anthropic".into(),
        name: name.into(),
        reading: Reading::Windows(windows),
        at: chain.env(PROGRAM).time,
    };
    node_says(chain, node, &Op::Usage(vec![read])).unwrap();
}

#[test]
fn availability_distinguishes_missing_opening_and_refused_accounts() {
    let chain = chain();
    chain.at(3, 0);
    let status = || availability(&chain, "anthropic");
    assert_eq!(status(), Availability::Missing);
    add_as(&chain, OWNER_KEY, NODE, "a", BASE).unwrap();
    assert_eq!(status(), Availability::Waiting { after: 3 });
    let failed = State::Failed("could not open account".into());
    took(&chain, NODE, "anthropic", "a", failed).unwrap();
    assert_eq!(
        status(),
        Availability::Unavailable("could not open account".into())
    );
    say(&chain, OWNER_KEY, OTHER, "b");
    assert_eq!(status(), Availability::Available(1));
    assert_eq!(availability(&chain, "openai"), Availability::Missing);
}

#[test]
fn a_full_window_limits_before_any_call_but_the_soonest_account_still_routes() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    say(&chain, OWNER_KEY, OTHER, "b");
    chain.at(2, 10);
    let status = || availability(&chain, "anthropic");
    assert_eq!(status(), Availability::Available(2));
    let full = vec![
        window("five_hour", 1_000_000, 30),
        window("seven_day", 1_000_000, 90),
    ];
    report(&chain, OTHER, "a", full.clone());
    assert_eq!(status(), Availability::Available(2));
    report(&chain, NODE, "a", full);
    assert_eq!(status(), Availability::Available(1));
    let mixed = vec![
        window("five_hour", 1_000_000, 60),
        window("seven_day", 999_999, 100),
    ];
    report(&chain, OTHER, "b", mixed);
    assert_eq!(status(), Availability::Limited { until: Some(60) });
    assert_eq!(ready_count(&chain), Reply::Ready(1));
    assert_eq!(counts(&chain), [("a".into(), 0, 0), ("b".into(), 0, 0)]);
    ask(&chain, HARNESS, None);
    assert_eq!(pending(&chain, OTHER), [(1, "b".to_owned())]);
    chain.at(3, 60);
    assert_eq!(status(), Availability::Available(1));
    chain.at(4, 90);
    assert_eq!(status(), Availability::Available(2));
}

#[test]
fn an_unknown_reset_is_not_a_date_and_a_replacement_has_no_old_usage() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    let full = window("five_hour", 1_000_000, 0);
    report(&chain, NODE, "a", vec![full]);
    assert_eq!(
        availability(&chain, "anthropic"),
        Availability::Limited { until: None }
    );
    say(&chain, OWNER_KEY, NODE, "a");
    assert_eq!(usage_rows(&chain)[0].reading, None);
    assert_eq!(
        availability(&chain, "anthropic"),
        Availability::Available(1)
    );
}

#[test]
fn a_login_is_opened_before_its_first_usage_read_and_old_reads_do_not_limit_it() {
    let chain = chain();
    chain.at(2, 10);
    login(&chain);
    let status = || availability(&chain, "anthropic");
    assert_eq!(status(), Availability::NeedsUsage { after: 2 });
    assert_eq!(ready_count(&chain), Reply::Ready(1));
    report(&chain, NODE, "login", vec![window("five_hour", 10, 50)]);
    node_says(&chain, NODE, &Op::Usage(vec![used("login", 1_000_000)])).unwrap();
    assert_eq!(status(), Availability::Available(1));
    report(
        &chain,
        NODE,
        "login",
        vec![window("five_hour", 1_000_000, 50)],
    );
    assert_eq!(status(), Availability::Limited { until: Some(50) });
    ask(&chain, HARNESS, None);
    let response = Op::Answer {
        id: 1,
        answer: Answer::Output(answered_with(200)),
    };
    chain.at(3, 20);
    node_says(&chain, NODE, &response).unwrap();
    assert_eq!(status(), Availability::Available(1));
}

fn login(chain: &MockChain) {
    let add = Op::Add {
        node: NODE.to_vec(),
        name: "login".into(),
        base: BASE.into(),
        kind: Kind::Grant,
        sealed: b"sealed".to_vec(),
    };
    chain
        .submit(Origin::Signed(OWNER_KEY.to_vec()), PROGRAM, &add)
        .unwrap();
    took(chain, NODE, "anthropic", "login", State::Ready).unwrap();
}

fn unread(chain: &MockChain) {
    let last = Used {
        reading: Reading::Unread("reading refused".into()),
        at: chain.env(PROGRAM).time,
        ..used("login", 0)
    };
    node_says(chain, NODE, &Op::Usage(vec![last])).unwrap();
}

#[test]
fn each_login_needs_a_reading_but_does_not_hide_other_accounts() {
    let chain = chain();
    chain.at(2, 10);
    login(&chain);
    let status = || availability(&chain, "anthropic");
    unread(&chain);
    assert_eq!(
        status(),
        Availability::Unavailable("reading refused".into())
    );
    say(&chain, OWNER_KEY, OTHER, "second");
    assert_eq!(status(), Availability::Available(1));
    assert_eq!(ready_count(&chain), Reply::Ready(2));
    login(&chain);
    assert_eq!(status(), Availability::Available(1));
    report(&chain, NODE, "login", vec![window("five_hour", 1, 50)]);
    assert_eq!(status(), Availability::Available(2));
}

#[test]
fn only_a_new_measurement_replaces_a_full_window_and_never_a_refused_call() {
    let chain = chain();
    chain.at(2, 10);
    login(&chain);
    let status = || availability(&chain, "anthropic");
    let measure = |used| report(&chain, NODE, "login", vec![window("five_hour", used, 0)]);
    measure(1_000_000);
    chain.at(3, 20);
    unread(&chain);
    assert_eq!(status(), Availability::Limited { until: None });
    assert_eq!(
        check(&chain, "anthropic", UsageCheck::Refresh),
        Availability::NeedsUsage { after: 3 }
    );
    chain.at(4, 30);
    let again = || check(&chain, "anthropic", UsageCheck::After(3));
    assert_eq!(again(), Availability::NeedsUsage { after: 4 });
    measure(1);
    assert_eq!(again(), Availability::Available(1));
    ask(&chain, HARNESS, None);
    chain.at(5, 35);
    node_says(
        &chain,
        NODE,
        &Op::Limited {
            id: 1,
            until: Some(100),
        },
    )
    .unwrap();
    measure(1_000_000);
    assert_eq!(status(), Availability::Limited { until: None });
    chain.at(6, 40);
    measure(1);
    assert_eq!(status(), Availability::Limited { until: Some(100) });
}

#[test]
fn an_opus_limit_does_not_close_an_account_or_erase_an_account_limit() {
    let chain = chain();
    chain.at(2, 10);
    login(&chain);
    let status = || availability(&chain, "anthropic");
    let opus = || window("seven_day_opus", 1_000_000, 80);
    report(
        &chain,
        NODE,
        "login",
        vec![opus(), window("seven_day", 1, 90)],
    );
    assert_eq!(status(), Availability::Available(1));
    assert_eq!(held(&chain)[0].state, State::Ready);
    assert_eq!(accounts(&chain)[0].2, None);
    chain.at(3, 20);
    report(
        &chain,
        NODE,
        "login",
        vec![window("five_hour", 1_000_000, 50)],
    );
    chain.at(4, 30);
    report(&chain, NODE, "login", vec![opus()]);
    assert_eq!(status(), Availability::Limited { until: Some(50) });
}
