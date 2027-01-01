use super::accounts::agent_on;
use super::*;

fn posts(chain: &MockChain, thread: u64) -> Vec<String> {
    frames(chain, thread)
        .into_iter()
        .chain(held(chain, thread))
        .filter_map(|body| match body {
            Body::Heard { items } => Some(items),
            _ => None,
        })
        .flatten()
        .map(|item| item.envelope.text)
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

pub(super) fn said_in_thread(world: &World, key: &[u8], root: u64, id: &str, text: &str) {
    let post = ::conversations::Op::Post {
        at: ::conversations::Address::in_thread(chat::room("general"), Some(root)),
        message_id: id.into(),
        blocks: ::conversations::parse_message(text),
        in_timeline: false,
    };
    world
        .chain
        .submit(signed(key), ::conversations::PROGRAM, &post)
        .unwrap();
}

fn last_heard(chain: &MockChain, thread: u64) -> String {
    posts(chain, thread).pop().unwrap_or_default()
}

fn owes(chain: &MockChain, agent: AccountNumber) -> Vec<String> {
    let asked = Query::Owed {
        agent,
        page: PageRequest::every(),
    };
    let Reply::Owed(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("harness answers what an agent owes")
    };
    (page.items.into_iter())
        .map(|owed| owed.message_id)
        .collect()
}

#[test]
fn a_message_tagging_two_agents_wakes_both_and_each_owes_an_answer_of_its_own() {
    let world = world();
    let chain = &world.chain;
    let scout = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    model_says(chain, says("Hi."), "end_turn");
    let ranger = agent_on(&world, "Ranger", MODEL, PROVIDER);
    chain.at(4, 0);
    let asked = format!("<@{}> <@{ranger}> who builds it?", world.agent);
    world.post_owing(ADA, "general", "q1", &asked);
    let rangers = only_thread(chain, ranger);
    assert_eq!(called(chain).len(), 2, "both are asked at once");
    for thread in [scout, rangers] {
        let heard = last_heard(chain, thread);
        assert!(heard.ends_with("who builds it?"), "{heard}");
    }
    said_in_thread(&world, ADA, 2, "q2", "anyone?");
    assert!(last_heard(chain, scout).ends_with("anyone?"));
    assert!(
        !last_heard(chain, rangers).ends_with("anyone?"),
        "a person's untagged word goes to the first tagged until one of them answers"
    );
    said_in_thread(&world, &key_of(ranger), 2, "a1", "I do");
    assert!(owes(chain, ranger).is_empty());
    assert_eq!(owes(chain, world.agent), ["q1", "q2"]);
    said_in_thread(&world, ADA, 2, "q3", "by when?");
    assert!(
        last_heard(chain, rangers).ends_with("by when?"),
        "then to the one that answered last"
    );
    assert!(!last_heard(chain, scout).ends_with("by when?"));
}

#[test]
fn a_persons_call_wakes_every_seated_agent_in_the_room_and_in_a_thread_and_an_agents_none() {
    let world = world();
    let chain = &world.chain;
    let scout = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    model_says(chain, says("Hi."), "end_turn");
    let ranger = agent_on(&world, "Ranger", MODEL, PROVIDER);
    let unseated = agent_on(&world, "Miner", MODEL, PROVIDER);
    for agent in [world.agent, ranger] {
        let seat = chat::Op::SetMembership {
            channel_id: "general".into(),
            principal: Principal::Account(agent),
            member: true,
        };
        chain.submit(signed(ADA), chat::PROGRAM, &seat).unwrap();
    }
    chain.at(4, 0);
    world.post_owing(ADA, "general", "q1", "@here who builds it?");
    let rangers = only_thread(chain, ranger);
    let both_heard = |words: &str| {
        for thread in [scout, rangers] {
            let heard = last_heard(chain, thread);
            assert!(heard.ends_with(words), "{heard}");
        }
    };
    both_heard("who builds it?");
    said_in_thread(&world, ADA, 1, "q2", "@here by when?");
    both_heard("by when?");
    said_in_thread(&world, ADA, 1, "q3", "@agents at what cost?");
    both_heard("at what cost?");
    assert_eq!(owes(chain, ranger), ["q1", "q2", "q3"]);
    assert!(owes(chain, unseated).is_empty(), "no seat, no call");
    said_in_thread(&world, &key_of(ranger), 1, "a1", "@here @agents tomorrow");
    both_heard("at what cost?");
}

#[test]
fn an_agent_that_tags_two_others_hears_from_each_as_it_answers() {
    let world = world();
    let chain = &world.chain;
    let scout = world.opened("m1", "who builds it?", Some(WINDOW));
    let ranger = agent_on(&world, "Ranger", MODEL, PROVIDER);
    let miner = agent_on(&world, "Miner", MODEL, PROVIDER);
    let asks = format!("<@{ranger}> <@{miner}> your views?");
    said_in_thread(&world, &key_of(world.agent), 1, "a1", &asks);
    assert!(handed_to(chain, scout, ranger) && handed_to(chain, scout, miner));
    said_in_thread(&world, &key_of(ranger), 1, "r1", "the ranger's view");
    assert!(last_heard(chain, scout).ends_with("the ranger's view"));
    assert!(!handed_to(chain, scout, ranger));
    assert!(handed_to(chain, scout, miner), "it waits for the other yet");
    said_in_thread(&world, &key_of(miner), 1, "n1", "the miner's view");
    assert!(last_heard(chain, scout).ends_with("the miner's view"));
    assert!(!handed_to(chain, scout, miner));
}

#[test]
fn an_agent_that_answers_its_manager_alone_hears_whom_it_wrote_to_itself_where_it_did() {
    let world = world();
    let chain = &world.chain;
    let scout = world.opened("m1", "ask Bo and the ranger", Some(WINDOW));
    let ranger = agent_on(&world, "Ranger", MODEL, PROVIDER);
    manager_only(&world);
    let asks_it = format!("<@{}> which do you want?", world.agent);
    said_in_thread(&world, BO, 1, "b1", &asks_it);
    assert!(!last_heard(chain, scout).ends_with("which do you want?"));

    let asks = format!("<@{}> <@{ranger}> which wood?", world.bo);
    said_in_thread(&world, &key_of(world.agent), 1, "a1", &asks);
    said_in_thread(&world, BO, 1, "b2", "oak");
    assert!(last_heard(chain, scout).ends_with("oak"));
    said_in_thread(&world, &key_of(ranger), 1, "r1", "larch");
    assert!(last_heard(chain, scout).ends_with("larch"));

    world.post(BO, "general", "b3", &asks_it);
    assert!(
        last_heard(chain, scout).ends_with("larch"),
        "elsewhere Bo asks it nothing yet"
    );
}

#[test]
fn an_agent_that_answers_its_manager_alone_hears_whom_it_wrote_to_directly() {
    let world = world();
    let chain = &world.chain;
    world.opened("m1", "ask Bo", Some(WINDOW));
    manager_only(&world);
    let open = chat::Op::CreateDmChannel {
        counterpart: world.agent,
        name: "scout".into(),
    };
    chain.submit(signed(BO), chat::PROGRAM, &open).unwrap();
    let room = chat::dm_channel_id(world.bo, world.agent);
    let is_heard = |words: &str| {
        let threads = world.threads().into_iter();
        threads
            .flat_map(|row| posts(chain, row.id))
            .any(|text| text.ends_with(words))
    };
    world.post(BO, &room, "b1", "are you there?");
    assert!(!is_heard("are you there?"));
    world.post(&key_of(world.agent), &room, "a1", "which wood?");
    world.post(BO, &room, "b2", "oak");
    assert!(is_heard("oak"));
}

#[test]
fn an_agent_two_others_tagged_before_it_answered_answers_both_with_one_post() {
    let world = world();
    let chain = &world.chain;
    let scout = world.opened("m1", "who builds it?", Some(WINDOW));
    let ranger = agent_on(&world, "Ranger", MODEL, PROVIDER);
    let miner = agent_on(&world, "Miner", MODEL, PROVIDER);
    let asks = format!("<@{ranger}> <@{miner}> your views?");
    said_in_thread(&world, &key_of(world.agent), 1, "a1", &asks);
    let asks_too = format!("<@{ranger}> have you a log?");
    said_in_thread(&world, &key_of(miner), 1, "n1", &asks_too);
    assert!(
        handed_to(chain, scout, ranger),
        "another's tag takes nothing from the agent that waits already"
    );
    said_in_thread(&world, &key_of(ranger), 1, "r1", "here is all of it");
    for thread in [scout, only_thread(chain, miner)] {
        let heard = last_heard(chain, thread);
        assert!(heard.ends_with("here is all of it"), "{heard}");
    }
}

#[test]
fn a_programs_notice_to_a_tagged_agent_leaves_its_answer_to_the_agent_that_tagged_it() {
    let world = world();
    let chain = &world.chain;
    let scout = world.opened("m1", "who builds it?", Some(WINDOW));
    let ranger = agent_on(&world, "Ranger", MODEL, PROVIDER);
    let asks = format!("<@{ranger}> do you?");
    said_in_thread(&world, &key_of(world.agent), 1, "a1", &asks);
    let its_wait_ended = ::conversations::Op::Notify {
        at: ::conversations::Address::in_thread(chat::room("general"), Some(1)),
        message_id: "told".into(),
        notice: ::conversations::Notice {
            kind: "task".into(),
            group: "told".into(),
            subject: "the ranger's task".into(),
            link: None,
            status: ::conversations::message::Status::Note,
            detail: "what it waited for came".into(),
            concerns: vec![ranger],
        },
        by: None,
        text: Some(format!("<@{ranger}>")),
    };
    let by_a_program = Origin::Program(egress::PROGRAM.into());
    chain
        .submit(by_a_program, ::conversations::PROGRAM, &its_wait_ended)
        .unwrap();
    assert_eq!(owes(chain, ranger), ["a1"], "a notice is owed no answer");
    assert!(handed_to(chain, scout, ranger), "the scout waits yet");
    said_in_thread(&world, &key_of(ranger), 1, "r1", "I do");
    let heard = last_heard(chain, scout);
    assert!(heard.ends_with("I do"), "{heard}");
    assert!(!handed_to(chain, scout, ranger));
}

pub(super) fn handed_to(chain: &MockChain, thread: u64, agent: AccountNumber) -> bool {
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
fn an_agent_hears_once_the_status_of_a_person_it_tags_who_does_not_wait_for_its_answer() {
    let world = world();
    let chain = &world.chain;
    let scout = world.opened_owing("m1", "who packs it?", Some(WINDOW));
    let ranger = agent_on(&world, "Ranger", MODEL, PROVIDER);
    let shows = |key: &[u8], account, text: &str| {
        let text = Some(text.to_owned());
        identity_op(chain, key, identity::Op::SetStatus { account, text }).unwrap();
    };
    shows(BO, world.bo, "On holiday, back on Monday");
    shows(ADA, ranger, "packing");
    shows(ADA, world.ada, "In a meeting");
    let told = || -> Vec<(AccountNumber, String)> {
        let heard = frames(chain, scout).into_iter().chain(held(chain, scout));
        let told = heard.filter_map(|body| match body {
            Body::Harness {
                notice:
                    HarnessNotice::Status {
                        account, status, ..
                    },
            } => Some((account, status)),
            _ => None,
        });
        told.collect()
    };
    let asks = |block, call: &str, whom: AccountNumber| {
        let (ada, bo) = (world.ada, world.bo);
        let text = format!("<@{ada}>, I ask. <@{bo}> and <@{whom}>, can you pack it?");
        let post = json!({ "at": room_at("general"), "text": text, "reply_to": 1 });
        chain.at(block, 0);
        model_says(chain, json!([tool_use(call, "post", post)]), "tool_use");
        chain.at(block + 1, 0);
        let_call_run(chain, call);
    };
    asks(3, "toolu_a", world.bo);
    let away = || (world.bo, "On holiday, back on Monday".to_owned());
    assert_eq!(told(), [away()], "Ada waits for this very answer");
    asks(5, "toolu_b", world.bo);
    let meets = (world.ada, "In a meeting".to_owned());
    assert_eq!(
        told(),
        [away(), meets],
        "Bo's is told once, and Ada waits no longer"
    );
    shows(BO, world.bo, "Back at work");
    asks(7, "toolu_c", ranger);
    assert_eq!(told()[2..], [(world.bo, "Back at work".to_owned())]);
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
fn a_tag_leaves_an_agent_that_turned_the_room_off_asleep_and_wakes_the_one_beside_it() {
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
