use super::accounts::agent_on;
use super::*;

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
fn a_message_tagging_two_agents_wakes_the_first_and_the_second_wakes_on_the_handoff() {
    let world = world();
    let chain = &world.chain;
    let scout = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    model_says(chain, says("Hi."), "end_turn");
    let ranger = agent_on(&world, "Ranger", MODEL, PROVIDER);
    chain.at(4, 0);
    let asked = format!("<@{}> <@{ranger}> who builds it?", world.agent);
    world.post(ADA, "general", "q1", &asked);
    assert_eq!(called(chain).len(), 1, "one agent wakes");
    let told = posts(chain, scout);
    let first = told.last().expect("the first agent tagged hears it");
    assert!(first.contains("who builds it?"), "{first}");
    chain.at(5, 0);
    let handoff =
        json!({ "at": room_at("general"), "text": format!("<@{ranger}> yours"), "reply_to": 2 });
    model_says(
        chain,
        json!([tool_use("toolu_a", "post", handoff)]),
        "tool_use",
    );
    chain.at(6, 0);
    let_call_run(chain, "toolu_a");
    assert_eq!(
        called(chain).len(),
        1,
        "the handoff wakes the second; the first's turn ended on its post"
    );
    let heard = posts(chain, only_thread(chain, ranger));
    let [handed] = &heard[..] else {
        panic!("{heard:?}")
    };
    assert!(handed.ends_with("yours"), "{handed}");
}

fn handed_to(chain: &MockChain, thread: u64, agent: AccountNumber) -> bool {
    let Reply::Wakes(wakes) = chain.query(PROGRAM, &Query::Wakes { thread }).unwrap() else {
        panic!("Wakes answers Wakes")
    };
    wakes
        .iter()
        .any(|wake| matches!(wake, Wake::Handed { taker, .. } if *taker == agent))
}

fn hands_to(chain: &MockChain, agent: AccountNumber) {
    let handoff =
        json!({ "at": room_at("general"), "text": format!("<@{agent}> yours"), "reply_to": 1 });
    model_says(
        chain,
        json!([tool_use("toolu_a", "post", handoff)]),
        "tool_use",
    );
    chain.at(4, 0);
    let_call_run(chain, "toolu_a");
}

#[test]
fn a_tag_on_a_suspended_agent_hands_nothing_on_and_the_agent_that_tagged_it_hears_why() {
    let world = world();
    let chain = &world.chain;
    let scout = world.opened("m1", "who builds it?", Some(WINDOW));
    let ranger = agent_on(&world, "Ranger", MODEL, PROVIDER);
    identity_op(chain, ADA, identity::Op::Suspend { account: ranger }).unwrap();
    chain.at(3, 0);
    hands_to(chain, ranger);
    let told: Vec<HarnessNotice> = frames(chain, scout)
        .into_iter()
        .chain(held(chain, scout))
        .filter_map(|body| match body {
            Body::Harness {
                notice: notice @ HarnessNotice::NotTaken { .. },
            } => Some(notice),
            _ => None,
        })
        .collect();
    let [
        HarnessNotice::NotTaken {
            agent,
            name,
            standing: Standing::Suspended,
            ..
        },
    ] = &told[..]
    else {
        panic!("{told:?}")
    };
    assert_eq!((*agent, name.as_str()), (ranger, "Ranger"));
    assert!(!handed_to(chain, scout, ranger));
    chain.at(5, 0);
    assert_eq!(called(chain).len(), 1, "the agent that tagged it goes on");
}

#[test]
fn a_handoff_no_longer_counts_once_its_taker_is_suspended() {
    let world = world();
    let chain = &world.chain;
    let scout = world.opened("m1", "who builds it?", Some(WINDOW));
    let ranger = agent_on(&world, "Ranger", MODEL, PROVIDER);
    chain.at(3, 0);
    hands_to(chain, ranger);
    assert!(handed_to(chain, scout, ranger));
    identity_op(chain, ADA, identity::Op::Suspend { account: ranger }).unwrap();
    assert!(!handed_to(chain, scout, ranger));
}

#[test]
fn an_agents_untagged_reply_to_another_agent_wakes_no_one() {
    let world = world();
    let chain = &world.chain;
    let scout = world.opened("m1", "start a thread", Some(WINDOW));
    chain.at(3, 0);
    model_says(chain, says("Hi."), "end_turn");
    let ranger = agent_on(&world, "Ranger", MODEL, PROVIDER);
    let ranging = super::accounts::mention_of(&world, ranger, "m2", "say something");
    chain.at(4, 0);
    let untagged = json!({ "at": room_at("general"), "text": "over to whoever", "reply_to": 1 });
    model_says(
        chain,
        json!([tool_use("toolu_r", "post", untagged)]),
        "tool_use",
    );
    chain.at(5, 0);
    let_call_run(chain, "toolu_r");
    chain.at(6, 0);
    let follows = super::accounts::turns_open(chain, scout);
    assert!(follows.is_empty(), "no turn follows");
    let unheard = posts(chain, scout)
        .iter()
        .all(|text| !text.contains("over to whoever"));
    assert!(unheard, "the scout is not told: {ranging}");
}

#[test]
fn when_the_first_agent_tagged_turned_the_room_off_the_next_one_tagged_wakes() {
    let world = world();
    let chain = &world.chain;
    let ranger = agent_on(&world, "Ranger", MODEL, PROVIDER);
    let off = ::conversations::Op::ChooseForMany {
        accounts: vec![world.agent],
        resource: chat::room("general"),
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
fn a_persons_untagged_reply_wakes_the_agent_that_answered_last_in_the_thread() {
    let world = world();
    let chain = &world.chain;
    let scout = world.opened("m1", "start a thread", Some(WINDOW));
    chain.at(3, 0);
    let on_it = json!({ "at": room_at("general"), "text": "on it", "reply_to": 1 });
    model_says(
        chain,
        json!([tool_use("toolu_a", "post", on_it)]),
        "tool_use",
    );
    chain.at(4, 0);
    let_call_run(chain, "toolu_a");
    nothing_left(chain, 5);
    chain.at(6, 0);
    let reply = ::conversations::Op::Post {
        at: ::conversations::Address::in_thread(chat::room("general"), Some(1)),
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
