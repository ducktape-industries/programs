use super::*;

pub(super) const ROOT: &str = "/home/Ada/network";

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

fn told(chain: &MockChain, thread: u64, words: &str) -> usize {
    posts(chain, thread)
        .iter()
        .filter(|text| text.contains(words))
        .count()
}

pub(super) fn told_of_a_network(chain: &MockChain) {
    let manifest = "[[section]]\nname = \"Network\"\nfile = \"network.md\"\n";
    commit(chain, ADA, &format!("{ROOT}/context.toml"), manifest);
    commit(chain, ADA, &format!("{ROOT}/network.md"), "A test network.");
    let vote = Origin::Program(::program::MockHost::role(abi::role::VALIDATORS));
    let set = Op::SetContext { root: ROOT.into() };
    chain.submit(vote, harness(), &set).unwrap();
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

#[test]
fn a_root_that_files_takes_as_no_path_is_refused_and_the_context_stays() {
    let world = world();
    let chain = &world.chain;
    told_of_a_network(chain);
    for root in ["/", "/shared//net", "/shared/../net", "shared/net"] {
        let vote = Origin::Program(::program::MockHost::role(abi::role::VALIDATORS));
        let set = Op::SetContext { root: root.into() };
        assert!(chain.submit(vote, harness(), &set).is_err(), "{root}");
    }
    let thread = world.opened("m1", "hello", Some(WINDOW));
    assert_eq!(told(chain, thread, "## Network\nA test network."), 1);
}

#[test]
fn a_section_that_names_its_file_by_its_whole_path_is_told() {
    let world = world();
    let chain = &world.chain;
    told_of_a_network(chain);
    let whole = format!("[[section]]\nname = \"Network\"\nfile = \"{ROOT}/network.md\"\n");
    commit(chain, ADA, &format!("{ROOT}/context.toml"), &whole);
    let thread = world.opened("m1", "hello", Some(WINDOW));
    assert_eq!(told(chain, thread, "## Network\nA test network."), 1);
}

#[test]
fn a_conversation_told_it_all_reads_the_context_kept_no_more_until_it_changes() {
    use crate::network_context::CONTEXT_KEPT;
    let world = world();
    let chain = &world.chain;
    told_of_a_network(chain);
    let thread = world.opened("m1", "hello", Some(WINDOW));
    let before = posts(chain, thread).len();
    {
        let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
        let network = "network".to_owned();
        let mut kept = CONTEXT_KEPT.get(&ctx, &network).unwrap().unwrap();
        kept.pieces.clear();
        CONTEXT_KEPT.put(&ctx, &network, &kept);
    }
    chain.at(3, 0);
    let done = json!([{ "type": "text", "text": "Hi." }]);
    model_says(chain, done, "end_turn");
    chain.at(4, 0);
    world.mention("m2", "again");
    assert_eq!(posts(chain, thread).len(), before + 1, "the message alone");
}

#[test]
fn a_suspended_agent_leaves_the_agents_section_and_comes_back_when_resumed() {
    let world = world();
    let chain = &world.chain;
    let manifest = "[[section]]\nname = \"Agents\"\nfolder = \"agents\"\n";
    commit(chain, ADA, &format!("{ROOT}/context.toml"), manifest);
    let create = identity::Op::CreateAgent {
        name: "Twin".into(),
    };
    let twin = number(identity_op(chain, ADA, create).unwrap());
    let scout = world.agent;
    commit(chain, ADA, &format!("{ROOT}/agents/{scout}.md"), "scouts.");
    commit(chain, ADA, &format!("{ROOT}/agents/{twin}.md"), "twins.");
    let vote = Origin::Program(::program::MockHost::role(abi::role::VALIDATORS));
    let set = Op::SetContext { root: ROOT.into() };
    chain.submit(vote, harness(), &set).unwrap();
    let suspend = || identity::Op::Suspend { account: twin };
    identity_op(chain, ADA, suspend()).unwrap();
    let thread = world.opened("m1", "hello", Some(WINDOW));
    let entry = format!("Twin (account {twin}): twins.");
    assert_eq!(
        told(
            chain,
            thread,
            &format!("- Scout (account {scout}): scouts.")
        ),
        1
    );
    assert_eq!(
        told(chain, thread, &entry),
        0,
        "a suspended agent is left out"
    );
    let done = json!([{ "type": "text", "text": "Hi." }]);
    chain.at(3, 0);
    model_says(chain, done.clone(), "end_turn");
    let resume = identity::Op::Resume { account: twin };
    identity_op(chain, ADA, resume).unwrap();
    chain.at(4, 0);
    world.mention("m2", "again");
    assert_eq!(told(chain, thread, &format!("- Agents: {entry}")), 1);
    chain.at(5, 0);
    model_says(chain, done, "end_turn");
    identity_op(chain, ADA, suspend()).unwrap();
    chain.at(6, 0);
    world.mention("m3", "once more");
    assert_eq!(
        told(chain, thread, &format!("- removed from Agents: {entry}")),
        1
    );
}
