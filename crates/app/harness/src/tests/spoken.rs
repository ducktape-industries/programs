//! `SpeakFor`: an agent's manager has it say words written beforehand, and no model is asked for them.
use super::*;

const WORDS: &str = "Hello, I'm Scout. Write here when something is missing.";

fn speaks(
    world: &World,
    key: &[u8],
    room: &str,
    id: &str,
    text: &str,
) -> Result<Vec<u8>, ::program::Error> {
    let op = Op::SpeakFor {
        agent: world.agent,
        at: ::resource_trait::Address::of(chat::room(room)),
        id: id.into(),
        text: text.into(),
    };
    world.chain.submit(signed(key), PROGRAM, &op)
}

fn said(world: &World, id: &str) -> Option<::conversations::MsgRow> {
    let asked = ::conversations::Query::MessageById {
        message_id: format!("said-for-{}-{id}", world.agent),
    };
    let ::conversations::Reply::Message(row) =
        world.chain.query(::conversations::PROGRAM, &asked).unwrap()
    else {
        panic!("a message answers as one")
    };
    row
}

fn quoted_beside(chain: &MockChain, thread: u64) -> Vec<Option<(Principal, String)>> {
    let heard = frames(chain, thread).into_iter();
    let heard = heard.filter_map(|body| match body {
        Body::Heard { items } => Some(items),
        _ => None,
    });
    let quoted = heard.flatten().map(|told| told.envelope.names);
    quoted
        .map(|named| named.map(|named| (named.author, named.text)))
        .collect()
}

#[test]
fn an_agent_says_its_managers_words_with_no_model_and_hears_them_with_the_answer_to_them() {
    let world = world();
    let chain = &world.chain;
    speaks(&world, ADA, "general", "welcome", WORDS).unwrap();

    let row = said(&world, "welcome").expect("it stands");
    assert_eq!(row.author, Principal::Account(world.agent));
    assert_eq!(row.text, WORDS);
    chain.at(2, 0);
    assert!(called(chain).is_empty(), "no model is asked");

    world.post_owing(ADA, "general", "m1", "A page for our bookings, please.");
    chain.at(3, 0);
    learn(chain, Some(WINDOW));
    let sent = Value::Array(sent_messages(chain)).to_string();
    let answered = sent.find("A page for our bookings").expect("it is asked");
    let own = sent.find(WORDS).expect("its model reads what it said");
    assert!(answered < own, "{sent}");
    let own = (Principal::Account(world.agent), WORDS.to_owned());
    assert_eq!(quoted_beside(chain, world.threads()[0].id), [Some(own)]);
}

#[test]
fn a_tag_in_the_thread_under_its_managers_words_brings_them_and_an_ordinary_one_nothing() {
    let world = world();
    let chain = &world.chain;
    speaks(&world, ADA, "general", "welcome", WORDS).unwrap();
    super::handoff::said_in_thread(&world, ADA, 1, "m1", &world.asks("a page, please"));
    chain.at(2, 0);
    let own = (Principal::Account(world.agent), WORDS.to_owned());
    assert_eq!(quoted_beside(chain, world.threads()[0].id), [Some(own)]);

    let world = super::world();
    world.post_owing(ADA, "general", "m1", &world.asks("a page, please"));
    world.chain.at(2, 0);
    assert_eq!(quoted_beside(&world.chain, world.threads()[0].id), [None]);
}

#[test]
fn words_sent_twice_are_said_once_and_only_who_manages_the_agent_has_it_speak() {
    let world = world();
    speaks(&world, ADA, "general", "welcome", WORDS).unwrap();
    let again = speaks(&world, ADA, "general", "welcome", WORDS).unwrap_err();
    assert_eq!(again.code, code::ALREADY_EXISTS, "{}", again.message);

    let another = speaks(&world, BO, "general", "theirs", WORDS).unwrap_err();
    assert_eq!(another.code, code::UNAUTHORIZED, "{}", another.message);
    let nothing = speaks(&world, ADA, "general", "blank", "  ").unwrap_err();
    assert!(nothing.message.contains("carries text"), "{nothing:?}");
    assert!(speaks(&world, ADA, "no-such-room", "lost", WORDS).is_err());
    for id in ["theirs", "blank", "lost"] {
        assert_eq!(said(&world, id), None);
    }
}
