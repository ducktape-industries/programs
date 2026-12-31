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

pub(super) fn window(name: &str, used: u64, reset: u64) -> UsageWindow {
    UsageWindow {
        name: name.into(),
        used,
        reset,
    }
}

pub(super) fn report(chain: &MockChain, node: [u8; 32], name: &str, windows: Vec<UsageWindow>) {
    let read = Used {
        provider: "anthropic".into(),
        name: name.into(),
        reading: Reading::Windows(windows),
        at: chain.env(PROGRAM).time,
    };
    direct(chain, node, vec![read]);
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
fn accounts_sharing_a_node_and_its_other_slots_ask_halo_no_more() {
    let chain = chain();
    let asked_of_halo = || {
        let work = || chain.host(halo::PROGRAM).borrow().work;
        let before = work();
        availability(&chain, "anthropic");
        let after = work();
        (after.gets - before.gets, after.scanned - before.scanned)
    };
    say(&chain, OWNER_KEY, NODE, "a");
    let one = asked_of_halo();
    say(&chain, OWNER_KEY, NODE, "b");
    say(&chain, OWNER_KEY, NODE, "c");
    assert_eq!(asked_of_halo(), one);
    program_serves(&chain, "valset", &NODE, &[]);
    assert_eq!(asked_of_halo(), one);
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
    assert_eq!(status(), Availability::Available(1));
    report(
        &chain,
        NODE,
        "login",
        vec![window("five_hour", 1_000_000, 50)],
    );
    assert_eq!(status(), Availability::Limited { until: Some(50) });
    ask(&chain, HARNESS, None);
    let response = on_attempt(
        &chain,
        1,
        Report::Answer(Answer::Output(answered_with(200)), evidence(Use::Completed)),
    );
    chain.at(3, 20);
    node_says(&chain, NODE, &response).unwrap();
    assert_eq!(status(), Availability::Available(1));
}

pub(super) fn login(chain: &MockChain) {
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
    direct(chain, NODE, vec![last]);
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
fn a_new_measurement_with_room_ends_a_full_window_and_a_refusal_before_it() {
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
    node_says(&chain, NODE, &denied(&chain, 1, Some(100))).unwrap();
    measure(1_000_000);
    assert_eq!(status(), Availability::Limited { until: None });
    chain.at(6, 40);
    unread(&chain);
    assert_eq!(status(), Availability::Limited { until: None });
    measure(1);
    assert_eq!(status(), Availability::Available(1));
}

fn limited_by(item: &str, until: u64, outcome: Use, windows: Vec<UsageWindow>) -> Report {
    Report::LimitedBy {
        until: Some(until),
        limit: Limit {
            item: Some(item.into()),
            said: "limited".into(),
        },
        evidence: Evidence {
            outcome,
            windows,
            at: 10,
        },
    }
}

fn refused_of(calls: u64, refusal: Report) -> MockChain {
    let chain = chain();
    login(&chain);
    say(&chain, OWNER_KEY, OTHER, "second");
    let nearly_full = window("seven_day", 900_000, 100_000);
    report(&chain, NODE, "login", vec![nearly_full]);
    for _ in 0..calls {
        ask(&chain, HARNESS, None);
    }
    chain.at(2, 10);
    node_says(&chain, NODE, &on_attempt(&chain, 1, refusal)).unwrap();
    assert_eq!(status_row(&chain).refusal_until, Some(100_000));
    chain
}

#[test]
fn an_account_whose_provider_gives_its_window_back_takes_calls_again_in_its_turn() {
    let full = || window("seven_day", 1_000_000, 100_000);
    let refusal = limited_by("seven_day", 100_000, Use::None, vec![full()]);
    let chain = refused_of(1, refusal);
    chain.at(3, 20);
    unread(&chain);
    assert_eq!(status_row(&chain).refusal_until, Some(100_000));
    report(&chain, NODE, "login", vec![full()]);
    assert_eq!(status_row(&chain).refusal_until, Some(100_000));
    let given_back = window("seven_day", 0, 100_000);
    report(&chain, NODE, "login", vec![given_back]);
    let row = status_row(&chain);
    assert_eq!((row.refusal_until, row.restricted_until), (None, None));
    ask(&chain, HARNESS, None);
    assert_eq!(
        pending(&chain, OTHER),
        [(1, "second".to_owned()), (2, "second".to_owned())],
        "the account that took over keeps the calls"
    );
    chain.at(4, 30);
    node_says(&chain, OTHER, &denied(&chain, 2, Some(100_000))).unwrap();
    assert_eq!(pending(&chain, NODE), [(2, "login".to_owned())]);
}

#[test]
fn a_reading_does_not_end_a_refusal_it_cannot_speak_for() {
    let room = || window("seven_day", 10, 100_000);
    let full = || window("seven_day", 1_000_000, 100_000);
    let of_one_model = || window("unified/opus", 1_000_000, 100_000);
    let both = vec![full(), of_one_model()];
    let unread_window = limited_by("unified/opus", 100_000, Use::None, both);
    let mixed = vec![room(), of_one_model()];
    let unclear = limited_by("seven_day", 100_000, Use::LimitUnclear, mixed);
    for refusal in [unread_window, unclear] {
        let chain = refused_of(1, refusal);
        chain.at(3, 20);
        report(&chain, NODE, "login", vec![room()]);
        assert_eq!(status_row(&chain).refusal_until, Some(100_000));
    }
}

#[test]
fn an_unclear_limit_that_does_not_stand_leaves_the_standing_refusal_to_a_reading() {
    let full = window("seven_day", 1_000_000, 100_000);
    let of_one_model = window("unified/opus", 1_000_000, 50_000);
    let delivered = Report::Answer(
        Answer::Output(answered_with(429)),
        evidence(Use::LimitUnclear),
    );
    let ending_sooner = limited_by("opus", 50_000, Use::LimitUnclear, vec![of_one_model]);
    for unclear in [delivered, ending_sooner] {
        let refusal = limited_by("seven_day", 100_000, Use::None, vec![full.clone()]);
        let chain = refused_of(2, refusal);
        node_says(&chain, NODE, &on_attempt(&chain, 2, unclear)).unwrap();
        assert_eq!(status_row(&chain).refusal_until, Some(100_000));
        chain.at(3, 20);
        report(&chain, NODE, "login", vec![window("seven_day", 0, 100_000)]);
        assert_eq!(status_row(&chain).refusal_until, None);
    }
}

#[test]
fn a_reading_begun_before_a_refusal_does_not_end_it() {
    let chain = chain();
    login(&chain);
    let begun = checked_at(&chain);
    ask(&chain, HARNESS, None);
    chain.at(2, 10);
    node_says(&chain, NODE, &denied(&chain, 1, Some(100_000))).unwrap();
    let late = Op::Measured(vec![Measurement {
        account: begun.account,
        since: begun.since,
        at: 5,
        reading: Reading::Windows(vec![window("seven_day", 10, 100_000)]),
    }]);
    node_says(&chain, NODE, &late).unwrap();
    assert_eq!(status_row(&chain).refusal_until, Some(100_000));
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
    report(
        &chain,
        NODE,
        "login",
        vec![opus(), window("five_hour", 1_000_000, 50)],
    );
    assert_eq!(status(), Availability::Limited { until: Some(50) });
}

pub(super) fn status_row(chain: &MockChain) -> AccountStatus {
    let query = Query::Status {
        page: PageRequest::first(1),
    };
    let Reply::Status(page) = chain.query(PROGRAM, &query).unwrap() else {
        panic!()
    };
    page.items.into_iter().next().unwrap()
}

fn checked_at(chain: &MockChain) -> Check {
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    let key = (
        NODE.to_vec(),
        ("anthropic".to_string(), "login".to_string()),
    );
    CHECKS.get(&ctx, &key).unwrap().unwrap()
}

fn turn(chain: &MockChain, id: u64, outcome: Use, windows: Vec<UsageWindow>) {
    let evidence = Evidence {
        outcome,
        windows,
        at: chain.env(PROGRAM).time,
    };
    let answer = Report::Answer(Answer::Output(answered_with(200)), evidence);
    node_says(chain, NODE, &on_attempt(chain, id, answer)).unwrap();
}

#[test]
fn neither_a_local_answer_nor_a_transport_success_lifts_a_limit() {
    let chain = chain();
    login(&chain);
    report(
        &chain,
        NODE,
        "login",
        vec![window("five_hour", 1_000_000, 90)],
    );
    ask(&chain, HARNESS, None);
    chain.at(2, 0);
    turn(&chain, 1, Use::None, vec![]);
    let row = status_row(&chain);
    assert_eq!(row.restricted_until, Some(90));
    assert!(!row.checking);
    ask_delivered(&chain, HARNESS, None, streamed());
    let end = Report::End {
        events: 0,
        end: End::Complete(answered_with(200)),
        evidence: evidence(Use::Unconfirmed),
    };
    chain.at(3, 0);
    node_says(&chain, NODE, &on_attempt(&chain, 2, end)).unwrap();
    let row = status_row(&chain);
    assert!(row.checking);
    assert_eq!(row.answered, 0);
    assert_eq!(row.restricted_until, Some(90));
    assert_eq!(row.observations.since(1), SinceReading::Uncertain);
    chain.at(10, 90);
    let after = status_row(&chain);
    assert_eq!(after.restricted_until, None);
    assert_eq!(after.observations, row.observations);
}

#[test]
fn initial_and_concurrent_checks_coalesce_and_a_replacement_rejects_old_readings() {
    let chain = chain();
    login(&chain);
    let first = checked_at(&chain);
    assert!(status_row(&chain).checking);
    for id in [1, 2] {
        ask(&chain, HARNESS, None);
        chain.at(id + 1, 0);
        turn(&chain, id, Use::Completed, vec![]);
    }
    assert_eq!(checked_at(&chain), first);
    let measured = |check: Check| {
        Op::Measured(vec![Measurement {
            account: check.account,
            since: check.since,
            reading: Reading::Windows(vec![window("five_hour", 100, 1000)]),
            at: 9,
        }])
    };
    node_says(&chain, NODE, &measured(first.clone())).unwrap();
    let again = checked_at(&chain);
    assert!(again.since > first.since);
    node_says(&chain, NODE, &measured(first)).unwrap();
    assert_eq!(checked_at(&chain), again);
    node_says(&chain, NODE, &measured(again.clone())).unwrap();
    let row = status_row(&chain);
    assert!(!row.checking);
    assert!(!row.observations.periods[0].disputed);
    assert_eq!(row.observations.successful_uses, 2);
    login(&chain);
    let fresh = checked_at(&chain);
    node_says(&chain, NODE, &measured(again)).unwrap();
    let row = status_row(&chain);
    assert_eq!(checked_at(&chain), fresh);
    assert!(row.last_check.is_none());
    assert_eq!(row.observations.successful_uses, 0);
}

#[test]
fn overlapping_completion_does_not_erase_a_new_limit_and_a_new_full_window_survives_success() {
    let chain = chain();
    login(&chain);
    let full = window("five_hour", 1_000_000, 100);
    report(&chain, NODE, "login", vec![window("five_hour", 20, 100)]);
    ask(&chain, HARNESS, None);
    ask(&chain, HARNESS, None);
    chain.at(2, 0);
    node_says(&chain, NODE, &denied(&chain, 2, Some(80))).unwrap();
    turn(&chain, 1, Use::Completed, vec![full.clone()]);
    let row = status_row(&chain);
    assert_eq!(row.refusal_until, Some(80));
    assert_eq!(row.restricted_until, Some(100));
    ask(&chain, HARNESS, None);
    chain.at(3, 0);
    turn(
        &chain,
        3,
        Use::Completed,
        vec![window("seven_day", 1_000_000, 180)],
    );
    let row = status_row(&chain);
    assert_eq!(row.refusal_until, None);
    assert_eq!(row.restricted_until, Some(180));
    assert_eq!(row.observations.periods[0].window, full);
    assert!(!row.observations.periods[0].restricts);
    assert_eq!(
        row.observations.periods[1].source,
        OriginOfReading::ProviderReply
    );
    assert_eq!(
        usage_rows(&chain)[0].reading,
        Some(Reading::Windows(vec![window("five_hour", 20, 100)]))
    );
}

/// A login an earlier build knew to be full until then, with the last it had read of it.
fn full_before_readings_were_kept(until: u64, reading: Reading) -> MockChain {
    let chain = chain();
    login(&chain);
    let key = ("anthropic".into(), "login".into());
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let window = Window {
        full_until: Some(until),
        ..Window::default()
    };
    WINDOWS.put(&ctx, &key, &window);
    USAGE.put(&ctx, &key, &LastRead { reading, at: 0 });
    chain
}

#[test]
fn an_inherited_limit_that_named_no_end_is_over_as_a_reading_shows_room() {
    let chain = full_before_readings_were_kept(u64::MAX, Reading::Unread("missing".into()));
    unread(&chain);
    assert_eq!(status_row(&chain).restricted_until, Some(u64::MAX));
    report(&chain, NODE, "login", vec![window("five_hour", 1, 50)]);
    assert_eq!(status_row(&chain).restricted_until, None);
}

#[test]
fn inherited_exhaustion_outlives_a_missing_reading_and_each_window_that_ends_sooner() {
    for last in [
        Reading::Unread("missing".into()),
        Reading::Windows(vec![window("seven_day_opus", 1, 5)]),
    ] {
        let chain = full_before_readings_were_kept(100, last);
        let initial = status_row(&chain);
        assert_eq!(initial.observations.inherited_full_until, Some(100));
        assert_eq!(initial.restricted_until, Some(100));
        unread(&chain);
        assert_eq!(status_row(&chain).restricted_until, Some(100));
        report(&chain, NODE, "login", vec![window("five_hour", 1, 50)]);
        assert_eq!(status_row(&chain).restricted_until, Some(100));
        report(
            &chain,
            NODE,
            "login",
            vec![
                window("five_hour", 1, 50),
                window("seven_day", 1_000_000, 120),
            ],
        );
        let resolved = status_row(&chain);
        assert_eq!(resolved.observations.inherited_full_until, None);
        assert_eq!(resolved.restricted_until, Some(120));
    }
}

#[test]
fn a_check_begun_before_a_full_header_is_the_older_reading_and_a_fresh_one_replaces_it() {
    let chain = chain();
    login(&chain);
    let first = checked_at(&chain);
    ask(&chain, HARNESS, None);
    chain.at(2, 2);
    let full = window("five_hour", 1_000_000, 200);
    turn(&chain, 1, Use::Completed, vec![full.clone()]);
    assert_eq!(first, checked_at(&chain));
    let late = Op::Measured(vec![Measurement {
        account: first.account,
        since: first.since,
        at: 1,
        reading: Reading::Windows(vec![window("five_hour", 1, 200)]),
    }]);
    node_says(&chain, NODE, &late).unwrap();
    let row = status_row(&chain);
    assert_eq!(row.restricted_until, Some(200));
    assert!(!row.observations.periods[0].disputed);
    assert_eq!(row.observations.periods[0].window, full);
    assert!(!row.checking);
    node_says(&chain, NODE, &late).unwrap();
    assert_eq!(status_row(&chain), row);
    report(&chain, NODE, "login", vec![window("five_hour", 2, 200)]);
    let resolved = status_row(&chain);
    assert!(!resolved.checking);
    assert!(!resolved.observations.periods[0].disputed);
    assert_eq!(resolved.restricted_until, None);
}

#[test]
fn changing_header_families_do_not_accumulate_or_replace_identified_periods() {
    let chain = chain();
    login(&chain);
    let opus = window("seven_day_opus", 1_000_000, 70);
    let global = window("seven_day", 1, 70);
    report(&chain, NODE, "login", vec![opus.clone(), global.clone()]);
    for id in [1, 2] {
        ask(&chain, HARNESS, None);
        chain.at(id + 1, id);
        let extra = window(&format!("unified/{id}"), 1_000_000, 90);
        turn(
            &chain,
            id,
            Use::Completed,
            vec![window("five_hour", id, 20), extra.clone()],
        );
        let row = status_row(&chain);
        let periods = row.observations.periods;
        assert_eq!(periods.len(), 4);
        assert_eq!(periods[0].window, opus);
        assert_eq!(periods[1].window, global);
        assert_eq!(periods[3].window, extra);
        assert_eq!(row.restricted_until, None);
        assert!(!row.checking);
    }
}

#[test]
fn an_oversize_node_batch_cannot_acknowledge_a_check_or_finish_a_stream() {
    let chain = chain();
    login(&chain);
    let first = checked_at(&chain);
    let count = MAX_PAGE as usize + 1;
    let check = (first.account.clone(), State::Failed("failed".into()));
    let refused = node_says(&chain, NODE, &Op::Checked(vec![check; count]));
    assert!(refused.is_err());
    let result = Measurement {
        account: first.account.clone(),
        since: first.since,
        at: 0,
        reading: Reading::Unread("missing".into()),
    };
    let refused = node_says(&chain, NODE, &Op::Measured(vec![result; count]));
    assert!(refused.is_err());
    assert_eq!(checked_at(&chain), first);
    ask_delivered(&chain, HARNESS, None, streamed());
    chain.at(2, 0);
    let events = (0..count)
        .map(|seq| Event {
            id: 1,
            seq: seq as u64,
            data: vec![],
        })
        .collect();
    let op = on_attempt(&chain, 1, Report::Events(events));
    assert!(node_says(&chain, NODE, &op).is_err());
    assert!(assignment(&chain, 1).is_some());
    assert!(answers(&chain, HARNESS).is_empty());
}

#[test]
fn a_late_header_cannot_replace_a_newer_measurement_or_cancel_its_restriction() {
    let chain = chain();
    login(&chain);
    ask(&chain, HARNESS, None);
    report(
        &chain,
        NODE,
        "login",
        vec![window("five_hour", 1_000_000, 200)],
    );
    chain.at(5, 30);
    turn(&chain, 1, Use::Completed, vec![window("five_hour", 0, 200)]);
    let row = status_row(&chain);
    assert_eq!(row.restricted_until, Some(200));
    assert!(!row.observations.periods[0].disputed);
    assert!(!row.checking);
    assert_eq!(row.observations.periods[0].window.used, 1_000_000);
}

#[test]
fn a_stale_attempt_cannot_finish_on_the_same_node_or_mix_fragments_between_calls() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    say(&chain, OWNER_KEY, NODE, "b");
    ask_delivered(&chain, HARNESS, None, streamed());
    ask_delivered(&chain, HARNESS, None, streamed());
    let end = |events| Report::End {
        events,
        end: End::Complete(answered_with(200)),
        evidence: evidence(Use::Completed),
    };
    let old = on_attempt(&chain, 1, end(0));
    chain.at(2, 0);
    node_says(&chain, NODE, &denied(&chain, 1, Some(100))).unwrap();
    let second = assignment(&chain, 1).unwrap();
    chain.at(3, 0);
    node_says(&chain, NODE, &old).unwrap();
    assert_eq!(assignment(&chain, 1).unwrap(), second);
    assert!(answers(&chain, HARNESS).is_empty());
    let events = |id| {
        Report::Events(vec![Event {
            id,
            seq: 0,
            data: b"heard".to_vec(),
        }])
    };
    let refused = node_says(&chain, NODE, &on_attempt(&chain, 1, events(2)));
    assert!(refused.is_err());
    node_says(&chain, NODE, &on_attempt(&chain, 1, end(1))).unwrap();
    assert_eq!(counts(&chain)[1].1, 1);
    assert!(answers(&chain, HARNESS).is_empty());
    node_says(&chain, NODE, &on_attempt(&chain, 1, events(1))).unwrap();
    assert!(assignment(&chain, 1).is_none());
    assert_eq!(counts(&chain)[1].1, 1);
    assert_eq!(answers(&chain, HARNESS).len(), 1);
}

#[test]
fn an_answers_last_events_and_its_end_wait_together_for_the_events_before_them() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    ask_delivered(&chain, HARNESS, None, streamed());
    chain.at(2, 0);
    let event = |id, seq| Event {
        id,
        seq,
        data: b"heard".to_vec(),
    };
    let completed = |last| Report::Completed {
        last: vec![last],
        events: 2,
        output: answered_with(200),
        evidence: evidence(Use::Completed),
    };
    let of_another = on_attempt(&chain, 1, completed(event(2, 1)));
    assert!(node_says(&chain, NODE, &of_another).is_err());
    let ended = on_attempt(&chain, 1, completed(event(1, 1)));
    node_says(&chain, NODE, &ended).unwrap();
    assert!(answers(&chain, HARNESS).is_empty());
    let first = on_attempt(&chain, 1, Report::Events(vec![event(1, 0)]));
    node_says(&chain, NODE, &first).unwrap();
    assert!(assignment(&chain, 1).is_none());
    assert_eq!(counts(&chain)[0].1, 1);
    let [answered] = answers(&chain, HARNESS).try_into().unwrap();
    assert_eq!(answered.unwrap(), answered_with(200));
}

#[test]
fn a_break_takes_the_place_of_an_end_whose_events_never_came() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    ask_delivered(&chain, HARNESS, None, streamed());
    chain.at(2, 0);
    let end = |events, end| Report::End {
        events,
        end,
        evidence: evidence(Use::Completed),
    };
    let heard = Report::Events(vec![Event {
        id: 1,
        seq: 0,
        data: b"heard".to_vec(),
    }]);
    let complete = End::Complete(answered_with(200));
    node_says(&chain, NODE, &on_attempt(&chain, 1, heard)).unwrap();
    node_says(&chain, NODE, &on_attempt(&chain, 1, end(2, complete))).unwrap();
    assert!(answers(&chain, HARNESS).is_empty());
    let cut = End::Cut("its last events were refused".into());
    node_says(&chain, NODE, &on_attempt(&chain, 1, end(1, cut))).unwrap();
    assert!(assignment(&chain, 1).is_none());
    assert_eq!(counts(&chain)[0].1, 1);
    let [ended] = answers(&chain, HARNESS).try_into().unwrap();
    assert!(ended.unwrap_err().message.contains("were refused"));
}

#[test]
fn delivery_survives_replacement_but_no_evidence_crosses_registrations() {
    let chain = chain();
    login(&chain);
    for _ in 0..3 {
        ask(&chain, HARNESS, None);
    }
    login(&chain);
    chain.at(2, 0);
    let fresh = status_row(&chain);
    turn(
        &chain,
        1,
        Use::Completed,
        vec![window("five_hour", 1_000_000, 200)],
    );
    node_says(&chain, NODE, &denied(&chain, 2, Some(100))).unwrap();
    let refused = on_attempt(
        &chain,
        3,
        Report::Refused {
            why: "lapsed".into(),
        },
    );
    node_says(&chain, NODE, &refused).unwrap();
    assert_eq!(status_row(&chain), fresh);
    assert_eq!(answers(&chain, HARNESS).len(), 3);
}

#[test]
fn a_turn_gets_no_account_snapshot_whatever_its_head_asks() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "login");
    report(
        &chain,
        NODE,
        "login",
        vec![window("seven_day", 990_000, 600)],
    );
    let op = Op::Request {
        provider: "anthropic".into(),
        prefer: None,
        head: Head {
            method: Method::Post,
            target: model_wire::TURN.into(),
            headers: vec![("x-harness-account-context".into(), "quota".into())],
        },
        body: vec![],
        delivery: Delivery::Whole,
        wait: None,
    };
    chain
        .submit(Origin::Signed(OWNER_KEY.to_vec()), HARNESS, &Fake::Call(op))
        .unwrap();
    assert_eq!(assignment(&chain, 1).unwrap().summary, None);
}

#[test]
fn withdrawal_records_uncertainty_only_before_the_final_provider_evidence() {
    for ended in [false, true] {
        let chain = chain();
        login(&chain);
        report(&chain, NODE, "login", vec![window("five_hour", 10, 50)]);
        ask_delivered(&chain, HARNESS, None, streamed());
        let evidence = Evidence {
            outcome: Use::Completed,
            windows: vec![window("five_hour", 20, 50)],
            at: 2,
        };
        let report = Report::End {
            events: 1,
            end: End::Complete(answered_with(200)),
            evidence,
        };
        let op = on_attempt(&chain, 1, report);
        chain.at(2, 0);
        if ended {
            node_says(&chain, NODE, &op).unwrap();
        }
        let withdraw = Op::Withdraw {
            delivery: streamed(),
        };
        chain
            .submit(
                Origin::Signed(OWNER_KEY.to_vec()),
                HARNESS,
                &Fake::Call(withdraw),
            )
            .unwrap();
        let row = status_row(&chain);
        assert_eq!(row.checking, !ended);
        assert_eq!(row.observations.last_uncertain.is_some(), !ended);
        assert_eq!(row.answered, u64::from(ended));
        assert!(assignment(&chain, 1).is_none());
        node_says(&chain, NODE, &op).unwrap();
        assert_eq!(status_row(&chain), row);
    }
}

#[test]
fn a_call_asked_while_a_login_is_being_matched_waits_for_the_account_its_node_matches() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    unmatched(&chain, "a");
    let waiting = availability(&chain, "anthropic");
    assert!(
        matches!(waiting, Availability::Waiting { .. }),
        "{waiting:?}"
    );
    request(&chain, HARNESS, None, Delivery::Whole, None);
    assert_eq!(queued(&chain), [1], "the call waits for the node's word");
    assert!(
        pending(&chain, NODE).is_empty(),
        "an unmatched login is given none"
    );
    took(&chain, NODE, "anthropic", "a", State::Ready).unwrap();
    assert_eq!(pending(&chain, NODE), [(1, "a".to_owned())]);
    assert_eq!(assignment(&chain, 1).unwrap().attempt.turn, 1);
    assert!(answers(&chain, HARNESS).is_empty());
}

#[test]
fn a_failed_match_leaves_its_calls_waiting_and_the_login_made_again_takes_them() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    unmatched(&chain, "a");
    request(&chain, HARNESS, None, Delivery::Whole, None);
    let failed = State::Failed("could not match the former login; sign in again".into());
    took(&chain, NODE, "anthropic", "a", failed).unwrap();
    assert_eq!(queued(&chain), [1], "its owner can sign in again");
    assert!(answers(&chain, HARNESS).is_empty());
    chain.at(1_000, 0);
    say(&chain, OWNER_KEY, NODE, "a");
    assert_eq!(pending(&chain, NODE), [(1, "a".to_owned())]);
}

#[test]
fn a_call_given_back_waits_for_a_login_being_matched_and_takes_a_new_attempt_there() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    say(&chain, OWNER_KEY, OTHER, "b");
    unmatched(&chain, "b");
    ask(&chain, HARNESS, None);
    let first = assignment(&chain, 1).unwrap().attempt;
    chain.at(2, 0);
    node_says(&chain, NODE, &denied(&chain, 1, Some(100_000))).unwrap();
    assert_eq!(queued(&chain), [1]);
    assert!(
        assignment(&chain, 1).is_none(),
        "a call given back has no attempt"
    );
    let late = Op::Report {
        attempt: first.clone(),
        report: Report::Answer(Answer::Output(b"late".to_vec()), evidence(Use::Completed)),
    };
    node_says(&chain, NODE, &late).unwrap();
    assert!(
        answers(&chain, HARNESS).is_empty(),
        "the attempt that gave it back ends nothing"
    );
    took(&chain, OTHER, "anthropic", "b", State::Ready).unwrap();
    let second = assignment(&chain, 1).unwrap().attempt;
    assert_eq!((first.turn, second.turn), (1, 2));
    assert_eq!(pending(&chain, OTHER), [(1, "b".to_owned())]);
}

#[test]
fn two_calls_open_on_one_account_leave_the_providers_latest_share_and_ask_nothing_more() {
    let chain = chain();
    login(&chain);
    let five = |used| window("five_hour", used, 100);
    report(&chain, NODE, "login", vec![five(5)]);
    ask(&chain, HARNESS, None);
    ask(&chain, HARNESS, None);
    chain.at(2, 0);
    turn(&chain, 1, Use::Completed, vec![five(10)]);
    turn(&chain, 2, Use::Completed, vec![five(30)]);
    let row = status_row(&chain);
    assert_eq!(row.observations.periods[0].window, five(30));
    assert!(!row.observations.periods[0].disputed);
    assert!(!row.checking);
    ask(&chain, HARNESS, None);
    ask(&chain, HARNESS, None);
    chain.at(3, 0);
    turn(&chain, 4, Use::Completed, vec![five(50)]);
    turn(&chain, 3, Use::Completed, vec![five(40)]);
    let row = status_row(&chain);
    assert_eq!(row.observations.periods[0].window, five(50));
    assert!(!row.observations.periods[0].disputed);
    assert!(!row.checking);
}

#[test]
fn a_side_by_side_reading_no_reset_places_is_marked_and_one_fresh_reading_settles_it() {
    let chain = chain();
    login(&chain);
    let undated = |used| window("five_hour", used, 0);
    report(&chain, NODE, "login", vec![undated(5)]);
    ask(&chain, HARNESS, None);
    ask(&chain, HARNESS, None);
    chain.at(2, 0);
    turn(&chain, 1, Use::Completed, vec![undated(10)]);
    turn(&chain, 2, Use::Completed, vec![undated(30)]);
    let row = status_row(&chain);
    assert_eq!(row.observations.periods[0].window, undated(10));
    assert!(row.observations.periods[0].disputed);
    assert!(row.checking);
    let fresh = window("five_hour", 40, 100);
    report(&chain, NODE, "login", vec![fresh.clone()]);
    let settled = status_row(&chain);
    assert_eq!(settled.observations.periods[0].window, fresh);
    assert!(!settled.observations.periods[0].disputed);
    assert!(!settled.checking);
}

#[test]
fn a_refusal_for_a_spent_period_of_one_model_moves_the_call_and_passes_its_account_over() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    say(&chain, OWNER_KEY, OTHER, "b");
    ask(&chain, HARNESS, None);
    ask(&chain, HARNESS, None);
    chain.at(2, 0);
    turn(&chain, 2, Use::Completed, vec![]);
    let spent = Evidence {
        outcome: Use::LimitUnclear,
        windows: vec![window("unified/opus", 1_000_000, 100_000)],
        at: 0,
    };
    let refused = Report::Limited {
        until: Some(100_000),
        evidence: spent,
    };
    node_says(&chain, NODE, &on_attempt(&chain, 1, refused)).unwrap();
    assert!(
        queued(&chain).is_empty(),
        "b is unlimited: the call goes to it at once"
    );
    let limits = accounts(&chain);
    let limit_of = |name: &str| limits.iter().find(|held| held.0 == name).unwrap().2;
    assert_eq!((limit_of("a"), limit_of("b")), (Some(100_000), None));
    assert_eq!(pending(&chain, OTHER), [(1, "b".to_owned())]);
}

#[test]
fn a_direct_reading_is_the_providers_whole_set_of_its_own_windows() {
    let chain = chain();
    chain.at(2, 10);
    login(&chain);
    let both = vec![
        window("five_hour", 10, 50),
        window("seven_day", 20, 90),
        window("unified/opus", 5, 90),
    ];
    report(&chain, NODE, "login", both);
    report(&chain, NODE, "login", vec![window("seven_day", 30, 90)]);
    let periods = status_row(&chain).observations.periods;
    let names: Vec<String> = periods
        .into_iter()
        .map(|period| period.window.name)
        .collect();
    assert_eq!(names, ["seven_day", "unified/opus"]);
}

#[test]
fn a_window_that_is_over_goes_once_its_provider_names_others_and_a_running_one_stays() {
    let week = || window("seven_day", 30, 900);
    let names = |chain: &MockChain| {
        let periods = status_row(chain).observations.periods.into_iter();
        let mut names: Vec<String> = periods.map(|period| period.window.name).collect();
        names.sort();
        names
    };
    let chain = chain();
    login(&chain);
    report(&chain, NODE, "login", vec![week()]);
    let answered = |id, time, windows| {
        ask(&chain, HARNESS, None);
        chain.at(id + 1, time);
        turn(&chain, id, Use::Completed, windows);
    };
    let first = vec![
        window("codex-spark/five_hour", 1_000_000, 900),
        window("codex-spark/primary", 250_000, 50),
        window("codex/secondary", 0, 0),
        week(),
    ];
    let all: Vec<String> = first.iter().map(|window| window.name.clone()).collect();
    answered(1, 10, first);
    assert_eq!(names(&chain), all);
    answered(2, 60, vec![]);
    assert_eq!(names(&chain), all, "an answer that names none says nothing");
    answered(3, 60, vec![week()]);
    assert_eq!(names(&chain), ["codex-spark/five_hour", "seven_day"]);
}

#[test]
fn a_direct_reading_takes_away_a_window_only_answers_named_once_it_is_over() {
    let week = |used| window("seven_day", used, 900);
    let names = |chain: &MockChain| -> Vec<String> {
        let periods = status_row(chain).observations.periods.into_iter();
        periods.map(|period| period.window.name).collect()
    };
    let chain = chain();
    login(&chain);
    report(&chain, NODE, "login", vec![week(1)]);
    ask(&chain, HARNESS, None);
    chain.at(2, 10);
    let of_an_answer = vec![window("unified/7d_oi", 250_000, 50), week(2)];
    turn(&chain, 1, Use::Completed, of_an_answer);
    report(&chain, NODE, "login", vec![week(3)]);
    assert_eq!(names(&chain), ["seven_day", "unified/7d_oi"]);
    chain.at(3, 50);
    report(&chain, NODE, "login", vec![week(4)]);
    assert_eq!(names(&chain), ["seven_day"]);
}

#[test]
fn an_item_nothing_here_knows_reaches_the_stored_record_under_its_own_name() {
    let chain = chain();
    chain.at(2, 10);
    login(&chain);
    let names = ["seven_day", "seven_day_fable", "extra_usage"];
    let windows = names.map(|name| window(name, 400_000, 90)).to_vec();
    report(&chain, NODE, "login", windows);
    let periods = status_row(&chain).observations.periods.into_iter();
    let mut names: Vec<String> = periods.map(|period| period.window.name).collect();
    names.sort();
    assert_eq!(names, ["extra_usage", "seven_day", "seven_day_fable"]);
}

pub(super) fn registration(chain: &MockChain) -> Registered {
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    let key = ("anthropic".to_owned(), "login".to_owned());
    registered(&key, number(&ctx, &key).unwrap())
}

pub(super) fn checking(chain: &MockChain) -> bool {
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    !CHECKS.all(&ctx).unwrap().is_empty()
}

pub(super) fn answer_the_check(chain: &MockChain) {
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    let (_, check) = CHECKS.all(&ctx).unwrap().pop().unwrap();
    let measured = Measurement {
        account: check.account,
        since: check.since,
        reading: Reading::Windows(vec![window("five_hour", 11, 50)]),
        at: chain.env(PROGRAM).time,
    };
    node_says(chain, NODE, &Op::Measured(vec![measured])).unwrap();
}

#[test]
fn a_login_is_checked_past_the_moment_its_node_said_and_not_after_so_many_blocks() {
    let chain = chain();
    login(&chain);
    report(&chain, NODE, "login", vec![window("five_hour", 10, 50)]);
    let holds = Op::Holds {
        account: registration(&chain),
        ends: 560_000,
        renews_at: 500_000,
    };
    let by_another = node_says(&chain, OTHER, &holds).unwrap_err();
    assert_eq!(by_another.code, code::UNAUTHORIZED);
    node_says(&chain, NODE, &holds).unwrap();
    chain.at(1_000, 499_999);
    chain.at(1_001, 499_999);
    assert!(!checking(&chain), "blocks alone renew nothing");
    chain.at(1_002, 500_000);
    chain.at(1_003, 500_000);
    assert!(checking(&chain), "its node is asked to check it");
}

#[test]
fn a_renewal_due_while_a_check_runs_is_followed_by_a_check_begun_after_it() {
    let chain = chain();
    login(&chain);
    report(&chain, NODE, "login", vec![window("five_hour", 10, 50)]);
    let holds = Op::Holds {
        account: registration(&chain),
        ends: 560_000,
        renews_at: 500_000,
    };
    node_says(&chain, NODE, &holds).unwrap();
    node_says(&chain, NODE, &Op::AskUsage).unwrap();
    chain.at(1_000, 500_000);
    chain.at(1_001, 500_000);
    answer_the_check(&chain);
    assert!(
        checking(&chain),
        "the check begun before the moment is followed by another"
    );
    answer_the_check(&chain);
    assert!(!checking(&chain));
}

#[test]
fn a_login_its_provider_will_not_renew_lapses_at_once_and_says_why() {
    let chain = chain();
    login(&chain);
    let why = "the token URL answered 400: invalid_grant";
    let lapsed = Op::Lapsed {
        account: registration(&chain),
        why: why.into(),
    };
    node_says(&chain, NODE, &lapsed).unwrap();
    let [account] = held(&chain).try_into().unwrap();
    assert_eq!(account.state, State::Lapsed(why.into()));
}
