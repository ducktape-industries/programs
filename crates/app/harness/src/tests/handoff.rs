use super::accounts::agent_on;
use super::*;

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

fn says(text: &str) -> Value {
    json!([{ "type": "text", "text": text }])
}

fn only_thread(chain: &MockChain, agent: AccountNumber) -> u64 {
    let asked = Query::Threads {
        agent,
        page: PageRequest::every(),
    };
    let Reply::Threads(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("harness answers threads")
    };
    let [thread] = &page.items[..] else {
        panic!("one conversation: {:?}", page.items.len())
    };
    thread.id
}

#[test]
fn a_message_tagging_two_agents_wakes_the_first_and_the_second_gets_it_with_the_handoff() {
    let world = world();
    let chain = &world.chain;
    let scout = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    model_says(chain, says("Hi."), "end_turn");
    let ranger = agent_on(&world, "Ranger", MODEL, SERVICE, PROVIDER);
    chain.at(4, 0);
    let asked = format!("<@{}> <@{ranger}> who builds it?", world.agent);
    world.post(ADA, "general", "q1", &asked);
    assert_eq!(called(chain).len(), 1, "one agent wakes");
    let told = posts(chain, scout);
    let first = told.last().expect("the first agent tagged hears it");
    assert!(first.contains("who builds it?"), "{first}");
    assert!(first.contains("not woken: Ranger"), "{first}");
    chain.at(5, 0);
    let handoff =
        json!({ "channel": "general", "text": format!("<@{ranger}> yours"), "reply_to": 2 });
    model_says(
        chain,
        json!([tool_use("toolu_a", "chat_post", handoff)]),
        "tool_use",
    );
    chain.at(6, 0);
    let_call_run(chain, "toolu_a");
    assert_eq!(
        called(chain).len(),
        2,
        "the handoff wakes the second beside the first's going turn"
    );
    let heard = posts(chain, only_thread(chain, ranger));
    let [held, handed] = &heard[..] else {
        panic!("{heard:?}")
    };
    assert!(held.ends_with("who builds it?"), "{held}");
    assert!(handed.ends_with("yours"), "{handed}");
}

#[test]
fn an_agents_untagged_reply_to_another_agent_wakes_no_one() {
    let world = world();
    let chain = &world.chain;
    let scout = world.opened("m1", "start a thread", Some(WINDOW));
    chain.at(3, 0);
    model_says(chain, says("Hi."), "end_turn");
    let ranger = agent_on(&world, "Ranger", MODEL, SERVICE, PROVIDER);
    let ranging = super::accounts::mention_of(&world, ranger, "m2", "say something");
    chain.at(4, 0);
    let untagged =
        json!({ "ends": true, "channel": "general", "text": "over to whoever", "reply_to": 1 });
    model_says(
        chain,
        json!([tool_use("toolu_r", "chat_post", untagged)]),
        "tool_use",
    );
    chain.at(5, 0);
    let_call_run(chain, "toolu_r");
    chain.at(6, 0);
    model_says(chain, says("Said."), "end_turn");
    assert!(called(chain).is_empty(), "no turn follows");
    let unheard = posts(chain, scout)
        .iter()
        .all(|text| !text.contains("over to whoever"));
    assert!(unheard, "the scout is not told: {ranging}");
}

#[test]
fn when_the_first_agent_tagged_turned_the_room_off_the_next_one_tagged_wakes() {
    let world = world();
    let chain = &world.chain;
    let ranger = agent_on(&world, "Ranger", MODEL, SERVICE, PROVIDER);
    let off = ::conversations::Op::ChooseForMany {
        accounts: vec![world.agent],
        resource: chat::room(&"general"),
        listening: false,
        notices: Some(::conversations::Notices::Off),
    };
    chain
        .submit(signed(ADA), ::conversations::PROGRAM, &off)
        .unwrap();
    let asked = format!("<@{}> <@{ranger}> who builds it?", world.agent);
    world.post(ADA, "general", "q1", &asked);
    let heard = posts(chain, only_thread(chain, ranger));
    let [told] = &heard[..] else {
        panic!("{heard:?}")
    };
    assert!(told.ends_with("who builds it?"), "{told}");
}

#[test]
fn a_persons_reply_in_a_thread_harness_kept_no_floor_for_wakes_the_first_agent_it_reaches() {
    let world = world();
    let chain = &world.chain;
    let scout = world.opened("m1", "start a thread", Some(WINDOW));
    chain.at(3, 0);
    let on_it = json!({ "channel": "general", "text": "on it", "reply_to": 1 });
    model_says(
        chain,
        json!([tool_use("toolu_a", "chat_post", on_it)]),
        "tool_use",
    );
    chain.at(4, 0);
    let_call_run(chain, "toolu_a");
    chain.at(5, 0);
    model_says(chain, says("Posted."), "end_turn");
    {
        let host = chain.host(&harness());
        let exec = host.exec(::program::MockHost::env(harness()));
        crate::hearing::FLOORS.remove(&exec, &("general".to_owned(), 1));
    }
    let reply = ::conversations::Op::Post {
        at: ::conversations::Address::in_thread(chat::room(&"general"), Some(1)),
        message_id: "a3".into(),
        blocks: ::conversations::parse_message("and then?"),
        in_timeline: false,
    };
    chain
        .submit(signed(ADA), ::conversations::PROGRAM, &reply)
        .unwrap();
    assert_eq!(called(chain).len(), 1, "the reply wakes the agent");
    let last = posts(chain, scout).pop().unwrap_or_default();
    assert!(last.ends_with("and then?"), "{last}");
}

#[test]
fn a_recipient_that_drops_a_reply_claims_no_empty_floor_and_the_one_told_wakes() {
    let world = world();
    let chain = &world.chain;
    world.opened("m1", "start a thread", Some(WINDOW));
    chain.at(3, 0);
    model_says(chain, says("Hi."), "end_turn");
    let ranger = agent_on(&world, "Ranger", MODEL, SERVICE, PROVIDER);
    let in_thread = |id: &str, text: String| ::conversations::Op::Post {
        at: ::conversations::Address::in_thread(chat::room(&"general"), Some(1)),
        message_id: id.into(),
        blocks: ::conversations::parse_message(&text),
        in_timeline: false,
    };
    let you_too = in_thread("a2", format!("<@{ranger}> you too"));
    chain
        .submit(signed(ADA), ::conversations::PROGRAM, &you_too)
        .unwrap();
    chain.at(4, 0);
    model_says(chain, says("Here."), "end_turn");
    let mentions_only = ::conversations::Op::ChooseForMany {
        accounts: vec![world.agent],
        resource: chat::room(&"general"),
        listening: false,
        notices: Some(::conversations::Notices::Mentions),
    };
    chain
        .submit(signed(ADA), ::conversations::PROGRAM, &mentions_only)
        .unwrap();
    {
        let host = chain.host(&harness());
        let exec = host.exec(::program::MockHost::env(harness()));
        crate::hearing::FLOORS.remove(&exec, &("general".to_owned(), 1));
    }
    let untagged = in_thread("a3", "and then?".into());
    chain
        .submit(signed(ADA), ::conversations::PROGRAM, &untagged)
        .unwrap();
    assert_eq!(called(chain).len(), 1, "the agent told wakes");
    let last = posts(chain, only_thread(chain, ranger))
        .pop()
        .unwrap_or_default();
    assert!(last.ends_with("and then?"), "{last}");
}
