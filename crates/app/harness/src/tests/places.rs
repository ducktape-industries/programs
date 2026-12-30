//! Where a conversation of an agent speaks and hears: a bound one in its own place alone, any other
//! outside the places bound to another, and an answer in a thread at the one that spoke there first.
//! What it writes for a room where another talks with people is `errands`'.
use super::buried::another_agent;
use super::schedule::{refused, schemed, succeeded, turn};
use super::*;

pub(super) fn channel(world: &World, id: &str) {
    channel_by(world, ADA, id);
}

/// A room where agents alone talk, made by the one it answers.
pub(super) fn agents_room(world: &World, id: &str) -> AccountNumber {
    let chief = another_agent(world, "Chief");
    channel_by(world, &key_of(chief), id);
    chief
}

fn channel_by(world: &World, key: &[u8], id: &str) {
    let create = chat::Op::CreateChannel {
        channel_id: id.into(),
        name: id.into(),
        post_policy: chat::PostPolicy::Open,
    };
    world
        .chain
        .submit(signed(key), chat::PROGRAM, &create)
        .unwrap();
}

pub(super) fn opened_at(world: &World, channel: &str) -> u64 {
    let open = Op::OpenThread {
        agent: world.agent,
        place: Place::Channel {
            channel: channel.into(),
        },
    };
    abi::decode(&world.chain.submit(signed(ADA), PROGRAM, &open).unwrap()).unwrap()
}

pub(super) fn renewed(world: &World) -> u64 {
    let new = Op::NewThread { agent: world.agent };
    abi::decode(&world.chain.submit(signed(ADA), PROGRAM, &new).unwrap()).unwrap()
}

fn opened_in_thread(world: &World, channel: &str, root: u64) -> u64 {
    let open = Op::OpenThread {
        agent: world.agent,
        place: Place::Thread {
            channel: channel.into(),
            root,
        },
    };
    abi::decode(&world.chain.submit(signed(ADA), PROGRAM, &open).unwrap()).unwrap()
}

pub(super) fn post(id: &str, channel: &str, thread: Option<u64>) -> Value {
    let anchor = match thread {
        Some(root) => json!([{ "kind": "message", "id": root.to_string() }]),
        None => json!([]),
    };
    let at = json!({ "resource": { "program": chat::PROGRAM, "kind": "room", "id": channel }, "anchor": anchor });
    let op = json!({ "post_text": { "at": at, "message_id": id, "text": "hi" } });
    json!({ "program": ::conversations::PROGRAM, "op": op })
}

#[test]
fn a_bound_conversation_posts_and_listens_in_its_own_place_alone() {
    let world = schemed();
    let chain = &world.chain;
    world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Hi." }]),
        "end_turn",
    );
    channel(&world, "ops");
    let ops = opened_at(&world, "ops");
    let ask = format!("<@{}> keep to ops", world.agent);
    world.post(ADA, "ops", "o1", &ask);
    let listen = json!({ "program": ::conversations::PROGRAM, "op": { "listen": { "resource": { "program": chat::PROGRAM, "kind": "room", "id": "general" }, "listening": true } } });
    turn(&world, 4, &[("n1", "network_call", listen)]);
    let words = refused(chain, ops, "n1");
    assert!(words.contains("bound to chat channel ops"), "{words}");
    agents_room(&world, "yard");
    let post = json!({ "post_text": { "at": { "resource": { "program": chat::PROGRAM, "kind": "room", "id": "yard" }, "anchor": [] }, "message_id": "b1", "text": "later" } });
    let booked = json!({ "program": ::conversations::PROGRAM, "op": post, "blocks": 2 });
    turn(&world, 8, &[("b1", "schedule_run", booked)]);
    let words = refused(chain, ops, "b1");
    assert!(words.contains("not in chat channel yard"), "{words}");
}

#[test]
fn a_bound_conversation_also_posts_in_the_channels_its_configuration_names_and_nothing_more() {
    let world = schemed();
    let chain = &world.chain;
    let posting = crate::config::PromptConfig {
        also_posts_in: vec!["release".into()],
        ..crate::config::PromptConfig::parse(md(&scout()).as_bytes()).unwrap()
    };
    commit(chain, ADA, CONFIG, &posting.write());
    world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Hi." }]),
        "end_turn",
    );
    channel(&world, "ops");
    channel(&world, "release");
    let ops = opened_at(&world, "ops");
    let ask = format!("<@{}> post the entry", world.agent);
    world.post(ADA, "ops", "o1", &ask);
    let entry = json!({ "post_text": { "at": { "resource": { "program": chat::PROGRAM, "kind": "room", "id": "release" }, "anchor": [] }, "message_id": "r1", "text": "live" } });
    let call = json!({ "program": ::conversations::PROGRAM, "op": entry });
    turn(&world, 4, &[("p1", "network_call", call)]);
    succeeded(chain, ops, "p1");
    let listen = json!({ "program": ::conversations::PROGRAM, "op": { "listen": { "resource": { "program": chat::PROGRAM, "kind": "room", "id": "release" }, "listening": true } } });
    turn(&world, 6, &[("n1", "network_call", listen)]);
    let words = refused(chain, ops, "n1");
    assert!(words.contains("not in chat channel release"), "{words}");
    agents_room(&world, "yard");
    let elsewhere = json!({ "post_text": { "at": { "resource": { "program": chat::PROGRAM, "kind": "room", "id": "yard" }, "anchor": [] }, "message_id": "g1", "text": "no" } });
    let call = json!({ "program": ::conversations::PROGRAM, "op": elsewhere });
    turn(&world, 8, &[("p2", "network_call", call)]);
    let words = refused(chain, ops, "p2");
    assert!(words.contains("not in chat channel yard"), "{words}");
}

#[test]
fn a_post_among_agents_into_a_place_bound_to_another_conversation_is_refused_naming_it() {
    let world = schemed();
    let chain = &world.chain;
    let canonical = world.opened("m1", "hello", Some(WINDOW));
    let chief = key_of(agents_room(&world, "ops"));
    world.post(&chief, "ops", "o1", "a thread");
    let reply = ::conversations::Op::Post {
        at: ::conversations::Address::in_thread(chat::room("ops"), Some(1)),
        message_id: "o2".into(),
        blocks: ::conversations::parse_message("in it"),
        in_timeline: false,
    };
    chain
        .submit(signed(&chief), ::conversations::PROGRAM, &reply)
        .unwrap();
    let ops = opened_at(&world, "ops");
    let within = opened_in_thread(&world, "ops", 1);
    let calls = [
        ("p1", "network_call", post("p1", "ops", None)),
        ("p2", "network_call", post("p2", "ops", Some(2))),
        ("p3", "network_call", post("p3", "general", None)),
    ];
    turn(&world, 3, &calls);
    let words = refused(chain, canonical, "p1");
    let named = format!("chat channel ops is bound to conversation {ops} ");
    assert!(words.contains(&named), "{words}");
    let words = refused(chain, canonical, "p2");
    let named =
        format!("the thread of message 1 in chat channel ops is bound to conversation {within} ");
    assert!(words.contains(&named), "{words}");
    succeeded(chain, canonical, "p3");
}

#[test]
fn a_conversation_bound_nowhere_is_offered_no_thread_to_take() {
    let world = schemed();
    let chain = &world.chain;
    let canonical = world.opened("m1", "hello", Some(WINDOW));
    let chief = key_of(agents_room(&world, "ops"));
    world.post(&chief, "ops", "o1", "a thread");
    let ops = opened_at(&world, "ops");
    turn(
        &world,
        3,
        &[("p1", "network_call", post("p1", "ops", Some(1)))],
    );
    let words = refused(chain, canonical, "p1");
    assert!(words.contains(&format!("conversation {ops} ")), "{words}");
    assert!(!words.contains("\"bind\""), "{words}");
}

#[test]
fn a_bound_conversation_takes_the_thread_its_refused_post_was_for() {
    let world = schemed();
    let chain = &world.chain;
    world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    let hi = json!([{ "type": "text", "text": "Hi." }]);
    model_says(chain, hi, "end_turn");
    channel(&world, "ops");
    let ops = opened_at(&world, "ops");
    let chief = key_of(agents_room(&world, "yard"));
    world.post(&chief, "yard", "y1", "a thread");
    world.post(ADA, "ops", "o1", &format!("<@{}> say so", world.agent));
    let into_it = |id: &str| post(id, "yard", Some(1));
    turn(&world, 4, &[("p1", "network_call", into_it("p1"))]);
    let words = refused(chain, ops, "p1");
    let thread = json!({ "thread": { "channel": "yard", "root": 1 } });
    let bind = json!({ "bind": { "thread": ops, "place": thread } });
    assert!(words.contains(&bind.to_string()), "{words}");
    let taken = json!({ "program": PROGRAM, "op": bind });
    turn(&world, 6, &[("b1", "network_call", taken)]);
    succeeded(chain, ops, "b1");
    turn(&world, 8, &[("p2", "network_call", into_it("p2"))]);
    succeeded(chain, ops, "p2");
}

#[test]
fn a_conversation_bound_to_a_room_of_agents_is_refused_in_a_thread_bound_to_another() {
    let world = schemed();
    let chain = &world.chain;
    world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Hi." }]),
        "end_turn",
    );
    let chief = key_of(agents_room(&world, "ops"));
    world.post(&chief, "ops", "o1", "a thread");
    let ops = opened_at(&world, "ops");
    let within = opened_in_thread(&world, "ops", 1);
    world.post(
        &chief,
        "ops",
        "o2",
        &format!("<@{}> post here", world.agent),
    );
    let calls = [
        ("q1", "network_call", post("q1", "ops", None)),
        ("q2", "network_call", post("q2", "ops", Some(1))),
    ];
    turn(&world, 4, &calls);
    succeeded(chain, ops, "q1");
    let words = refused(chain, ops, "q2");
    let named =
        format!("the thread of message 1 in chat channel ops is bound to conversation {within} ");
    assert!(words.contains(&named), "{words}");
}

fn answers_in_thread(world: &World, id: &str, root: u64, text: &str) {
    let reply = ::conversations::Op::Post {
        at: ::conversations::Address::in_thread(chat::room("general"), Some(root)),
        message_id: id.into(),
        blocks: ::conversations::parse_message(text),
        in_timeline: false,
    };
    world
        .chain
        .submit(signed(ADA), ::conversations::PROGRAM, &reply)
        .unwrap();
    world.answered();
}

fn hears(chain: &MockChain, thread: u64, text: &str) -> bool {
    frames(chain, thread)
        .into_iter()
        .chain(held(chain, thread))
        .any(|body| body.heard_input() && body.text().contains(text))
}

#[test]
fn an_answer_in_a_thread_reaches_the_conversation_that_spoke_there_while_it_is_open() {
    let world = schemed();
    let chain = &world.chain;
    let posting = crate::config::PromptConfig {
        also_posts_in: vec!["general".into()],
        ..crate::config::PromptConfig::parse(md(&scout()).as_bytes()).unwrap()
    };
    commit(chain, ADA, CONFIG, &posting.write());
    let main = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    let words = || json!([{ "type": "text", "text": "Hi." }]);
    model_says(chain, words(), "end_turn");
    channel(&world, "ops");
    let ops = opened_at(&world, "ops");
    let ask = format!("<@{}> ask Ada in general", world.agent);
    world.post(ADA, "ops", "o1", &ask);
    turn(
        &world,
        4,
        &[("p1", "network_call", post("q1", "general", None))],
    );
    succeeded(chain, ops, "p1");
    chain.at(6, 0);
    if !called(chain).is_empty() {
        model_says(chain, words(), "end_turn");
    }
    let asked = ::conversations::Query::MessageById {
        message_id: "q1".into(),
    };
    let ::conversations::Reply::Message(Some(question)) =
        chain.query(::conversations::PROGRAM, &asked).unwrap()
    else {
        panic!("the question is said")
    };
    answers_in_thread(&world, "a1", question.seq, "ship it");
    assert!(hears(chain, ops, "ship it"), "it asked, so it hears");
    assert!(!hears(chain, main, "ship it"));

    chain.at(7, 0);
    model_says(chain, words(), "end_turn");
    let close = Op::Close { thread: ops };
    chain.submit(signed(ADA), PROGRAM, &close).unwrap();
    answers_in_thread(&world, "a2", question.seq, "and tag it");
    assert!(hears(chain, main, "and tag it"), "as before once it closed");

    let within = opened_in_thread(&world, "general", question.seq);
    chain.at(8, 0);
    model_says(chain, words(), "end_turn");
    answers_in_thread(&world, "a3", question.seq, "and tell Bo");
    assert!(hears(chain, within, "and tell Bo"), "the thread is its own");
}
