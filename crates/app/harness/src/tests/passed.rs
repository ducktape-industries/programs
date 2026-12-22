//! The turn a post passes, as harness decides it from each post the subscriptions role hands it: an
//! agent's word with no tag hands it to no one, in a direct room as in any other, and its tag hands
//! it on; a harness subscribed to no post hears none until it registers again.
use super::*;

fn agent(world: &World, name: &str) -> AccountNumber {
    let create = identity::Op::CreateAgent { name: name.into() };
    let made = number(identity_op(&world.chain, ADA, create).unwrap());
    scripted(&world.chain, made, CONFIG);
    made
}

fn threads_of(chain: &MockChain, agent: AccountNumber) -> Vec<ThreadRow> {
    let asked = Query::Threads {
        agent,
        page: PageRequest::every(),
    };
    let Reply::Threads(page) = chain.query(&harness(), &asked).unwrap() else {
        panic!("harness answers an agent's conversations")
    };
    page.items
}

#[test]
fn an_agents_untagged_word_hands_the_turn_to_no_one_and_its_tag_to_the_agent_it_names() {
    let world = world();
    let chain = &world.chain;
    let chief = agent(&world, "Chief");
    let key = key_of(world.agent);
    let open = chat::Op::CreateDmChannel {
        counterpart: chief,
        name: "chief".into(),
    };
    chain.submit(signed(&key), chat::PROGRAM, &open).unwrap();
    let direct = chat::dm_channel_id(world.agent, chief);
    world.post_owing(&key, &direct, "d1", "done, nothing more from me");
    world.post_owing(&key, "general", "g1", "done here too");
    assert!(
        threads_of(chain, chief).is_empty(),
        "an agent's untagged word wakes no one, its direct room's peer included"
    );
    world.post_owing(&key, &direct, "d2", &format!("<@{chief}> over to you"));
    let taken = threads_of(chain, chief);
    let [taken] = &taken[..] else {
        panic!("{taken:?}")
    };
    assert!(!taken.closed);
}

#[test]
fn a_harness_subscribed_to_no_post_hears_a_tag_only_once_it_registers_again() {
    let world = world();
    let chain = &world.chain;
    let id = harness();
    let unsubscribe = ::subscriptions_contract::Op::Unsubscribe {
        address: ducklink::path(::conversations::PROGRAM, &[]).unwrap(),
    };
    let as_harness = ::program::Origin::Program(id.clone());
    chain
        .submit(as_harness, ::subscriptions::PROGRAM, &unsubscribe)
        .unwrap();
    let before = world.threads().len();
    let unheard = format!("<@{}> are you there", world.agent);
    world.post_owing(ADA, "general", "m1", &unheard);
    assert_eq!(
        world.threads().len(),
        before,
        "a Set runs no init, so the subscriptions role hands this harness no post"
    );
    let anyone = key_of(world.agent);
    chain.submit(signed(&anyone), &id, &Op::Register).unwrap();
    let heard = format!("<@{}> and now", world.agent);
    world.post_owing(ADA, "general", "m2", &heard);
    assert_eq!(world.threads().len(), before + 1);
}

#[test]
fn what_the_subscriptions_role_hands_harness_is_announced() {
    let activity = subscriptions_contract::Announcement {
        n: 1,
        addresses: Vec::new(),
        kind: String::new(),
        by: None,
        height: 0,
        text: String::new(),
        settles: false,
        asks: false,
        closed: false,
        related: Vec::new(),
        event: Vec::new(),
    };
    let handed = abi::encode(&Op::Announced(activity));
    assert_eq!(handed[..1], crate::announced_as());
}
