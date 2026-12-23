//! Which account takes the next call once the one in use could not: an account another took over from
//! goes to the end of the order and waits its turn there, whatever kept it from answering.
use super::availability::{report, window};
use super::*;

fn three() -> MockChain {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    say(&chain, OWNER_KEY, OTHER, "b");
    say(&chain, OTHER_KEY, RIVAL, "c");
    chain
}

fn open_calls(chain: &MockChain) -> Vec<(u64, String, [u8; 32])> {
    let mut calls = Vec::new();
    for node in [NODE, OTHER, RIVAL] {
        let on_node = pending(chain, node).into_iter();
        calls.extend(on_node.map(|(id, account)| (id, account, node)));
    }
    calls
}

fn next_call_goes_to(chain: &MockChain) -> String {
    ask(chain, HARNESS, None);
    let (_, account, _) = open_calls(chain).into_iter().max().unwrap();
    account
}

fn runs_out(chain: &MockChain, account: &str, until: u64) {
    let mut calls = open_calls(chain).into_iter();
    let (id, _, node) = calls.find(|call| call.1 == account).unwrap();
    node_says(chain, node, &denied(chain, id, Some(until))).unwrap();
}

#[test]
fn an_account_that_ran_out_waits_its_turn_behind_the_ones_that_did_not() {
    let chain = three();
    assert_eq!(next_call_goes_to(&chain), "a");
    chain.at(2, 0);
    runs_out(&chain, "a", 100);
    assert_eq!(order(&chain), ["b", "c", "a"]);
    chain.at(3, 100);
    assert_eq!(ready_count(&chain), Reply::Ready(3));
    assert_eq!(next_call_goes_to(&chain), "b", "a is back behind b");
    chain.at(4, 200);
    runs_out(&chain, "b", 900);
    assert_eq!(next_call_goes_to(&chain), "c");
    assert_eq!(order(&chain), ["c", "a", "b"]);
    chain.at(5, 300);
    runs_out(&chain, "c", 900);
    assert_eq!(next_call_goes_to(&chain), "a", "its turn has come");
}

#[test]
fn two_accounts_limited_in_turn_never_take_the_calls_back_from_each_other() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    say(&chain, OWNER_KEY, OTHER, "b");
    assert_eq!(next_call_goes_to(&chain), "a");
    for (round, in_use, other) in [(1, "a", "b"), (2, "b", "a"), (3, "a", "b")] {
        chain.at(2 * round, 1_000 * round);
        runs_out(&chain, in_use, 1_000 * round + 100);
        assert_eq!(next_call_goes_to(&chain), other);
        chain.at(2 * round + 1, 1_000 * round + 100);
        assert_eq!(ready_count(&chain), Reply::Ready(2));
        assert_eq!(next_call_goes_to(&chain), other);
    }
}

#[test]
fn a_call_that_passes_an_account_over_sends_it_to_the_end_of_the_order() {
    let chain = three();
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let key = ("anthropic".to_owned(), "a".to_owned());
    LIMITS.put(&ctx, &key, &100);
    assert_eq!(order(&chain), ["a", "b", "c"]);
    assert_eq!(next_call_goes_to(&chain), "b");
    assert_eq!(order(&chain), ["b", "c", "a"]);
    chain.at(2, 100);
    assert_eq!(next_call_goes_to(&chain), "b");
}

#[test]
fn an_account_whose_window_fills_goes_to_the_end_before_a_call_is_refused() {
    let chain = three();
    chain.at(2, 10);
    let full = window("five_hour", 1_000_000, 100);
    report(&chain, NODE, "a", vec![full]);
    assert_eq!(order(&chain), ["b", "c", "a"]);
    chain.at(3, 100);
    assert_eq!(next_call_goes_to(&chain), "b");
}

#[test]
fn an_account_whose_node_went_away_and_came_back_waits_its_turn() {
    let chain = three();
    assert_eq!(next_call_goes_to(&chain), "a");
    unplaced(&chain, NODE);
    lost(&chain, NODE).unwrap();
    assert_eq!(order(&chain), ["b", "c", "a"]);
    placed_by_the_vote(&chain, &NODE);
    assert_eq!(ready_count(&chain), Reply::Ready(3));
    assert_eq!(next_call_goes_to(&chain), "b");
}

#[test]
fn an_account_its_provider_refused_waits_its_turn_once_it_is_added_again() {
    let chain = three();
    assert_eq!(next_call_goes_to(&chain), "a");
    chain.at(2, 0);
    let why = "the model answered 403".to_owned();
    let refused = on_attempt(&chain, 1, Report::Refused { why });
    node_says(&chain, NODE, &refused).unwrap();
    say(&chain, OWNER_KEY, NODE, "a");
    assert_eq!(ready_count(&chain), Reply::Ready(3));
    assert_eq!(next_call_goes_to(&chain), "b");
    assert_eq!(order(&chain), ["b", "c", "a"]);
}

#[test]
fn a_call_only_a_limited_account_can_take_moves_none() {
    let chain = chain();
    both_limited_and_the_soonest_asked(&chain);
    chain.at(4, 0);
    runs_out(&chain, "b", 300_000);
    assert_eq!(order(&chain), ["b", "a"]);
    assert_eq!(next_call_goes_to(&chain), "a", "its limit ends first");
    assert_eq!(order(&chain), ["b", "a"], "neither can answer yet");
    chain.at(5, 200_000);
    assert_eq!(next_call_goes_to(&chain), "a");
    assert_eq!(order(&chain), ["a", "b"]);
}

#[test]
fn an_owner_moves_an_account_back_ahead_and_it_stays_there_only_if_it_can_answer() {
    let mut chain = chain();
    let group = owners_group(&mut chain);
    let vote = Origin::Program("valset".into());
    let named = ownership::Op::NameOwners { group };
    chain.submit(vote, ownership::PROGRAM, &named).unwrap();
    say(&chain, OWNER_KEY, NODE, "a");
    say(&chain, OWNER_KEY, OTHER, "b");
    assert_eq!(next_call_goes_to(&chain), "a");
    chain.at(2, 0);
    runs_out(&chain, "a", 100);
    move_as(&chain, OWNER_KEY, "a", 0).unwrap();
    assert_eq!(next_call_goes_to(&chain), "b");
    assert_eq!(order(&chain), ["b", "a"], "a cannot answer yet");
    chain.at(3, 100);
    move_as(&chain, OWNER_KEY, "a", 0).unwrap();
    assert_eq!(next_call_goes_to(&chain), "a");
    assert_eq!(order(&chain), ["a", "b"]);
}
