//! A mention does not subscribe its author's later posts.
use super::*;

fn posts(chain: &MockChain, thread: u64) -> Vec<String> {
    frames(chain, thread)
        .into_iter()
        .chain(held(chain, thread))
        .filter_map(|body| match body {
            body if body.heard_input() => Some(body.text()),
            _ => None,
        })
        .collect()
}

fn heard_of(chain: &MockChain, thread: u64, words: &str) -> Vec<String> {
    let posts = posts(chain, thread).into_iter();
    posts.filter(|text| text.contains(words)).collect()
}

#[test]
fn a_mention_does_not_make_the_authors_later_posts_reach_the_agent() {
    let world = world();
    let thread = world.opened("m1", "the operator is fixing the bridge", Some(WINDOW));
    let before = posts(&world.chain, thread);
    assert!(before.iter().any(|text| text.contains("fixing the bridge")));
    world.post(ADA, "general", "a2", "an unaddressed follow-up");
    assert_eq!(posts(&world.chain, thread), before);
    world.post(
        ADA,
        "general",
        "a3",
        &format!("<@{}> an explicit follow-up", world.agent),
    );
    assert_eq!(
        heard_of(&world.chain, thread, "an explicit follow-up").len(),
        1
    );
}
