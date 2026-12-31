//! What the network tells every agent stands in the system prompt a conversation begins with, and a
//! change of it reaches the conversation as the lines that changed.
use super::*;

pub(super) const ROOT: &str = "/home/Ada/network";
const NETWORK: &str = "## Network\nA test network.";

pub(super) fn posts(chain: &MockChain, thread: u64) -> Vec<String> {
    let heard = frames(chain, thread).into_iter().chain(held(chain, thread));
    heard
        .filter(Body::heard_input)
        .map(|body| body.text())
        .collect()
}

fn told(chain: &MockChain, thread: u64, words: &str) -> usize {
    let posts = posts(chain, thread);
    posts.iter().filter(|text| text.contains(words)).count()
}

pub(super) fn system(chain: &MockChain) -> String {
    let (request, _) = open_request(chain);
    let asked = provider_body(chain, &request);
    let blocks = asked["system"].as_array().unwrap().iter();
    let texts: Vec<&str> = blocks
        .map(|block| block["text"].as_str().unwrap())
        .collect();
    texts.join("\n")
}

pub(super) fn says_hi(chain: &MockChain, height: u64) {
    chain.at(height, 0);
    let done = json!([{ "type": "text", "text": "Hi." }]);
    model_says(chain, done, "end_turn");
}

fn named(chain: &MockChain, root: &str) -> Result<Vec<u8>, Error> {
    let vote = Origin::Program(::program::MockHost::role(abi::role::VALIDATORS));
    chain.submit(vote, harness(), &Op::SetContext { root: root.into() })
}

pub(super) fn told_of_a_network(chain: &MockChain) {
    let manifest = "[[section]]\nname = \"Network\"\nfile = \"network.md\"\n";
    commit(chain, ADA, &format!("{ROOT}/context.toml"), manifest);
    commit(chain, ADA, &format!("{ROOT}/network.md"), "A test network.");
    named(chain, ROOT).unwrap();
}

#[test]
fn a_conversation_begins_with_the_whole_context_and_is_told_only_what_changed() {
    let world = world();
    let chain = &world.chain;
    let set = Op::SetContext { root: ROOT.into() };
    let refused = chain.submit(signed(ADA), harness(), &set);
    assert!(
        refused.is_err(),
        "an account that holds no name sets no context"
    );
    told_of_a_network(chain);
    let thread = world.opened("m1", "hello", Some(WINDOW));
    let began_with = system(chain);
    assert!(began_with.contains(NETWORK), "{began_with}");
    assert_eq!(posts(chain, thread).len(), 1, "the message alone");
    says_hi(chain, 3);
    let network = format!("{ROOT}/network.md");
    commit(chain, ADA, &network, "A changed network.");
    chain.at(4, 0);
    world.mention("m2", "again");
    assert_eq!(system(chain), began_with, "what the provider cached stands");
    assert_eq!(told(chain, thread, "A changed network."), 1);
    assert_eq!(told(chain, thread, "## Network"), 0, "its line alone");
}

#[test]
fn a_root_that_files_takes_as_no_path_is_refused_and_the_context_stays() {
    let world = world();
    let chain = &world.chain;
    told_of_a_network(chain);
    for root in ["/", "/shared//net", "/shared/../net", "shared/net"] {
        assert!(named(chain, root).is_err(), "{root}");
    }
    world.opened("m1", "hello", Some(WINDOW));
    assert!(system(chain).contains(NETWORK));
}

#[test]
fn a_section_that_names_its_file_by_its_whole_path_is_told() {
    let world = world();
    let chain = &world.chain;
    told_of_a_network(chain);
    let whole = format!("[[section]]\nname = \"Network\"\nfile = \"{ROOT}/network.md\"\n");
    commit(chain, ADA, &format!("{ROOT}/context.toml"), &whole);
    world.opened("m1", "hello", Some(WINDOW));
    assert!(system(chain).contains(NETWORK));
}

#[test]
fn a_conversation_told_it_all_reads_the_context_kept_no_more_until_it_changes() {
    use crate::network_context::CONTEXT_KEPT;
    let world = world();
    let chain = &world.chain;
    told_of_a_network(chain);
    let thread = world.opened("m1", "hello", Some(WINDOW));
    {
        let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
        let network = "network".to_owned();
        let mut kept = CONTEXT_KEPT.get(&ctx, &network).unwrap().unwrap();
        kept.pieces.clear();
        CONTEXT_KEPT.put(&ctx, &network, &kept);
    }
    says_hi(chain, 3);
    chain.at(4, 0);
    world.mention("m2", "again");
    assert_eq!(posts(chain, thread).len(), 2, "the messages alone");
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
    named(chain, ROOT).unwrap();
    let suspend = || identity::Op::Suspend { account: twin };
    identity_op(chain, ADA, suspend()).unwrap();
    let thread = world.opened("m1", "hello", Some(WINDOW));
    let entry = format!("- Twin (account {twin}): twins.");
    let began_with = system(chain);
    let scouts = format!("- Scout (account {scout}): scouts.");
    assert!(began_with.contains(&scouts), "{began_with}");
    assert!(
        !began_with.contains(&entry),
        "a suspended agent is left out"
    );
    says_hi(chain, 3);
    let resume = identity::Op::Resume { account: twin };
    identity_op(chain, ADA, resume).unwrap();
    chain.at(4, 0);
    world.mention("m2", "again");
    assert_eq!(told(chain, thread, &entry), 1);
    says_hi(chain, 5);
    identity_op(chain, ADA, suspend()).unwrap();
    chain.at(6, 0);
    world.mention("m3", "once more");
    assert_eq!(told(chain, thread, &entry), 1);
    let restored = "harness system-restored";
    assert_eq!(told(chain, thread, restored), 1, "it reads as it began");
}
