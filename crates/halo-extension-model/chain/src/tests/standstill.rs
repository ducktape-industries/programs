//! Why no account of a provider answers, in each way its accounts can be out, and what the one who added
//! an account is told while it is out: once, and until it is back or gone.
use std::collections::BTreeSet;

use notifications_contract::{Notice, Strength};

use super::availability::{report, status_row, window};
use super::lapses::{
    FIRST, LATER, RENEWED_AT, asked_of_a_login, asked_of_a_login_on, holds, refuses,
    refuses_renewal, renewal_begins, renewed, unanswered_renewal,
};
use super::*;

const SEAT: &str = "notices";

fn standstill_of(chain: &MockChain, provider: &str) -> Option<Standstill> {
    let asked = Query::Standstill {
        provider: provider.into(),
    };
    let Reply::Standstill(said) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Standstill answers why, or nothing")
    };
    said.map(|said| said.read().expect("a standstill reads"))
}

fn standstill(chain: &MockChain) -> Option<Standstill> {
    standstill_of(chain, "anthropic")
}

fn limit(chain: &MockChain) -> Option<LimitReached> {
    standstill(chain).expect("nobody answers").limited
}

fn out(chain: &MockChain) -> Vec<(String, u64)> {
    let out = standstill(chain).expect("nobody answers").out.into_iter();
    out.map(|out| (out.account.name, out.account.owner))
        .collect()
}

fn refused(chain: &MockChain, node: [u8; 32], call: u64) {
    let why = "the model answered 401".to_owned();
    let refusal = on_attempt(chain, call, Report::Refused { why });
    node_says(chain, node, &refusal).unwrap();
}

#[test]
fn a_provider_with_no_account_is_said_with_neither_a_limit_nor_an_account() {
    let chain = chain();
    let none = |provider: &str, called: &str| Standstill {
        provider: provider.into(),
        provider_name: called.into(),
        limited: None,
        out: Vec::new(),
    };
    assert_eq!(standstill(&chain), Some(none("anthropic", "Anthropic")));
    say(&chain, OWNER_KEY, NODE, "a");
    assert_eq!(standstill(&chain), None);
    let another = standstill_of(&chain, "openai");
    assert_eq!(another, Some(none("openai", "OpenAI")));
}

#[test]
fn an_account_being_opened_or_renewed_may_still_answer() {
    let chain = chain();
    add_as(&chain, OWNER_KEY, NODE, "a", BASE).unwrap();
    assert_eq!(standstill(&chain), None);
    let chain = asked_of_a_login(1);
    renewal_begins(&chain);
    refuses(&chain, 1, FIRST);
    assert_eq!(standstill(&chain), None);
}

#[test]
fn accounts_out_of_use_are_named_in_the_order_they_are_asked_once_none_is_left() {
    let chain = chain();
    let owner = account_of(&chain, OWNER_KEY);
    let other = account_of(&chain, OTHER_KEY);
    say(&chain, OWNER_KEY, NODE, "a");
    say(&chain, OTHER_KEY, RIVAL, "b");
    ask(&chain, HARNESS, None);
    chain.at(2, 0);
    refused(&chain, NODE, 1);
    assert_eq!(standstill(&chain), None, "b still answers");
    chain.at(3, 0);
    refused(&chain, RIVAL, 1);
    let named: BTreeSet<_> = out(&chain).into_iter().collect();
    let both = [("a".to_owned(), owner), ("b".to_owned(), other)];
    assert_eq!(named, BTreeSet::from(both));
    let order: Vec<String> = out(&chain).into_iter().map(|(name, _)| name).collect();
    assert_eq!(order, super::order(&chain));
    assert_eq!(limit(&chain), None);
}

#[test]
fn a_limit_is_said_until_the_first_account_may_be_asked_and_with_no_time_where_none_was_given() {
    let chain = chain();
    both_limited_and_the_soonest_asked(&chain);
    let until = Some(100_000);
    assert_eq!(limit(&chain), Some(LimitReached { until }));
    assert!(out(&chain).is_empty());
    chain.at(4, 100_001);
    assert_eq!(standstill(&chain), None, "b's limit is over");
    let chain = super::chain();
    say(&chain, OWNER_KEY, NODE, "a");
    let full = window("five_hour", 1_000_000, 0);
    report(&chain, NODE, "a", vec![full]);
    assert_eq!(limit(&chain), Some(LimitReached { until: None }));
}

type Stood = (&'static str, fn() -> MockChain);

#[test]
fn an_account_whose_node_runs_model_no_more_is_out_of_use_however_it_stood() {
    let stood: [Stood; 4] = [
        ("in use", || {
            let chain = chain();
            say(&chain, OWNER_KEY, NODE, "a");
            chain
        }),
        ("not yet opened", || {
            let chain = chain();
            add_as(&chain, OWNER_KEY, NODE, "a", BASE).unwrap();
            chain
        }),
        ("being renewed", || {
            let chain = asked_of_a_login(1);
            renewal_begins(&chain);
            refuses(&chain, 1, FIRST);
            chain
        }),
        ("signed out", || {
            let chain = asked_of_a_login(1);
            renewed(&chain, 1, FIRST, RENEWED_AT);
            refuses_renewal(&chain, 1, 1);
            chain
        }),
    ];
    for (stood, chain) in stood {
        let chain = chain();
        unplaced(&chain, NODE);
        let still = standstill(&chain).expect("nobody answers");
        let [out] = still.out.try_into().expect("one account");
        assert!(matches!(out.account.state, State::Failed(_)), "{stood}");
        let listed = status_row(&chain).account;
        assert_eq!(listed, out.account, "{stood}: AI accounts says the same");
    }
}

fn attributing() -> MockChain {
    let roles = MockHost::roles_with(notifications_contract::ROLE, SEAT);
    let mut chain = founded_on(roles);
    chain.seat::<attribution::Attribution>(SEAT);
    chain
}

fn notices(chain: &MockChain, key: &[u8]) -> Vec<Notice> {
    let asked = notifications_contract::Query::LiveNotices {
        recipient: account_of(chain, key),
        page: notifications_contract::PageRequest::first(8),
    };
    let read = chain.query(SEAT, &asked).unwrap();
    let notifications_contract::Reply::Notices(page) = read else {
        panic!("LiveNotices answers Notices");
    };
    page.items
}

fn worded(chain: &MockChain, key: &[u8]) -> Option<notifications_contract::Words> {
    let told = notices(chain, key);
    let [notice] = told.as_slice() else {
        assert!(told.is_empty(), "one notice an account: {told:?}");
        return None;
    };
    assert_eq!(notice.strength, Strength::Alert);
    let seq = notice.change.seq;
    let asked = notifications_contract::Query::Worded { seq };
    let read = chain.query(SEAT, &asked).unwrap();
    let notifications_contract::Reply::Worded(Some(worded)) = read else {
        panic!("Worded answers the notice");
    };
    worded.words
}

/// A report runs as the block after its op's ends.
const REPORTED: u64 = 2;

fn reports_run(chain: &MockChain) {
    let env = chain.env(PROGRAM);
    chain.at(env.height + REPORTED, env.time);
}

#[test]
fn whoever_added_a_refused_key_is_told_once_until_it_is_added_again_or_removed() {
    let mends: [fn(&MockChain); 2] = [
        |chain| say(chain, OWNER_KEY, NODE, "a"),
        |chain| {
            remove_as(chain, OWNER_KEY, "anthropic", "a").unwrap();
        },
    ];
    for mend in mends {
        let chain = attributing();
        say(&chain, OWNER_KEY, NODE, "a");
        ask(&chain, HARNESS, None);
        ask(&chain, HARNESS, None);
        reports_run(&chain);
        assert_eq!(worded(&chain, OWNER_KEY), None);
        refused(&chain, NODE, 1);
        reports_run(&chain);
        let told = worded(&chain, OWNER_KEY).expect("the owner is told");
        assert_eq!(told.title, "Give Anthropic a new key");
        assert_eq!(told.link, ducklink::path(PROGRAM, &["anthropic", "a"]));
        assert!(told.waits, "only they can give it");
        assert_eq!(worded(&chain, OTHER_KEY), None);
        refused(&chain, NODE, 2);
        reports_run(&chain);
        assert_eq!(worded(&chain, OWNER_KEY), Some(told));
        mend(&chain);
        reports_run(&chain);
        assert_eq!(worded(&chain, OWNER_KEY), None);
    }
}

#[test]
fn a_notice_opens_the_account_in_agents_only_when_the_tab_shows_these_accounts() {
    let tab = ducklink::path(harness_contract::PROGRAM, &["accounts", "anthropic", "a"]);
    let own = ducklink::path(PROGRAM, &["anthropic", "a"]);
    for (agents, provider, offered, link) in [
        (harness_contract::PROGRAM, PROGRAM, true, &tab),
        (harness_contract::PROGRAM, PROGRAM, false, &own),
        ("another/agents", PROGRAM, true, &own),
        (harness_contract::PROGRAM, "another/provider", true, &own),
    ] {
        let roles = MockHost::roles_with(notifications_contract::ROLE, SEAT);
        let roles = MockHost::roles_and(roles, agents_trait::NAME, agents);
        let roles = MockHost::roles_and(roles, harness_provider_trait::NAME, provider);
        let mut chain = with_agents(roles, offered);
        chain.seat::<attribution::Attribution>(SEAT);
        say(&chain, OWNER_KEY, NODE, "a");
        ask(&chain, HARNESS, None);
        chain.at(2, 0);
        refused(&chain, NODE, 1);
        reports_run(&chain);
        let told = worded(&chain, OWNER_KEY).expect("the owner is told");
        assert_eq!(&told.link, link);
        assert_eq!(told.filed.unwrap().program, PROGRAM);
    }
}

#[test]
fn an_account_that_never_opened_is_told_to_nobody() {
    let chain = attributing();
    add_as(&chain, OWNER_KEY, NODE, "a", BASE).unwrap();
    let failed = State::Failed("could not open account".into());
    took(&chain, NODE, "anthropic", "a", failed).unwrap();
    reports_run(&chain);
    assert_eq!(worded(&chain, OWNER_KEY), None);
}

#[test]
fn a_login_is_told_of_once_no_renewal_brings_it_back_and_no_more_once_one_does() {
    let chain = asked_of_a_login_on(attributing(), 1);
    renewal_begins(&chain);
    refuses(&chain, 1, FIRST);
    reports_run(&chain);
    assert_eq!(worded(&chain, OWNER_KEY), None, "its renewal decides");
    holds(&chain, FIRST, FIRST);
    reports_run(&chain);
    let told = worded(&chain, OWNER_KEY).expect("the renewal brought nothing");
    assert_eq!(told.title, "Sign in to Anthropic again");
    holds(&chain, LATER, LATER);
    reports_run(&chain);
    assert_eq!(worded(&chain, OWNER_KEY), None);
}

#[test]
fn an_unanswered_early_renewal_shows_the_refusal_until_the_login_recovers() {
    let chain = asked_of_a_login_on(attributing(), 1);
    refuses(&chain, 1, FIRST);
    reports_run(&chain);
    assert_eq!(standstill(&chain), None);
    assert_eq!(worded(&chain, OWNER_KEY), None);
    let missed = unanswered_renewal(&chain, None);
    node_says(&chain, NODE, &missed).unwrap();
    node_says(&chain, NODE, &missed).unwrap();
    reports_run(&chain);
    assert_eq!(
        out(&chain),
        [("login".into(), account_of(&chain, OWNER_KEY))]
    );
    let notice = worded(&chain, OWNER_KEY).unwrap();
    assert_eq!(notice.title, "Sign in to Anthropic again");
    renewed(&chain, 1, LATER, LATER);
    reports_run(&chain);
    assert_eq!(worded(&chain, OWNER_KEY), None);
    assert_eq!(standstill(&chain), None);
}

#[test]
fn an_early_refusal_tells_the_owner_when_the_refresh_token_is_refused_too() {
    let chain = asked_of_a_login_on(attributing(), 1);
    refuses(&chain, 1, FIRST);
    reports_run(&chain);
    assert_eq!(worded(&chain, OWNER_KEY), None);
    let refused = Op::Lapsed {
        account: super::availability::registration(&chain),
        why: "invalid_grant".into(),
    };
    node_says(&chain, NODE, &refused).unwrap();
    reports_run(&chain);
    let [ended] = answers(&chain, HARNESS).try_into().unwrap();
    assert!(ended.unwrap_err().message.contains(REFUSED));
    assert_eq!(
        worded(&chain, OWNER_KEY).unwrap().title,
        "Sign in to Anthropic again"
    );
}

#[test]
fn a_network_that_seats_no_notifications_loses_no_op_for_it() {
    let chain = asked_of_a_login(1);
    renewed(&chain, 1, FIRST, RENEWED_AT);
    refuses_renewal(&chain, 1, 1);
    chain.at(3, RENEWED_AT - 1);
    assert_eq!(out(&chain).len(), 1);
}
