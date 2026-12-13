//! The turn a post passes, as harness decides it from each post conversations tells it: an agent's
//! word with no tag hands it to no one, in a direct room as in any other, and its tag hands it on;
//! before harness watches posts, a post's relations hear it in its place, once.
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

fn heard_saying(chain: &MockChain, thread: u64, said: &str) -> usize {
    frames(chain, thread)
        .into_iter()
        .chain(held(chain, thread))
        .filter(|body| body.heard_input() && body.text().ends_with(said))
        .count()
}

#[test]
fn before_harness_watches_posts_a_posts_relations_hear_it_once_and_after_only_its_post_does() {
    let world = world();
    let chain = &world.chain;
    let id = harness();
    let unwatch = ::conversations::Op::WatchPosts {
        deliver: Vec::new(),
    };
    let as_harness = ::program::Origin::Program(id.clone());
    chain
        .submit(as_harness, ::conversations::PROGRAM, &unwatch)
        .unwrap();
    {
        let ctx = chain.host(&id).exec(chain.env(&id));
        ctx.delete(b"taken-over".to_vec());
    }
    let thread = world.mention("m1", "before the switch");
    assert_eq!(heard_saying(chain, thread, "before the switch"), 1);
    chain
        .submit(signed(ADA), &id, &Op::TakeOverTurns { limit: 50 })
        .unwrap();
    for height in 2..16 {
        chain.at(height, 0);
    }
    let after = format!("<@{}> after the switch", world.agent);
    world.post(ADA, "general", "m2", &after);
    assert_eq!(heard_saying(chain, thread, "after the switch"), 1);
    let ctx = chain.host(&id).exec(chain.env(&id));
    let bridged = crate::take_over::BRIDGED.range(&ctx, &PageRequest::every());
    assert!(bridged.unwrap().items.is_empty(), "the stream let them go");
}
