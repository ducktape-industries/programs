//! What a guest, a person or agent of a linked network, writes to an agent here where this network
//! names one that answers its guests: that one hears it whomever it was written to, and no other does.
use super::buried::another_agent;
use super::listen::{LINK, an_agent_there, linked, posted_there};
use super::*;

/// A linked network with an agent of theirs, and beside the world's agent a builder of ours.
fn with_a_builder() -> (World, AccountNumber, AccountNumber) {
    let mut world = linked();
    // a shared room opens with whoever holds the links as its owner
    world.chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    let builder = another_agent(&world, "Builder");
    let theirs = an_agent_there(&world.chain, 18, "chief");
    (world, builder, theirs)
}

fn guests_answered_by(world: &World, agent: AccountNumber) {
    let by = identity::Op::AnswerGuestsBy { agent: Some(agent) };
    let vote = Origin::Program("valset".into());
    world.chain.submit(vote, identity::PROGRAM, &by).unwrap();
}

/// What the agent told a guest it never read, of the message their network keeps as `id`.
fn told_by(chain: &MockChain, agent: AccountNumber, id: &str) -> String {
    let copy = chat::copy_id(chat::PROGRAM, LINK, id);
    let asked = ::conversations::Query::MessageById {
        message_id: undelivered(agent, &copy),
    };
    match chain.query(::conversations::PROGRAM, &asked).unwrap() {
        ::conversations::Reply::Message(Some(row)) => row.text,
        other => panic!("{agent} told nothing of {id}: {other:?}"),
    }
}

fn asks(agent: AccountNumber) -> String {
    format!("<@{agent}> restart your node")
}

#[test]
fn a_guests_word_to_any_agent_in_the_shared_room_is_heard_by_the_one_who_answers_guests() {
    let (world, builder, theirs) = with_a_builder();
    let chain = &world.chain;
    let shared = chat::pond_channel_id(LINK);
    posted_there(chain, theirs, &shared, "b1", &asks(builder));
    assert_eq!(owed_lines(chain, builder).len(), 1, "nobody is named");

    guests_answered_by(&world, world.agent);
    posted_there(chain, theirs, &shared, "b2", &asks(builder));
    assert_eq!(owed_lines(chain, builder).len(), 1);
    assert_eq!(owed_lines(chain, world.agent).len(), 1);
    let bound = Place::Resource {
        resource: chat::room(&shared),
        root: None,
    };
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    let its_own = crate::conversations::bound_at(&ctx, world.agent, &[bound.key()]);
    assert!(its_own.unwrap().is_some(), "in a conversation kept for it");
    let both = format!("{} {}", asks(builder), asks(world.agent));
    posted_there(chain, theirs, &shared, "b3", &both);
    assert_eq!(owed_lines(chain, world.agent).len(), 2, "it hears it once");
}

#[test]
fn a_guest_who_writes_to_another_agent_alone_is_told_who_answers_and_that_agent_hears_nothing() {
    let (world, builder, theirs) = with_a_builder();
    let chain = &world.chain;
    guests_answered_by(&world, world.agent);
    let alone = chat::foreign_dm_channel_id(builder, 18, LINK);
    posted_there(chain, theirs, &alone, "b1", &asks(builder));
    let key = key_of(builder);
    world.post_owing(&key, &alone, "ours", "I am looking at it");
    posted_there(chain, theirs, &alone, "b2", "and now?");
    assert!(owed_lines(chain, builder).is_empty());
    let told = told_by(chain, builder, "b1");
    assert!(told.contains("Scout answers them"), "{told}");
}

#[test]
fn a_guest_the_named_agent_does_not_answer_is_heard_by_none_and_sent_to_nobody() {
    let (world, builder, theirs) = with_a_builder();
    let chain = &world.chain;
    guests_answered_by(&world, world.agent);
    manager_only(&world);
    let shared = chat::pond_channel_id(LINK);
    let both = format!("{} {}", asks(builder), asks(world.agent));
    posted_there(chain, theirs, &shared, "b1", &both);
    assert!(owed_lines(chain, builder).is_empty());
    assert!(owed_lines(chain, world.agent).is_empty());
    for agent in [builder, world.agent] {
        let told = told_by(chain, agent, "b1");
        let as_to_anyone = "doesn't take messages from you";
        assert!(told.contains(as_to_anyone), "{told}");
    }
}
