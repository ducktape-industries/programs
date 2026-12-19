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
    let response = on_attempt(
        &chain,
        1,
        Report::Answer(Answer::Output(answered_with(200)), evidence(Use::Completed)),
    );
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
    node_says(&chain, NODE, &denied(&chain, 1, Some(100))).unwrap();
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

fn status_row(chain: &MockChain) -> AccountStatus {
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

#[test]
fn inherited_exhaustion_outlives_a_missing_reading_and_each_incomplete_check() {
    for last in [
        Reading::Unread("missing".into()),
        Reading::Windows(vec![window("seven_day_opus", 1, 5)]),
    ] {
        let chain = chain();
        login(&chain);
        let key = ("anthropic".into(), "login".into());
        let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
        WINDOWS.put(
            &ctx,
            &key,
            &Window {
                full_until: Some(100),
                ..Window::default()
            },
        );
        USAGE.put(
            &ctx,
            &key,
            &LastRead {
                reading: last,
                at: 0,
            },
        );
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
            vec![window("seven_day", 1_000_000, 80)],
        );
        let resolved = status_row(&chain);
        assert_eq!(resolved.observations.inherited_full_until, None);
        assert_eq!(resolved.restricted_until, Some(80));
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
    node_says(
        &chain,
        NODE,
        &Op::End {
            id: 1,
            events: 0,
            end: End::Complete(vec![]),
        },
    )
    .unwrap();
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
fn only_the_opted_in_turn_gets_the_assigned_accounts_snapshot_again_on_handoff() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "not-in-input-a");
    say(&chain, OWNER_KEY, NODE, "not-in-input-b");
    report(
        &chain,
        NODE,
        "not-in-input-a",
        vec![
            window("five_hour", 20_000, 500),
            window("not-in-input-text", 55, 70),
        ],
    );
    report(
        &chain,
        NODE,
        "not-in-input-b",
        vec![window("seven_day", 60_000, 600)],
    );
    ask(&chain, HARNESS, None);
    assert!(assignment(&chain, 1).unwrap().summary.is_none());
    let op = Op::Request {
        provider: "anthropic".into(),
        prefer: None,
        head: with_quota(Head {
            method: Method::Post,
            target: model_wire::TURN.into(),
            headers: vec![],
        }),
        body: vec![],
        delivery: Delivery::Whole,
        wait: None,
    };
    chain
        .submit(Origin::Signed(OWNER_KEY.to_vec()), HARNESS, &Fake::Call(op))
        .unwrap();
    let first = assignment(&chain, 2).unwrap();
    let summary = first.summary.unwrap();
    assert!(summary.contains("2.0000%"));
    assert!(!summary.contains("not-in-input"));
    assert!(!summary.contains("6.0000%"));
    chain.at(2, 0);
    node_says(&chain, NODE, &denied(&chain, 2, Some(200))).unwrap();
    let next = assignment(&chain, 2).unwrap();
    assert_ne!(first.attempt, next.attempt);
    let summary = next.summary.unwrap();
    assert!(summary.contains("6.0000%"));
    assert!(!summary.contains("2.0000%"));
    assert!(!summary.contains("not-in-input"));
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
fn the_failed_match_that_leaves_no_account_fails_the_calls_that_waited_for_it() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    unmatched(&chain, "a");
    request(&chain, HARNESS, None, Delivery::Whole, None);
    let failed = State::Failed("could not match the former login; sign in again".into());
    took(&chain, NODE, "anthropic", "a", failed).unwrap();
    assert!(queued(&chain).is_empty());
    let [ended] = answers(&chain, HARNESS).try_into().unwrap();
    let why = ended.unwrap_err().message;
    assert!(why.contains("no ready anthropic account"), "{why}");
    assert!(assignment(&chain, 1).is_none());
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
fn an_item_no_wire_knows_reaches_the_stored_record_under_its_own_name() {
    let chain = chain();
    chain.at(2, 10);
    login(&chain);
    let body = br#"{"seven_day":{"utilization":40.0,"resets_at":"2026-12-05T01:00:00Z"},"seven_day_fable":{"utilization":100.0,"resets_at":"2026-12-06T01:00:00Z"},"extra_usage":{"is_enabled":true,"utilization":12.5}}"#;
    let windows = crate::usage::windows_of(crate::usage::Source::ClaudeLogin, 200, body).unwrap();
    report(&chain, NODE, "login", windows);
    let periods = status_row(&chain).observations.periods.into_iter();
    let mut names: Vec<String> = periods.map(|period| period.window.name).collect();
    names.sort();
    assert_eq!(names, ["extra_usage", "seven_day", "seven_day_fable"]);
}
