//! A conversation told the network's context as an input, before its system prompt carried it, hears none
//! of it again: at its next call, after the walk, and with a prompt from when its own words stood
//! further up.
use super::network_context::{ROOT, posts, says_hi, system, told_of_a_network};
use super::*;
use crate::context_told_before::TOLD;
use crate::kept_system::{KEPT, KeptSystem};
use crate::network_context::CONTEXT_KEPT;
use crate::prepared::PREPARED_CONTEXT;

const NETWORK: &str = "A test network.";
const CHANGED: &str = "harness system-changed";

fn as_the_code_before_left_it(chain: &MockChain, thread: u64, moves: fn(&mut Vec<String>)) {
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let kept = KEPT.get(&ctx, &thread).unwrap().unwrap();
    let mut sent = kept.sent.clone();
    sent.retain(|block| !block.contains(NETWORK));
    assert_eq!(sent.len() + 1, kept.sent.len());
    moves(&mut sent);
    KEPT.put(&ctx, &thread, &KeptSystem { sent, ..kept })
        .unwrap();
    let told = CONTEXT_KEPT.get(&ctx, &"network".to_owned()).unwrap();
    TOLD.put(&ctx, &thread, &told.unwrap());
    PREPARED_CONTEXT.remove(&ctx, &thread);
}

fn told_with_its_prompt(chain: &MockChain, thread: u64) -> Option<bool> {
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let kept = KEPT.get(&ctx, &thread).unwrap()?;
    let told = kept.told.unwrap_or(kept.sent);
    Some(told.iter().any(|block| block.contains(NETWORK)))
}

fn is_told_apart(chain: &MockChain, thread: u64) -> bool {
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    TOLD.get(&ctx, &thread).unwrap().is_some()
}

fn at_rest(world: &World) -> u64 {
    let chain = &world.chain;
    told_of_a_network(chain);
    let thread = world.opened("m1", "hello", Some(WINDOW));
    says_hi(chain, 3);
    thread
}

fn hears_only_what_changes(world: &World, thread: u64) {
    let chain = &world.chain;
    chain.at(4, 0);
    world.mention("m2", "again");
    assert!(!system(chain).contains(NETWORK), "its prompt stands");
    assert_eq!(posts(chain, thread).len(), 2, "the messages alone");
    assert!(!is_told_apart(chain, thread));
    says_hi(chain, 5);
    let network = format!("{ROOT}/network.md");
    commit(chain, ADA, &network, "A changed network.");
    chain.at(6, 0);
    world.mention("m3", "once more");
    let heard = posts(chain, thread);
    let told: Vec<&String> = heard
        .iter()
        .filter(|text| text.starts_with(CHANGED))
        .collect();
    let [told] = told[..] else {
        panic!("{heard:?}")
    };
    assert!(told.contains("A changed network."), "{told}");
    assert!(!told.contains("## Network"), "its line alone: {told}");
}

#[test]
fn a_conversation_told_it_as_an_input_hears_none_of_it_again_at_its_next_call() {
    let world = world();
    let thread = at_rest(&world);
    as_the_code_before_left_it(&world.chain, thread, |_| ());
    hears_only_what_changes(&world, thread);
}

#[test]
fn a_conversation_the_walk_reached_first_hears_none_of_it_again() {
    let world = world();
    let thread = at_rest(&world);
    as_the_code_before_left_it(&world.chain, thread, |_| ());
    upgraded(&world.chain);
    assert!(!is_told_apart(&world.chain, thread));
    assert_eq!(told_with_its_prompt(&world.chain, thread), Some(true));
    hears_only_what_changes(&world, thread);
}

#[test]
fn what_a_closed_conversation_was_told_goes_and_its_prompt_stands() {
    let world = world();
    let chain = &world.chain;
    let thread = at_rest(&world);
    as_the_code_before_left_it(chain, thread, |_| ());
    chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread })
        .unwrap();
    let before = told_with_its_prompt(chain, thread);
    upgraded(chain);
    assert!(!is_told_apart(chain, thread));
    assert_eq!(told_with_its_prompt(chain, thread), before);
}

#[test]
fn a_prompt_whose_own_words_stood_further_up_tells_that_they_moved_and_no_more() {
    let world = world();
    let chain = &world.chain;
    let thread = at_rest(&world);
    as_the_code_before_left_it(chain, thread, |sent| {
        let own = sent.pop().unwrap();
        sent.insert(0, own);
    });
    chain.at(4, 0);
    world.mention("m2", "again");
    let heard = posts(chain, thread);
    let [_, _, told] = &heard[..] else {
        panic!("{heard:?}")
    };
    assert!(told.starts_with(CHANGED), "{told}");
    assert!(told.contains("- Conversation: "), "{told}");
    assert!(!told.contains("## Network"), "{told}");
}
