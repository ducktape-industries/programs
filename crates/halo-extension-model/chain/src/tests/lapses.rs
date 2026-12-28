//! A login whose provider refuses an access: what becomes of the login and of the refused call while
//! the login is being renewed, once its node holds a later access, and when it holds no later one.
use super::availability::{checking, login, registration, report, window};
use super::*;

const WHY: &str = "the model answered 401: OAuth access token has been revoked.";
pub(super) const FIRST: u64 = 100_000;
pub(super) const RENEWED_AT: u64 = 40_000;
pub(super) const LATER: u64 = 200_000;

fn state(chain: &MockChain) -> State {
    let logins = held(chain).into_iter();
    let mut states = logins.filter(|held| held.name == "login");
    states.next().unwrap().state
}

fn lapsed() -> State {
    State::Lapsed(WHY.to_owned())
}

pub(super) fn holds(chain: &MockChain, ends: u64, renews_at: u64) {
    let said = Op::Holds {
        account: registration(chain),
        ends,
        renews_at,
    };
    node_says(chain, NODE, &said).unwrap();
}

pub(super) fn refuses(chain: &MockChain, call: u64, ends: u64) {
    let why = WHY.to_owned();
    let refusal = on_attempt(chain, call, Report::RefusedAccess { why, ends });
    node_says(chain, NODE, &refusal).unwrap();
}

pub(super) fn asked_of_a_login(calls: u64) -> MockChain {
    asked_of_a_login_on(chain(), calls)
}

pub(super) fn asked_of_a_login_on(chain: MockChain, calls: u64) -> MockChain {
    login(&chain);
    report(&chain, NODE, "login", vec![window("five_hour", 10, 50)]);
    holds(&chain, FIRST, RENEWED_AT);
    for _ in 0..calls {
        ask(&chain, HARNESS, None);
    }
    chain.at(2, 0);
    chain
}

fn glance(chain: &MockChain) -> Option<String> {
    let asked = Query::LinkGlances(store::glance::LinkGlances {
        paths: vec![Vec::new()],
        page: PageRequest::every(),
    });
    let Reply::LinkGlances(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("LinkGlances answers LinkGlances");
    };
    let glance = page.items[0].1.as_ref()?.read().unwrap();
    assert_eq!(glance.mark, GlanceMark::Due);
    Some(glance.words)
}

pub(super) fn renewal_begins(chain: &MockChain) {
    chain.at(10, RENEWED_AT);
    chain.at(11, RENEWED_AT);
}

fn on_the_login(calls: &[u64]) -> Vec<(u64, String)> {
    calls.iter().map(|id| (*id, "login".to_owned())).collect()
}

#[test]
fn a_login_refused_while_it_is_renewed_waits_and_its_later_access_takes_the_calls() {
    let chain = asked_of_a_login(1);
    renewal_begins(&chain);
    refuses(&chain, 1, FIRST);
    assert_eq!(state(&chain), State::Waiting);
    ask(&chain, HARNESS, None);
    assert_eq!(queued(&chain), [1, 2]);
    assert!(pending(&chain, NODE).is_empty());
    assert!(answers(&chain, HARNESS).is_empty());
    chain.at(12, RENEWED_AT);
    holds(&chain, LATER, LATER);
    assert_eq!(state(&chain), State::Ready);
    assert_eq!(pending(&chain, NODE), on_the_login(&[1, 2]));
}

#[test]
fn a_refusal_of_an_access_its_node_no_longer_holds_changes_no_login_and_its_call_goes_again() {
    let chain = asked_of_a_login(1);
    let first = assignment(&chain, 1).unwrap().attempt;
    renewal_begins(&chain);
    holds(&chain, LATER, LATER);
    refuses(&chain, 1, FIRST);
    assert_eq!(state(&chain), State::Ready);
    assert_eq!(pending(&chain, NODE), on_the_login(&[1]));
    assert_ne!(assignment(&chain, 1).unwrap().attempt, first);
}

#[test]
fn a_refusal_of_the_access_a_login_holds_lapses_it_until_its_node_holds_a_later_one() {
    let chain = asked_of_a_login(1);
    say(&chain, OWNER_KEY, OTHER, "b");
    assert_eq!(glance(&chain), None, "every account may be used");
    refuses(&chain, 1, FIRST);
    assert_eq!(state(&chain), lapsed());
    assert_eq!(glance(&chain).as_deref(), Some("1 account signed out"));
    assert_eq!(pending(&chain, OTHER), [(1, "b".to_owned())]);
    holds(&chain, FIRST, RENEWED_AT);
    assert_eq!(state(&chain), lapsed(), "the refused access is no way back");
    assert!(!checking(&chain));
    renewal_begins(&chain);
    assert!(checking(&chain), "a login lapsed by its access is renewed");
    assert_eq!(state(&chain), State::Waiting);
    assert_eq!(glance(&chain), None, "nobody signs in what renews itself");
    holds(&chain, LATER, LATER);
    assert_eq!(state(&chain), State::Ready);
}

#[test]
fn a_login_that_lapsed_and_came_back_leaves_the_calls_with_the_account_that_took_over() {
    let chain = asked_of_a_login(1);
    say(&chain, OWNER_KEY, OTHER, "b");
    refuses(&chain, 1, FIRST);
    assert_eq!(order(&chain), ["b", "login"]);
    renewal_begins(&chain);
    holds(&chain, LATER, LATER);
    assert_eq!(state(&chain), State::Ready);
    ask(&chain, HARNESS, None);
    assert_eq!(
        pending(&chain, OTHER),
        [(1, "b".to_owned()), (2, "b".to_owned())]
    );
}

#[test]
fn a_login_refused_while_it_is_renewed_keeps_its_place_until_the_renewal_brings_no_later_access() {
    for (ends, order_after) in [(LATER, ["login", "b"]), (FIRST, ["b", "login"])] {
        let chain = asked_of_a_login(1);
        say(&chain, OWNER_KEY, OTHER, "b");
        renewal_begins(&chain);
        refuses(&chain, 1, FIRST);
        assert_eq!(pending(&chain, OTHER), [(1, "b".to_owned())]);
        assert_eq!(order(&chain), ["login", "b"]);
        chain.at(12, RENEWED_AT);
        holds(&chain, ends, ends);
        assert_eq!(order(&chain), order_after);
    }
}

#[test]
fn a_call_waits_through_a_renewal_that_brings_no_later_access_for_one_that_does() {
    let chain = asked_of_a_login(1);
    renewal_begins(&chain);
    refuses(&chain, 1, FIRST);
    chain.at(12, RENEWED_AT);
    holds(&chain, FIRST, FIRST);
    assert_eq!(state(&chain), lapsed());
    assert_eq!(queued(&chain), [1]);
    holds(&chain, LATER, LATER);
    assert_eq!(pending(&chain, NODE), on_the_login(&[1]));
}

#[test]
fn a_call_another_account_gave_back_waits_for_the_renewal_and_ends_if_it_brings_none() {
    let chain = asked_of_a_login(1);
    say(&chain, OWNER_KEY, OTHER, "b");
    renewal_begins(&chain);
    refuses(&chain, 1, FIRST);
    assert_eq!(pending(&chain, OTHER), [(1, "b".to_owned())]);
    chain.at(12, RENEWED_AT);
    node_says(&chain, OTHER, &denied(&chain, 1, Some(LATER))).unwrap();
    assert_eq!(queued(&chain), [1]);
    assert!(answers(&chain, HARNESS).is_empty());
    chain.at(13, RENEWED_AT);
    holds(&chain, FIRST, FIRST);
    let [ended] = answers(&chain, HARNESS).try_into().unwrap();
    let why = ended.unwrap_err().message;
    assert!(why.contains(LIMITED), "{why}");
}

#[test]
fn refusals_told_out_of_order_keep_the_latest_access_refused() {
    let chain = asked_of_a_login(2);
    renewal_begins(&chain);
    refuses(&chain, 1, LATER);
    refuses(&chain, 2, FIRST);
    chain.at(12, RENEWED_AT);
    holds(&chain, LATER, LATER);
    assert_eq!(state(&chain), lapsed());
}

#[test]
fn a_login_that_lapsed_before_its_refused_access_was_kept_is_ready_with_the_access_it_holds() {
    let chain = chain();
    login(&chain);
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let key = registration(&chain).key();
    let mut kept = ACCOUNTS.get(&ctx, &key).unwrap().unwrap();
    kept.state = lapsed();
    ACCOUNTS.put(&ctx, &key, &kept);
    assert_eq!(state(&chain), lapsed());
    holds(&chain, FIRST, RENEWED_AT);
    assert_eq!(state(&chain), State::Ready);
}

#[test]
fn a_login_its_provider_will_not_renew_is_ready_again_only_once_it_is_added_again() {
    let chain = asked_of_a_login(0);
    let refused = Op::Lapsed {
        account: registration(&chain),
        why: WHY.to_owned(),
    };
    node_says(&chain, NODE, &refused).unwrap();
    holds(&chain, LATER, LATER);
    assert_eq!(state(&chain), lapsed());
    login(&chain);
    holds(&chain, FIRST, RENEWED_AT);
    assert_eq!(state(&chain), State::Ready);
}

#[test]
fn a_login_its_node_holds_no_more_fails_and_no_later_access_brings_it_back() {
    let chain = asked_of_a_login(2);
    renewal_begins(&chain);
    refuses(&chain, 1, FIRST);
    assert_eq!(state(&chain), State::Waiting);
    let why = "this node holds no login".to_owned();
    let failed = State::Failed(why.clone());
    let gone = on_attempt(&chain, 2, Report::Unsent { why, gone: true });
    node_says(&chain, NODE, &gone).unwrap();
    assert_eq!(state(&chain), failed);
    let [ended] = answers(&chain, HARNESS).try_into().unwrap();
    assert!(ended.is_err());
    assert_eq!(
        queued(&chain),
        [1],
        "a call that arrived waits for the login"
    );
    chain.at(12, RENEWED_AT);
    holds(&chain, LATER, LATER);
    assert_eq!(state(&chain), failed);
    login(&chain);
    assert_eq!(pending(&chain, NODE), on_the_login(&[1]));
}
