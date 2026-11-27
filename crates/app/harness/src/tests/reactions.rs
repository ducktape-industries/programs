//! A reaction on the agent's own message reaches it only as the wake of a message wait it ends;
//! otherwise nothing of it is delivered, and one taken back is never heard.
use super::schedule::{answered, schemed, turn};
use super::*;

const ASKED: &str = "shall I ship it?";

fn says(text: &str) -> Value {
    json!([{ "type": "text", "text": text }])
}

fn light(chain: &MockChain, thread: u64) -> Vec<String> {
    frames(chain, thread)
        .into_iter()
        .chain(held(chain, thread))
        .filter_map(|body| match body {
            #[allow(deprecated)]
            Body::Light { text, .. } => Some(text),
            _ => None,
        })
        .collect()
}

fn react(world: &World, key: &[u8], seq: u64, on: bool) {
    let (channel_id, emoji) = ("general".to_owned(), "👍".to_owned());
    let op = match on {
        true => ::conversations::Op::React {
            resource: chat::room(&channel_id),
            seq,
            emoji,
            on: true,
        },
        false => ::conversations::Op::React {
            resource: chat::room(&channel_id),
            seq,
            emoji,
            on: false,
        },
    };
    world
        .chain
        .submit(signed(key), ::conversations::PROGRAM, &op)
        .unwrap();
}

fn own_post(world: &World) -> u64 {
    let asked = ::conversations::Query::Roots {
        at: ::conversations::Address::of(chat::room(&"general")),
        viewer: Vec::new(),
        page: PageRequest::every(),
    };
    let ::conversations::Reply::Roots(page) =
        world.chain.query(::conversations::PROGRAM, &asked).unwrap()
    else {
        panic!("chat answers roots")
    };
    let mine = page
        .items
        .iter()
        .find(|row| row.author.account() == Some(world.agent));
    mine.expect("the agent posted").seq
}

fn posting() -> Value {
    json!({ "ends": true, "channel": "general", "text": ASKED })
}

fn reacted(world: &World, seq: u64) -> String {
    format!(
        "Ada (account {}) reacted 👍 to your message {seq} in chat channel general:\n{ASKED}",
        world.ada
    )
}

#[test]
fn a_reaction_on_the_agents_message_reaches_no_conversation_that_waits_for_none() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "ask Ada", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([tool_use("toolu_a", "chat_post", posting())]),
        "tool_use",
    );
    chain.at(4, 0);
    let_call_run(chain, "toolu_a");
    chain.at(5, 0);
    model_says(chain, says("Asked."), "end_turn");
    chain.at(6, 0);
    let seq = own_post(&world);
    react(&world, ADA, seq, true);
    assert!(
        light(chain, thread).is_empty(),
        "a reaction is not delivered"
    );
    assert!(called(chain).is_empty(), "a reaction starts no turn");
    assert!(!thread_row(chain, thread).due());
    let Reply::Activity(activity) = chain
        .query(
            PROGRAM,
            &Query::Activity {
                channel: "general".into(),
                page: PageRequest::first(1),
                tool_limit: None,
            },
        )
        .unwrap()
    else {
        panic!()
    };
    assert!(activity.items.is_empty());

    chain.at(7, 0);
    react(&world, ADA, seq, false);
    assert!(
        light(chain, thread).is_empty(),
        "taking it back tells nothing"
    );
    assert!(called(chain).is_empty());

    world.mention("m3", "well?");
    let (request, _) = open_request(chain);
    let sent = provider_body(chain, &request)["messages"].to_string();
    assert!(!sent.contains("reacted 👍 to your message"), "{sent}");
}

#[test]
fn a_reaction_heard_while_a_turn_runs_is_not_held_and_asks_nothing_after() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "ask Ada", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([tool_use("toolu_a", "chat_post", posting())]),
        "tool_use",
    );
    chain.at(4, 0);
    let_call_run(chain, "toolu_a");
    assert_eq!(called(chain).len(), 1, "the turn goes on");
    react(&world, ADA, own_post(&world), true);
    assert!(
        light(chain, thread).is_empty(),
        "nothing is held behind the turn"
    );
    chain.at(5, 0);
    model_says(chain, says("Asked."), "end_turn");
    assert!(
        called(chain).is_empty(),
        "the reaction asks nothing after the turn"
    );
    assert!(!thread_row(chain, thread).due());
    assert!(light(chain, thread).is_empty());
    chain.at(6, 0);
    world.mention("m3", "well?");
    let (request, _) = open_request(chain);
    let sent = provider_body(chain, &request)["messages"].to_string();
    assert!(!sent.contains("reacted 👍 to your message"), "{sent}");
}

#[test]
fn a_reaction_ends_a_wait_for_a_message_addressed_to_the_agent_and_wakes_it() {
    let world = schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "ask Ada", Some(WINDOW));
    let wait = json!({ "event": { "message": { "channel": "general", "mentions_me": true } } });
    turn(
        &world,
        3,
        &[("p1", "chat_post", posting()), ("w1", "wait_for", wait)],
    );
    let wait = answered(chain, thread, "w1")["wait"].as_u64().unwrap();
    assert_eq!(
        called(chain).len(),
        1,
        "the wait's answer goes back to the model"
    );
    chain.at(5, 0);
    model_says(chain, says("Waiting."), "end_turn");
    chain.at(6, 0);
    model_says(chain, says("Waiting."), "end_turn");
    assert!(called(chain).is_empty());
    let seq = own_post(&world);
    react(&world, ADA, seq, true);
    assert_eq!(called(chain).len(), 1, "the reaction ends the wait");
    let over = format!("Wait {wait} is over: {}", reacted(&world, seq));
    let woke = frames(chain, thread)
        .into_iter()
        .chain(held(chain, thread))
        .any(|body| matches!(body, Body::Post { text, .. } if text.starts_with(&over)));
    assert!(woke, "{:?}", frames(chain, thread));
    assert!(light(chain, thread).is_empty(), "heard once, as the wake");
}
