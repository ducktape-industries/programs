use super::schedule::{answered, schemed, turn};
use super::*;

fn says(text: &str) -> Value {
    json!([{ "type": "text", "text": text }])
}

fn tally_of(chain: &MockChain, thread: u64) -> Tally {
    let Reply::Tally(tally) = chain.query(PROGRAM, &Query::Tally { thread }).unwrap() else {
        panic!()
    };
    tally
}

fn canonical(world: &World) -> u64 {
    commit(&world.chain, ADA, CONFIG, &branching(&scout()));
    let thread = world.opened("m1", "hello from general", Some(WINDOW));
    world.chain.at(3, 0);
    model_says(
        &world.chain,
        json!([{ "type": "text", "text": "Noted." }]),
        "end_turn",
    );
    thread
}

fn asked_for(chain: &MockChain, thread: u64) -> RequestRow {
    let deliver = egress::Delivery::Batches {
        deliver: crate::streamed_batch_as(thread),
    };
    assigned(chain, SERVICE)
        .into_iter()
        .find(|row| row.delivery == deliver)
        .expect("the thread's model call is open")
}

fn said_to(chain: &MockChain, request: &RequestRow) -> Vec<String> {
    provider_body(chain, request)["messages"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|message| message["content"].as_array().unwrap().clone())
        .filter_map(|block| block["text"].as_str().map(str::to_owned))
        .collect()
}

fn manual_of(chain: &MockChain, request: &RequestRow) -> String {
    provider_body(chain, request)["system"][1]["text"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn at(chain: &MockChain, agent: AccountNumber, place: &str) -> Option<u64> {
    let asked = Query::ThreadAt {
        agent,
        place: place.into(),
    };
    let Reply::Thread(row) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!()
    };
    row.map(|row| row.id)
}

fn merged_into(chain: &MockChain, thread: u64) -> Vec<String> {
    frames(chain, thread)
        .into_iter()
        .chain(held(chain, thread))
        .filter_map(|body| match body {
            Body::Light { text, .. } => Some(text),
            _ => None,
        })
        .collect()
}

fn current_of(chain: &MockChain, agent: AccountNumber) -> Option<u64> {
    let Reply::Agent(Some(setup)) = chain.query(PROGRAM, &Query::Agent { agent }).unwrap() else {
        panic!()
    };
    setup.current
}

fn mention(world: &World, id: &str, text: &str) {
    world.post(ADA, "general", id, &format!("<@{}> {text}", world.agent));
}

fn reply_in(world: &World, id: &str, root: u64, text: &str) {
    let op = chat::Op::PostMessage {
        channel_id: "general".into(),
        message_id: id.into(),
        blocks: chat::parse_message(&format!("<@{}> {text}", world.agent)),
        thread: Some(root),
    };
    world.chain.submit(signed(ADA), chat::PROGRAM, &op).unwrap();
}

#[test]
fn two_new_threads_are_answered_at_once_by_branches_that_begin_from_the_canonical_context() {
    let world = world();
    let chain = &world.chain;
    let main = canonical(&world);
    let before = frames(chain, main);
    mention(&world, "q1", "first question");
    mention(&world, "q2", "second question");

    assert_eq!(
        assigned(chain, SERVICE).len(),
        2,
        "both threads ask at once"
    );
    let one = at(chain, world.agent, "chat/general/2").expect("the first thread's branch");
    let two = at(chain, world.agent, "chat/general/3").expect("the second thread's branch");
    assert!(one != main && two != main && one != two);
    assert_eq!(current_of(chain, world.agent), Some(main));
    assert_eq!(
        frames(chain, main),
        before,
        "the canonical one heard neither"
    );
    assert_eq!(
        thread_row(chain, one).title,
        format!(
            "conversation {one}, a branch of conversation {main}, bound to the thread of message 2 in chat channel general"
        )
    );

    let to_one = asked_for(chain, one);
    let said = said_to(chain, &to_one);
    assert!(
        said.iter().any(|text| text.ends_with("hello from general")),
        "{said:?}"
    );
    assert!(said.iter().any(|text| text == "Noted."), "{said:?}");
    assert!(said.last().unwrap().ends_with("first question"), "{said:?}");
    assert!(
        said.iter().all(|text| !text.contains("second question")),
        "{said:?}"
    );
    let told =
        format!("This conversation, {one}, is a branch of your canonical conversation {main}");
    let note = said
        .iter()
        .find(|text| text.contains(&told))
        .unwrap_or_else(|| panic!("{said:?}"));
    assert!(
        note.contains("Answer there: chat_post to channel general, with reply_to 2"),
        "{note}"
    );
}

fn without_marks(value: &Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(
            map.iter()
                .filter(|(key, _)| key.as_str() != "cache_control")
                .map(|(key, value)| (key.clone(), without_marks(value)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(without_marks).collect()),
        other => other.clone(),
    }
}

#[test]
fn a_branchs_first_request_opens_with_every_byte_the_canonical_ones_last_request_sent() {
    let world = world();
    let chain = &world.chain;
    commit(chain, ADA, CONFIG, &branching(&scout()));
    let main = world.opened("m1", "hello from general", Some(WINDOW));
    chain.at(3, 0);
    model_says(chain, says("Noted."), "end_turn");
    let open = chat::Op::CreateDmChannel {
        counterpart: world.agent,
        name: "scout".into(),
    };
    chain.submit(signed(ADA), chat::PROGRAM, &open).unwrap();
    let room = chat::dm_channel_id(world.ada, world.agent);
    world.post(ADA, &room, "d1", "a word in private");
    chain.at(4, 0);
    let main_asked = without_marks(&body(chain, &asked_for(chain, main)));
    let answered_turn = &main_asked["messages"][1];
    assert_eq!(answered_turn["role"], "assistant", "{main_asked}");
    assert_eq!(
        answered_turn["lane"]["service"], SERVICE,
        "the turn carries the lane that answered it: {answered_turn}"
    );
    model_says(chain, says("Heard."), "end_turn");
    mention(&world, "q1", "first question");
    let one = at(chain, world.agent, "chat/general/2").expect("a branch");
    let branch_asked = without_marks(&body(chain, &asked_for(chain, one)));

    let head = |body: &Value| {
        let mut head = body.clone();
        head.as_object_mut().unwrap().remove("messages");
        head
    };
    assert_eq!(
        head(&branch_asked),
        head(&main_asked),
        "the same system prompt, tools and cache key"
    );
    let main_messages = main_asked["messages"].as_array().unwrap();
    let branch_messages = branch_asked["messages"].as_array().unwrap();
    assert!(branch_messages.len() > main_messages.len());
    assert_eq!(
        &branch_messages[..main_messages.len()],
        &main_messages[..],
        "the canonical one's messages open the branch's"
    );
}

#[test]
fn a_branch_that_finishes_an_answer_gives_its_closing_words_to_the_canonical_one_as_one_light_input()
 {
    let world = world();
    let chain = &world.chain;
    let main = canonical(&world);
    mention(&world, "q1", "first question");
    mention(&world, "q2", "second question");
    let one = at(chain, world.agent, "chat/general/2").unwrap();
    let two = at(chain, world.agent, "chat/general/3").unwrap();
    let (to_one, to_two) = (asked_for(chain, one), asked_for(chain, two));

    chain.at(4, 0);
    let essentials = "Decided: ship it. Waiting on nobody.";
    answer(
        chain,
        to_one.id,
        Answer::Output(reply(says(essentials), "end_turn", 10)),
    );
    let call = tool_use("toolu_b", "files_list", json!({ "path": "/" }));
    answer(
        chain,
        to_two.id,
        Answer::Output(reply(json!([call]), "tool_use", 10)),
    );

    let [merged] = &merged_into(chain, main)[..] else {
        panic!("{:?}", merged_into(chain, main));
    };
    assert!(
        merged.starts_with(&format!(
            "Your branch, conversation {one} bound to the thread of message 2 in chat channel general, finished an answer."
        )),
        "{merged}"
    );
    assert!(merged.ends_with(essentials), "{merged}");
    let main_row = thread_row(chain, main);
    assert_eq!(
        main_row.asking,
        Asking::Idle,
        "a light input starts no turn"
    );
    let canonical_asks = egress::Delivery::Batches {
        deliver: crate::streamed_batch_as(main),
    };
    assert!(
        assigned(chain, SERVICE)
            .iter()
            .all(|row| row.delivery != canonical_asks),
        "the canonical one is not asked"
    );
    let tally = tally_of(chain, one);
    assert_eq!(tally.usage.input, 10, "a branch counts its own turns alone");

    reply_in(&world, "q3", 2, "and a follow-up");
    assert_eq!(at(chain, world.agent, "chat/general/2"), Some(one));
    let again = asked_for(chain, one);
    let said = said_to(chain, &again);
    assert!(
        said.last().unwrap().ends_with("and a follow-up"),
        "{said:?}"
    );
    assert_eq!(merged_into(chain, main).len(), 1);
}

#[test]
fn a_branch_that_ends_a_turn_while_its_call_is_still_open_merges_only_once_it_finishes() {
    let world = world();
    let chain = &world.chain;
    let main = canonical(&world);
    mention(&world, "q1", "first question");
    let one = at(chain, world.agent, "chat/general/2").unwrap();

    chain.at(4, 0);
    let call = tool_use("toolu_r", "files_read", json!({ "path": "/missing" }));
    answer(
        chain,
        asked_for(chain, one).id,
        Answer::Output(reply(json!([call]), "tool_use", 10)),
    );
    chain.at(5, 0);
    answer(
        chain,
        asked_for(chain, one).id,
        Answer::Output(reply(says("Waiting for the read."), "end_turn", 10)),
    );
    assert_eq!(thread_row(chain, one).open_calls, 1);
    assert_eq!(
        merged_into(chain, main),
        Vec::<String>::new(),
        "a turn that waits on its call is not a finished answer"
    );

    let_call_run(chain, "toolu_r");
    chain.at(6, 0);
    let essentials = "Read it. Waiting on nobody.";
    answer(
        chain,
        asked_for(chain, one).id,
        Answer::Output(reply(says(essentials), "end_turn", 10)),
    );
    assert_eq!(thread_row(chain, one).open_calls, 0);
    let [merged] = &merged_into(chain, main)[..] else {
        panic!("{:?}", merged_into(chain, main));
    };
    assert!(merged.ends_with(essentials), "{merged}");
}

#[test]
fn a_branch_whose_result_lands_while_it_says_it_waits_merges_only_after_that_result() {
    let world = world();
    let chain = &world.chain;
    let main = canonical(&world);
    mention(&world, "q1", "first question");
    let one = at(chain, world.agent, "chat/general/2").unwrap();

    chain.at(4, 0);
    let call = tool_use("toolu_r", "files_read", json!({ "path": "/missing" }));
    answer(
        chain,
        asked_for(chain, one).id,
        Answer::Output(reply(json!([call]), "tool_use", 10)),
    );
    let_call_run(chain, "toolu_r");
    assert!(
        thread_row(chain, one).held > 0,
        "the result waits behind the open ask"
    );
    chain.at(5, 0);
    answer(
        chain,
        asked_for(chain, one).id,
        Answer::Output(reply(says("Waiting for the read."), "end_turn", 10)),
    );
    assert_eq!(
        merged_into(chain, main),
        Vec::<String>::new(),
        "a turn its held result follows is not a finished answer"
    );

    chain.at(6, 0);
    let essentials = "Read it. Waiting on nobody.";
    answer(
        chain,
        asked_for(chain, one).id,
        Answer::Output(reply(says(essentials), "end_turn", 10)),
    );
    let [merged] = &merged_into(chain, main)[..] else {
        panic!("{:?}", merged_into(chain, main));
    };
    assert!(merged.ends_with(essentials), "{merged}");
}

#[test]
fn a_follow_up_held_while_a_branch_answers_leaves_that_answer_merged() {
    let world = world();
    let chain = &world.chain;
    let main = canonical(&world);
    mention(&world, "q1", "first question");
    let one = at(chain, world.agent, "chat/general/2").unwrap();
    reply_in(&world, "q2", 2, "and a follow-up");
    assert!(
        thread_row(chain, one).held > 0,
        "the follow-up waits behind the ask"
    );

    chain.at(4, 0);
    let first = "Answered the first question. Waiting on nobody.";
    answer(
        chain,
        asked_for(chain, one).id,
        Answer::Output(reply(says(first), "end_turn", 10)),
    );
    let [merged] = &merged_into(chain, main)[..] else {
        panic!("{:?}", merged_into(chain, main));
    };
    assert!(merged.ends_with(first), "{merged}");

    chain.at(5, 0);
    let second = "Answered the follow-up.";
    answer(
        chain,
        asked_for(chain, one).id,
        Answer::Output(reply(says(second), "end_turn", 10)),
    );
    let merges = merged_into(chain, main);
    assert_eq!(merges.len(), 2, "{merges:?}");
    assert!(merges[1].ends_with(second), "{merges:?}");
}

#[test]
fn a_branch_that_ends_its_answer_while_a_quiet_post_is_still_open_merges_at_that_end() {
    let world = world();
    let chain = &world.chain;
    let main = canonical(&world);
    mention(&world, "q1", "first question");
    let one = at(chain, world.agent, "chat/general/2").unwrap();

    chain.at(4, 0);
    let post = json!({ "channel": "general", "reply_to": 2, "text": "Answered." });
    let call = tool_use("toolu_p", "chat_post", post);
    answer(
        chain,
        asked_for(chain, one).id,
        Answer::Output(reply(json!([call]), "tool_use", 10)),
    );
    chain.at(5, 0);
    assert_eq!(thread_row(chain, one).open_calls, 1);
    let essentials = "Answered in the thread. Waiting on nobody.";
    answer(
        chain,
        asked_for(chain, one).id,
        Answer::Output(reply(says(essentials), "end_turn", 10)),
    );
    let [merged] = &merged_into(chain, main)[..] else {
        panic!("{:?}", merged_into(chain, main));
    };
    assert!(merged.ends_with(essentials), "{merged}");

    let_call_run(chain, "toolu_p");
    chain.at(6, 0);
    assert_eq!(thread_row(chain, one).open_calls, 0);
    assert_eq!(merged_into(chain, main).len(), 1);
}

#[test]
fn an_agent_whose_front_matter_turns_branches_off_keeps_one_conversation() {
    let world = world();
    let chain = &world.chain;
    let main = world.opened("m1", "hello from general", Some(WINDOW));
    chain.at(3, 0);
    model_says(chain, says("Noted."), "end_turn");
    mention(&world, "q1", "first question");

    let [only] = world.threads().try_into().unwrap();
    assert_eq!(only.id, main);
    assert!(md(&scout()).contains("branches = false\n"));
    let manual = manual_of(chain, &asked_for(chain, main));
    assert!(!manual.contains("opens a branch"), "{manual}");
}

#[test]
fn a_message_that_ends_the_canonical_ones_wait_wakes_it_and_opens_no_branch() {
    let world = schemed();
    let chain = &world.chain;
    commit(chain, ADA, CONFIG, &branching(&scout()));
    let main = world.opened("m1", "ask Ada", Some(WINDOW));
    let wait = json!({ "event": { "message": { "channel": "general", "mentions_me": true } } });
    turn(&world, 3, &[("w1", "wait_for", wait)]);
    let wait = answered(chain, main, "w1")["wait"].as_u64().unwrap();
    assert!(assigned(chain, SERVICE).is_empty());

    chain.at(5, 0);
    mention(&world, "q1", "here is the answer");

    let [only] = world.threads().try_into().unwrap();
    assert_eq!(only.id, main);
    assert_eq!(assigned(chain, SERVICE).len(), 1, "one conversation asks");
    let over = format!("Wait {wait} is over");
    let woke = frames(chain, main)
        .into_iter()
        .chain(held(chain, main))
        .any(|body| body.text().starts_with(&over));
    assert!(woke, "{:?}", frames(chain, main));
}

#[test]
fn a_branch_that_compacts_is_told_again_what_it_is_for() {
    let world = world();
    let chain = &world.chain;
    let config = Config {
        compact_at: Some(1000),
        ..scout()
    };
    commit(chain, ADA, CONFIG, &branching(&config));
    let main = world.opened("m1", "hello from general", Some(WINDOW));
    chain.at(3, 0);
    model_says(chain, says("Noted."), "end_turn");
    mention(&world, "q1", "first question");
    let one = at(chain, world.agent, "chat/general/2").expect("a branch");
    chain.at(4, 0);
    let to_one = asked_for(chain, one);
    answer(
        chain,
        to_one.id,
        Answer::Output(reply(says("Answered."), "end_turn", 1000)),
    );
    reply_in(&world, "q2", 2, "and a follow-up");
    chain.at(5, 0);
    summarized(chain, "Ada asked a first question and it was answered.");
    let row = thread_row(chain, one);
    assert!(row.summary.is_some(), "the branch compacted");

    let after = said_to(chain, &asked_for(chain, one));
    let told =
        format!("This conversation, {one}, is a branch of your canonical conversation {main}");
    assert!(after.iter().any(|text| text.contains(&told)), "{after:?}");
    assert!(
        after.iter().all(|text| !text.ends_with("first question")),
        "the summary covers the thread's first message: {after:?}"
    );
}

#[test]
fn a_direct_message_with_a_mention_and_a_listened_top_level_message_stay_with_the_canonical_one() {
    let world = world();
    let chain = &world.chain;
    let hears = Config {
        listen: vec!["general".into()],
        ..scout()
    };
    commit(chain, ADA, CONFIG, &branching(&hears));
    let main = world.opened("m1", "hello from general", Some(WINDOW));
    chain.at(3, 0);
    model_says(chain, says("Noted."), "end_turn");
    let open = chat::Op::CreateDmChannel {
        counterpart: world.agent,
        name: "scout".into(),
    };
    chain.submit(signed(ADA), chat::PROGRAM, &open).unwrap();
    let room = chat::dm_channel_id(world.ada, world.agent);
    world.post(
        ADA,
        &room,
        "d1",
        &format!("<@{}> a word in private", world.agent),
    );
    world.post(ADA, "general", "t1", "news for everyone");

    let [only] = world.threads().try_into().unwrap();
    assert_eq!(only.id, main);
    let heard: Vec<String> = frames(chain, main)
        .into_iter()
        .chain(held(chain, main))
        .map(|body| body.text())
        .collect();
    assert!(
        heard.iter().any(|text| text.ends_with("a word in private")),
        "{heard:?}"
    );
    assert!(
        heard.iter().any(|text| text.ends_with("news for everyone")),
        "{heard:?}"
    );
}

#[test]
fn a_branch_bound_to_one_more_place_is_told_so_and_hears_it() {
    let world = world();
    let chain = &world.chain;
    canonical(&world);
    mention(&world, "q1", "first question");
    let one = at(chain, world.agent, "chat/general/2").expect("the thread's branch");
    let room = chat::Op::CreateChannel {
        channel_id: "j-b".into(),
        name: "j-b".into(),
        post_policy: chat::PostPolicy::Open,
    };
    chain.submit(signed(ADA), chat::PROGRAM, &room).unwrap();
    let bind = Op::Bind {
        thread: one,
        place: Place::Channel {
            channel: "j-b".into(),
        },
    };
    chain.submit(signed(ADA), PROGRAM, &bind).unwrap();
    let told = format!(
        "This conversation, {one}, is also bound to chat channel j-b: every message from there \
         arrives here too. Answer it there: chat_post to channel j-b, with reply_to for a \
         message's thread."
    );
    let notes = merged_into(chain, one);
    assert!(notes.contains(&told), "{notes:?}");
    assert_eq!(at(chain, world.agent, "chat/j-b"), Some(one));
}
