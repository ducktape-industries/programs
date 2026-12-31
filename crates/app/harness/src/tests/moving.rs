//! A conversation whose account gives way to another: a long one is summarized by the account that
//! holds it and goes to the next as that summary, a short one stays as long as it is held.
use super::accounts::{answer_headers, offered, replied, turn_open};
use super::conversations::names_owners;
use super::idle_compaction::{BLOCK_MS, first_ask};
use super::schedule::schemed;
use super::*;

const LONG: u64 = 250_000;
const RESTING: u64 = 150_000;
const SHORT: u64 = 50_000;

#[derive(Debug, PartialEq)]
struct Next {
    target: String,
    account: String,
    held_by: Option<String>,
}

fn next(target: &str, account: &str, held_by: Option<&str>) -> Next {
    Next {
        target: target.to_owned(),
        account: account.to_owned(),
        held_by: held_by.map(str::to_owned),
    }
}

fn asked_next(chain: &MockChain) -> Next {
    let (call, head) = open_request(chain);
    let held_by = model_wire::budget::account(&head.headers);
    next(path(&head), &call.ask.account, held_by)
}

fn says(chain: &MockChain, thread: u64, account: &str, context: u64) {
    let (request, _) = turn_open(chain, thread);
    let said = vec![model_wire::Block::Text {
        text: "Noted.".into(),
        citations: Vec::new(),
    }];
    let usage = model_wire::Usage {
        input: context,
        output: 5,
        cache_read: 0,
        cache_write: 0,
    };
    replied(chain, &request, said, usage, answer_headers(account));
}

fn held_by_a(mut world: World, context: u64) -> (World, u64) {
    offered(&mut world, &["a", "b"]);
    names_owners(&world, vec![world.ada]);
    let thread = world.mention("m1", "remember the plan");
    let chain = &world.chain;
    chain.at(2, 2 * BLOCK_MS);
    learn(chain, Some(1_000_000));
    chain.at(3, 3 * BLOCK_MS);
    assert_eq!(asked_next(chain), next(model_wire::TURN, "a", None));
    says(chain, thread, "a", context);
    chain.at(5, 5 * BLOCK_MS);
    assert_eq!(thread_row(chain, thread).asking, Asking::Idle);
    (world, thread)
}

fn puts_b_first(world: &World) {
    let first = model::Op::Order {
        provider: SERVICE.into(),
        name: "b".into(),
        at: 0,
    };
    let chain = &world.chain;
    chain.submit(signed(ADA), model::PROGRAM, &first).unwrap();
}

#[test]
fn a_long_conversation_is_summarized_where_it_is_held_and_then_goes_to_the_next_account() {
    let (world, _) = held_by_a(world(), LONG);
    let chain = &world.chain;
    puts_b_first(&world);
    world.agent_mention("m2", "carry on");
    let summary = next(model_wire::SUMMARY, "a", Some("a"));
    assert_eq!(asked_next(chain), summary);
    chain.at(6, 6 * BLOCK_MS);
    summarized(chain, "The plan stands.");
    assert_eq!(asked_next(chain), next(model_wire::TURN, "b", None));
}

#[test]
fn a_long_conversation_whose_account_stays_first_is_not_summarized() {
    let (world, _) = held_by_a(world(), LONG);
    world.agent_mention("m2", "carry on");
    let turn = next(model_wire::TURN, "a", Some("a"));
    assert_eq!(asked_next(&world.chain), turn);
}

#[test]
fn a_person_is_answered_where_the_conversation_is_held_before_it_is_summarized() {
    let (world, thread) = held_by_a(world(), LONG);
    let chain = &world.chain;
    puts_b_first(&world);
    world.mention("m2", "and now?");
    assert_eq!(asked_next(chain), next(model_wire::TURN, "a", Some("a")));
    chain.at(6, 6 * BLOCK_MS);
    says(chain, thread, "a", LONG);
    world.agent_mention("m3", "carry on");
    let summary = next(model_wire::SUMMARY, "a", Some("a"));
    assert_eq!(asked_next(chain), summary);
}

#[test]
fn a_short_conversation_stays_with_the_account_that_holds_it_until_that_forgets_it() {
    let (world, thread) = held_by_a(world(), SHORT);
    let chain = &world.chain;
    puts_b_first(&world);
    world.agent_mention("m2", "carry on");
    assert_eq!(asked_next(chain), next(model_wire::TURN, "a", Some("a")));
    chain.at(6, 6 * BLOCK_MS);
    says(chain, thread, "a", SHORT);
    chain.at(200, 200 * BLOCK_MS);
    world.agent_mention("m3", "carry on");
    assert_eq!(asked_next(chain), next(model_wire::TURN, "b", None));
}

#[test]
fn a_conversation_at_rest_is_summarized_where_it_is_held_and_left_as_it_is_once_nobody_holds_it() {
    let (held, _) = held_by_a(schemed(), RESTING);
    puts_b_first(&held);
    first_ask(&held.chain, 6, 200).expect("it is summarized within the hour");
    let summary = next(model_wire::SUMMARY, "a", Some("a"));
    assert_eq!(asked_next(&held.chain), summary);

    let (left, _) = held_by_a(schemed(), RESTING);
    holds_account(&left.chain, SERVICE, "a", true);
    assert_eq!(first_ask(&left.chain, 6, 400), None);
}
