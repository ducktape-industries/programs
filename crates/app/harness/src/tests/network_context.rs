use super::*;

const ROOT: &str = "/home/Ada/network";

fn posts(chain: &MockChain, thread: u64) -> Vec<String> {
    frames(chain, thread)
        .into_iter()
        .chain(held(chain, thread))
        .filter_map(|body| match body {
            Body::Post { text, .. } => Some(text),
            _ => None,
        })
        .collect()
}

fn told(chain: &MockChain, thread: u64, words: &str) -> usize {
    posts(chain, thread)
        .iter()
        .filter(|text| text.contains(words))
        .count()
}

#[test]
fn a_conversation_is_told_the_network_context_whole_then_only_what_changed() {
    let world = world();
    let chain = &world.chain;
    let manifest = "[[section]]\nname = \"Network\"\nfile = \"network.md\"\n";
    commit(chain, ADA, &format!("{ROOT}/context.toml"), manifest);
    commit(chain, ADA, &format!("{ROOT}/network.md"), "A test network.");
    let set = Op::SetContext { root: ROOT.into() };
    let refused = chain.submit(signed(ADA), harness(), &set);
    assert!(
        refused.is_err(),
        "an account that holds no name sets no context"
    );
    let vote = Origin::Program(::program::MockHost::role(abi::role::VALIDATORS));
    chain.submit(vote, harness(), &set).unwrap();
    let thread = world.opened("m1", "hello", Some(WINDOW));
    assert_eq!(told(chain, thread, "## Network\nA test network."), 1);
    chain.at(3, 0);
    let done = json!([{ "type": "text", "text": "Hi." }]);
    model_says(chain, done, "end_turn");
    commit(
        chain,
        ADA,
        &format!("{ROOT}/network.md"),
        "A changed network.",
    );
    chain.at(4, 0);
    world.mention("m2", "again");
    assert_eq!(
        told(chain, thread, "## Network now reads:\nA changed network."),
        1
    );
    assert_eq!(told(chain, thread, "A test network."), 1, "told whole once");
}
