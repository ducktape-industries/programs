use super::*;
use crate::state::{OPEN_BY_AGENT, newest_first};

fn answered(world: &World, id: &str, text: &str) -> u64 {
    let thread = world.opened(id, text, Some(WINDOW));
    world.chain.at(3, 0);
    model_says(
        &world.chain,
        json!([{ "type": "text", "text": "Noted." }]),
        "end_turn",
    );
    thread
}

fn current(chain: &MockChain, agent: AccountNumber) -> Option<u64> {
    let Reply::Agent(Some(setup)) = chain.query(PROGRAM, &Query::Agent { agent }).unwrap() else {
        panic!()
    };
    setup.current
}

pub(super) fn thread_at(chain: &MockChain, agent: AccountNumber, place: &str) -> Option<u64> {
    let asked = Query::ThreadAt {
        agent,
        place: place.into(),
    };
    let Reply::Thread(row) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!()
    };
    row.map(|row| row.id)
}

pub(super) fn renewed(chain: &MockChain, key: &[u8], op: &Op) -> Result<u64, Error> {
    chain
        .submit(signed(key), PROGRAM, op)
        .map(|output| abi::decode(&output).unwrap())
}

fn texts(messages: &[Value]) -> Vec<String> {
    messages
        .iter()
        .flat_map(|message| message["content"].as_array().unwrap().clone())
        .filter_map(|block| block["text"].as_str().map(str::to_owned))
        .collect()
}

fn asked_for(chain: &MockChain, thread: u64) -> Called {
    let deliver = model::Delivery::Batches {
        deliver: crate::streamed_batch_as(thread),
    };
    called(chain)
        .into_iter()
        .find(|row| row.delivery == deliver)
        .expect("the thread's model call is open")
}

pub(super) fn room(world: &World, id: &str) {
    let op = chat::Op::CreateChannel {
        channel_id: id.into(),
        name: id.into(),
        post_policy: chat::PostPolicy::Open,
    };
    world.chain.submit(signed(ADA), chat::PROGRAM, &op).unwrap();
}

pub(super) fn in_room(channel: &str) -> Place {
    Place::Channel {
        channel: channel.into(),
    }
}

pub(super) fn bind(world: &World, key: &[u8], place: Place) -> Result<u64, Error> {
    let open = Op::OpenThread {
        agent: world.agent,
        place,
    };
    renewed(&world.chain, key, &open)
}

fn say_in(world: &World, channel: &str, id: &str, text: &str) {
    world.post(ADA, channel, id, &format!("<@{}> {text}", world.agent));
}

fn reply_in(world: &World, channel: &str, id: &str, root: u64, text: &str) {
    let op = ::conversations::Op::Post {
        at: ::conversations::Address::in_thread(chat::room(channel), Some(root)),
        message_id: id.into(),
        blocks: ::conversations::parse_message(&format!("<@{}> {text}", world.agent)),
        in_timeline: false,
    };
    world
        .chain
        .submit(signed(ADA), ::conversations::PROGRAM, &op)
        .unwrap();
}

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

fn bound(chain: &MockChain, agent: AccountNumber) -> Vec<u64> {
    let asked = Query::Bound {
        agent,
        page: PageRequest::every(),
    };
    let Reply::Threads(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!()
    };
    page.items.into_iter().map(|row| row.id).collect()
}

fn calls(chain: &MockChain, thread: u64) -> Vec<String> {
    let asked = Query::Calls {
        thread,
        page: PageRequest::every(),
    };
    let Reply::Calls(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!()
    };
    page.items.into_iter().map(|row| row.id).collect()
}

fn says(text: &str) -> Value {
    json!([{ "type": "text", "text": text }])
}

#[test]
fn every_person_and_every_place_continue_the_agents_canonical_conversation() {
    let world = world();
    let chain = &world.chain;
    let thread = answered(&world, "m1", "hello from general");
    let open = chat::Op::CreateDmChannel {
        counterpart: world.agent,
        name: "scout".into(),
    };
    chain.submit(signed(ADA), chat::PROGRAM, &open).unwrap();
    let room = chat::dm_channel_id(world.ada, world.agent);
    world.post(ADA, &room, "d1", "and a word in private");
    answering(
        &world,
        ::program::Ownership::Listed(vec![::program::Party::Account(world.bo)]),
    );
    world.post(BO, "general", "b1", &format!("<@{}> me too", world.agent));

    let [only] = world.threads().try_into().unwrap();
    assert_eq!(only.id, thread);
    assert_eq!(current(chain, world.agent), Some(thread));
    assert_eq!(thread_at(chain, world.agent, "chat/general"), Some(thread));
    assert_eq!(
        thread_at(chain, world.agent, &format!("chat/{room}")),
        Some(thread)
    );
    let (request, _) = open_request(chain);
    let said = texts(
        provider_body(chain, &request)["messages"]
            .as_array()
            .unwrap(),
    );
    let ada = format!(
        "heard owed=2 from=\"Ada (account {})\" why=direct at=\"Ada · Scout\" post=ducktape-industries/chat:room:{room} ",
        world.ada
    );
    let bo = format!(
        " from=\"Bo (account {})\" why=mention at=\"general\"",
        world.bo
    );
    assert!(said.iter().any(|text| text.starts_with(&ada)), "{said:?}");
    let waiting: Vec<String> = held(chain, thread).iter().map(Body::text).collect();
    assert!(
        waiting
            .iter()
            .any(|text| text.starts_with("heard owed=") && text.contains(&bo)),
        "{waiting:?}"
    );
    let asked = provider_body(chain, &request);
    let (conversation, _) = system_parts(&asked);
    assert!(
        conversation.starts_with(&format!(
            "- Conversation: conversation {thread}. It is your canonical conversation: every message to you arrives here"
        )),
        "{conversation}"
    );
    assert!(bound(chain, world.agent).is_empty());
}

#[test]
fn a_list_leaves_a_new_conversation_to_its_manager_and_the_old_one_stays_readable() {
    let world = world();
    let chain = &world.chain;
    let first = answered(&world, "m1", "remember the plan");
    let before = frames(chain, first);
    let new = Op::NewThread { agent: world.agent };
    let owner = ::program::Ownership::Owner;
    let key = crate::conversation_key(world.agent);
    set_list(chain, ADA, PROGRAM, key, owner);
    let refused = renewed(chain, BO, &new).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);

    let second = renewed(chain, ADA, &new).unwrap();
    assert_ne!(second, first);
    assert_eq!(current(chain, world.agent), Some(second));
    let old = thread_row(chain, first);
    assert!(
        old.closed,
        "an idle conversation that is no longer current closes"
    );
    assert_eq!(frames(chain, first), before);

    world.mention("m2", "what plan?");
    assert!(
        frames(chain, first) == before,
        "the old conversation hears nothing more"
    );
    let heard: Vec<Body> = frames(chain, second)
        .into_iter()
        .chain(held(chain, second))
        .collect();
    let [said] = &heard[..] else {
        panic!("{heard:?}");
    };
    assert!(said.text().ends_with("what plan?"), "{said:?}");
    assert_eq!(thread_row(chain, second).place, "");
}

#[test]
fn only_its_manager_starts_an_agents_conversation_until_a_list_names_more_and_a_claimed_policy_narrows_it()
 {
    let mut world = world();
    world.chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    let chain = &world.chain;
    let agent = world.agent;
    let new = Op::NewThread { agent };
    let fork = Op::ForkThread { agent };
    for (op, named) in [(&new, "NewThread"), (&fork, "ForkThread")] {
        let refused = renewed(chain, BO, op).unwrap_err();
        assert_eq!(
            refused.code,
            code::UNAUTHORIZED,
            "{named}: a stranger starts none of an agent's conversations"
        );
    }
    assert_eq!(current(chain, agent), None);
    let started = renewed(chain, ADA, &new).unwrap();
    assert_eq!(current(chain, agent), Some(started));

    let key = crate::conversation_key(agent);
    let bo_too = ::program::Ownership::Listed(vec![::program::Party::Account(world.bo)]);
    set_list(chain, ADA, PROGRAM, key, bo_too);
    let started = renewed(chain, BO, &new).unwrap();
    assert_eq!(current(chain, agent), Some(started));

    chain
        .submit(signed(ADA), PROGRAM, &Op::ClaimConversations { agent })
        .unwrap();
    let mine = ownership::Op::Create {
        name: "mine".into(),
        write: ownership::Writers::Owner,
    };
    let made = chain
        .submit(signed(ADA), ownership::PROGRAM, &mine)
        .unwrap();
    let relink = ownership::Op::Relink {
        program: PROGRAM.into(),
        key: crate::state::CONVERSATIONS.key(&agent),
        policy: abi::decode(&made).unwrap(),
    };
    chain
        .submit(signed(ADA), ownership::PROGRAM, &relink)
        .unwrap();
    let refused = renewed(chain, BO, &new).unwrap_err();
    assert_eq!(
        refused.code,
        code::UNAUTHORIZED,
        "the claimed row's policy narrows it too"
    );
    renewed(chain, ADA, &new).unwrap();
}

#[test]
fn only_its_manager_closes_renews_or_binds_an_agents_conversation_until_its_list_names_more() {
    let world = world();
    let chain = &world.chain;
    room(&world, "j-a");
    room(&world, "j-b");
    let a = bind(&world, BO, in_room("j-a")).unwrap();
    let close = Op::Close { thread: a };
    let renew = Op::Renew { thread: a };
    let to_b = Op::Bind {
        thread: a,
        place: in_room("j-b"),
    };
    for (op, named) in [(&close, "Close"), (&renew, "Renew"), (&to_b, "Bind")] {
        let refused = chain.submit(signed(BO), PROGRAM, op).unwrap_err();
        assert_eq!(
            refused.code,
            code::UNAUTHORIZED,
            "{named}: {}",
            refused.message
        );
    }
    assert!(!thread_row(chain, a).closed);
    assert_eq!(thread_at(chain, world.agent, "chat/j-b"), None);

    chain.submit(signed(ADA), PROGRAM, &to_b).unwrap();
    assert_eq!(thread_at(chain, world.agent, "chat/j-b"), Some(a));

    let anyone = ::program::Ownership::Anyone;
    set_list(chain, ADA, PROGRAM, crate::thread_key(a), anyone);
    chain.submit(signed(BO), PROGRAM, &close).unwrap();
    assert!(thread_row(chain, a).closed);
}

pub(super) fn names_owners(world: &World, members: Vec<AccountNumber>) {
    let owners = ownership::Op::CreateGroup {
        name: "owners".into(),
        manager: ownership::Party::Account(world.ada),
        members,
    };
    let chain = &world.chain;
    let made = chain
        .submit(signed(ADA), ownership::PROGRAM, &owners)
        .unwrap();
    let group: ownership::GroupId = abi::decode(&made).unwrap();
    let network = ownership::Op::NameOwners { group };
    chain.submit(vote(), ownership::PROGRAM, &network).unwrap();
}

fn vote() -> Origin {
    Origin::Program(::program::MockHost::role(abi::role::VALIDATORS))
}

#[test]
fn a_member_of_the_owners_group_the_vote_names_closes_binds_or_starts_an_agents_conversation() {
    let mut world = world();
    world.chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    let chain = &world.chain;
    let agent = world.agent;
    room(&world, "j-a");
    room(&world, "j-b");
    let a = bind(&world, BO, in_room("j-a")).unwrap();
    let close = Op::Close { thread: a };
    room(&world, "j-c");

    let owners = ownership::Op::CreateGroup {
        name: "owners".into(),
        manager: ownership::Party::Account(world.ada),
        members: vec![world.bo],
    };
    let made = chain
        .submit(signed(ADA), ownership::PROGRAM, &owners)
        .unwrap();
    let group: ownership::GroupId = abi::decode(&made).unwrap();
    let refused = chain.submit(signed(BO), PROGRAM, &close).unwrap_err();
    assert_eq!(
        refused.code,
        code::UNAUTHORIZED,
        "a group no one named passes nothing: {}",
        refused.message
    );
    let its_program = Origin::Program(chat::PROGRAM.into());
    let to_c = Op::BindFor {
        account: world.bo,
        thread: a,
        place: in_room("j-c"),
    };
    let refused = chain
        .submit(its_program.clone(), PROGRAM, &to_c)
        .unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED, "{}", refused.message);

    let kept = crate::state::OWNERS;
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    kept.put(&ctx, &group);
    let Reply::Owners(named_before) = chain.query(PROGRAM, &Query::Owners).unwrap() else {
        panic!("Owners answers as Owners")
    };
    assert_eq!(named_before, Some(group), "until ownership names one");
    let by_a_member = chain.submit(signed(BO), PROGRAM, &Op::NewThread { agent });
    assert!(by_a_member.is_ok(), "{by_a_member:?}");
    kept.remove(&chain.host(PROGRAM).exec(chain.env(PROGRAM)));

    let named = ownership::Op::NameOwners { group };
    chain.submit(vote(), ownership::PROGRAM, &named).unwrap();
    let Reply::Owners(named) = chain.query(PROGRAM, &Query::Owners).unwrap() else {
        panic!("Owners answers as Owners")
    };
    assert_eq!(named, Some(group));

    let to_b = Op::Bind {
        thread: a,
        place: in_room("j-b"),
    };
    chain.submit(signed(BO), PROGRAM, &to_b).unwrap();
    assert_eq!(thread_at(chain, agent, "chat/j-b"), Some(a));
    chain.submit(its_program, PROGRAM, &to_c).unwrap();
    assert_eq!(thread_at(chain, agent, "chat/j-c"), Some(a));
    let started = renewed(chain, BO, &Op::NewThread { agent }).unwrap();
    assert_eq!(current(chain, agent), Some(started));
    let forked = renewed(chain, BO, &Op::ForkThread { agent }).unwrap();
    assert_eq!(current(chain, agent), Some(forked));
    chain.submit(signed(BO), PROGRAM, &close).unwrap();
    assert!(thread_row(chain, a).closed);
}

#[test]
fn a_conversation_for_an_account_that_is_no_agent_is_not_found() {
    let world = world();
    let refused = renewed(&world.chain, ADA, &Op::NewThread { agent: world.bo }).unwrap_err();
    assert_eq!(refused.code, code::NOT_FOUND);
}

#[test]
fn a_conversation_superseded_mid_answer_finishes_its_answer_then_closes() {
    let world = world();
    let chain = &world.chain;
    let first = world.opened("m1", "long question", Some(WINDOW));
    let second = renewed(chain, ADA, &Op::NewThread { agent: world.agent }).unwrap();
    assert!(!thread_row(chain, first).closed, "its loop is still asking");
    world.mention("m2", "a fresh start");
    assert_eq!(called(chain).len(), 2);
    chain.at(3, 0);
    let late = reply(
        json!([{ "type": "text", "text": "Long answer." }]),
        "end_turn",
        10,
    );
    answer(chain, &asked_for(chain, first), Answer::Output(late));
    let old = thread_row(chain, first);
    assert!(old.closed);
    assert!(matches!(
        frames(chain, first).last(),
        Some(Body::Turn { .. })
    ));
    assert_eq!(current(chain, world.agent), Some(second));
    assert!(!thread_row(chain, second).closed);
}

#[test]
fn a_fork_begins_from_the_current_conversations_context() {
    let world = world();
    let chain = &world.chain;
    let refused = renewed(chain, ADA, &Op::ForkThread { agent: world.agent }).unwrap_err();
    assert_eq!(refused.code, code::NOT_FOUND);
    let first = answered(&world, "m1", "the code word is heron");
    let fork = renewed(chain, ADA, &Op::ForkThread { agent: world.agent }).unwrap();
    assert_eq!(frames(chain, fork), frames(chain, first));
    let row = thread_row(chain, fork);
    assert_eq!(
        row.title,
        format!("conversation {fork}, forked from conversation {first}")
    );
    assert_eq!((row.frames, row.seen), (2, 1));
    assert!(thread_row(chain, first).closed);
    assert_eq!(current(chain, world.agent), Some(fork));

    world.mention("m2", "what was the word?");
    let (request, _) = open_request(chain);
    let said = texts(
        provider_body(chain, &request)["messages"]
            .as_array()
            .unwrap(),
    );
    assert!(said[0].ends_with("the code word is heron"), "{said:?}");
    assert_eq!(said[1], "Noted.");
    assert!(said[2].ends_with("what was the word?"), "{said:?}");
}

#[test]
fn a_fork_leaves_out_a_turn_whose_calls_have_not_all_come_back() {
    let world = world();
    let chain = &world.chain;
    let first = world.opened("m1", "list the files", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([tool_use("toolu_1", "network_accounts", json!({}))]),
        "tool_use",
    );
    let fork = renewed(chain, ADA, &Op::ForkThread { agent: world.agent }).unwrap();
    let copied = frames(chain, fork);
    assert!(matches!(&copied[..], [Body::Heard { .. }]), "{copied:?}");
    assert_eq!(thread_row(chain, fork).seen, 1);
    assert!(!thread_row(chain, first).closed, "its call is still out");
    assert_eq!(thread_row(chain, fork).asking, Asking::Idle);
    assert_eq!(thread_row(chain, first).asking, Asking::Idle);
    assert!(called(chain).is_empty());
    chain
        .submit(signed(ADA), PROGRAM, &Op::Resume { thread: fork })
        .unwrap();
    let (request, _) = open_request(chain);
    let sent = provider_body(chain, &request)["messages"].to_string();
    assert!(
        sent.contains("list the files"),
        "the input the left-out turn answered is asked again: {sent}"
    );
}

#[test]
fn a_fork_of_a_conversation_whose_turn_ended_on_its_post_has_nothing_to_ask_again() {
    let world = world();
    let chain = &world.chain;
    let first = world.opened("m1", "tell them", Some(WINDOW));
    chain.at(3, 0);
    let told = json!({ "at": room_at("general"), "text": "Told." });
    let topic = json!({ "topic": "telling them" });
    model_says(
        chain,
        json!([
            tool_use("toolu_t", "thread_topic", topic),
            tool_use("toolu_1", "post", told)
        ]),
        "tool_use",
    );
    chain.at(4, 0);
    let_call_run(chain, "toolu_t");
    let_call_run(chain, "toolu_1");
    chain.at(5, 0);
    assert!(called(chain).is_empty(), "the turn ended on its post");
    let fork = renewed(chain, ADA, &Op::ForkThread { agent: world.agent }).unwrap();
    assert_eq!(frames(chain, fork), frames(chain, first));
    chain
        .submit(signed(ADA), PROGRAM, &Op::Resume { thread: fork })
        .unwrap();
    assert!(called(chain).is_empty());
}

fn topic(chain: &MockChain, thread: u64) -> Option<String> {
    let Reply::Topic(topic) = chain.query(PROGRAM, &Query::Topic { thread }).unwrap() else {
        panic!()
    };
    topic
}

fn system_parts(asked: &Value) -> (&str, &[Value]) {
    let (last, shared) = asked["system"].as_array().unwrap().split_last().unwrap();
    (last["text"].as_str().unwrap(), shared)
}

fn manual(chain: &MockChain) -> String {
    let (request, _) = open_request(chain);
    provider_body(chain, &request)["system"][1]["text"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn an_agent_is_told_that_an_account_of_a_linked_network_has_no_rights_here_to_lend_it() {
    let world = world();
    world.opened("m1", "hello", Some(WINDOW));
    let told = manual(&world.chain);
    let asked = told.find("- Asks: what an account of this network asks is yours to do");
    let guests = told.find("- Guests: an account whose name has another network's before it");
    assert!(asked.is_some() && asked < guests, "{told}");
    assert!(
        told.contains("It has no rights here, so lend it none"),
        "{told}"
    );
}

#[test]
fn even_an_agent_without_tools_is_told_how_to_answer_about_personal_records() {
    for light in [false, true] {
        let world = world();
        if light {
            super::light::starts_light(&world, &[]);
        }
        let ask = "take out who hasn't come for a month and write me the text message i send them";
        world.opened_owing("m1", ask, Some(WINDOW));
        world.chain.at(3, 0);
        let told = manual(&world.chain);
        for words in [
            "deleting a post can't take that back",
            "when somebody hands you a whole list of people who gave them their details for their work",
            "such as clients, patients, pupils or tenants",
            "say in your first lines who can read the message and the file",
            "how to keep the next list on their own computer instead",
            "Most other work needs no word on who can read it",
            "including people who join later, can read unsealed files",
            "open or unsealed members-only rooms",
            "app shows a direct room with an agent to just the two in it",
            "What you post there from this conversation is open to whoever reads the network's record",
            "only what the person's app encrypts and the answers of your encrypted conversation",
            "do all they asked, with the names and numbers it takes to use it",
            "which pupils were absent, a letter to each family, who works when",
            "Whoever reads your answer here can read the list it came from, so a missing name protects nobody",
            "Leave out only what they didn't ask for, such as a phone number beside each name",
            "where people who can't read the list read your answer, as in a room shared with another network",
            "when the list stands on somebody's own computer or in an encrypted conversation, say the count and where to look",
            "unless they are to be told",
            "not a change to a list that stands here, like one more customer or a new number",
            "nor what a team keeps here for its work, such as orders and repairs",
        ] {
            assert!(told.contains(words), "light={light}, missing: {words}");
        }
    }
}

#[test]
fn the_guides_have_each_heading_the_manual_sends_an_agent_to() {
    let world = world();
    world.opened("m1", "why is chief silent?", Some(WINDOW));
    let told = manual(&world.chain);
    let own = include_str!("../../README.md");
    let halo = include_str!("../../../../system/halo/README.md");
    let workspace = include_str!("../../../../halo-extension-workspace/chain/README.md");
    for (guide, heading) in [
        (own, "## What an agent is told, and what it remembers"),
        (own, "## An agent that does not answer"),
        (own, "## Later, and when something happens"),
        (halo, "## When a computer is in trouble"),
        (workspace, "## Open a folder to an agent"),
    ] {
        assert!(told.contains(heading), "the manual names no {heading}");
        assert!(guide.lines().any(|line| line == heading), "{heading}");
    }
}

#[test]
fn an_agent_reads_before_it_writes_a_rule_that_one_says_what_it_is_for() {
    let world = world();
    world.opened("m1", "no sales figures in #orders", Some(WINDOW));
    let told = manual(&world.chain);
    let guide: Vec<&str> = include_str!("../../README.md").split_whitespace().collect();
    let example = "\"customers read #orders, so what we earn stays out of it\"";
    assert!(
        told.contains("Write what it is for, and it decides the case nobody thought of too"),
        "{told}"
    );
    assert!(told.contains(example), "{told}");
    assert!(
        guide.join(" ").contains(example),
        "the guide shows it by another example"
    );
}

#[test]
fn the_agent_says_in_one_line_what_its_conversation_is_about_and_the_manual_names_its_tool() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "why is payments slow?", Some(WINDOW));
    let before = manual(chain);
    assert!(
        before.contains("- Topic: thread_topic sets one line on what this conversation is about"),
        "{before}"
    );
    assert_eq!(topic(chain, thread), None);
    chain.at(3, 0);
    let calls = json!([
        tool_use(
            "toolu_t",
            "thread_topic",
            json!({ "topic": "  Finding why payments is slow " })
        ),
        tool_use("toolu_two", "thread_topic", json!({ "topic": "one\ntwo" })),
        tool_use("toolu_blank", "thread_topic", json!({ "topic": "  " })),
        tool_use(
            "toolu_long",
            "thread_topic",
            json!({ "topic": "x".repeat(121) })
        ),
    ]);
    model_says(chain, calls, "tool_use");
    chain.at(4, 0);
    for call in ["toolu_t", "toolu_two", "toolu_blank", "toolu_long"] {
        let_call_run(chain, call);
    }
    assert_eq!(
        result_of(chain, thread, "toolu_t"),
        (crate::tools::NIL_ANSWER.to_owned(), false)
    );
    let (two, failed) = result_of(chain, thread, "toolu_two");
    assert!(failed && two.contains("a topic is one line"), "{two}");
    let (blank, failed) = result_of(chain, thread, "toolu_blank");
    assert!(
        failed && blank.contains("a topic is a line of words"),
        "{blank}"
    );
    let (long, failed) = result_of(chain, thread, "toolu_long");
    assert!(
        failed && long.contains("a topic is at most 120 characters; this one is 121"),
        "{long}"
    );
    assert_eq!(
        topic(chain, thread).as_deref(),
        Some("Finding why payments is slow"),
        "a refused topic keeps the one before"
    );
    assert_eq!(
        manual(chain),
        before,
        "the system prompt stays as it was, so its cache holds"
    );

    chain.at(5, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Found it." }]),
        "end_turn",
    );
    let fork = renewed(chain, ADA, &Op::ForkThread { agent: world.agent }).unwrap();
    assert_eq!(topic(chain, fork), topic(chain, thread));
}

#[test]
fn a_harness_link_reads_as_its_agent_s_name_or_its_conversation_s_topic() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "why is payments slow?", Some(WINDOW));
    let place = thread_row(chain, thread).place;
    let agent = world.agent.to_string();
    let at_place = |topic: Option<&str>| {
        let mut path = vec![agent.clone()];
        path.extend(place.split('/').map(str::to_owned));
        (path, topic.map(str::to_owned))
    };
    let read = |paths: &[Vec<String>]| {
        conformance::labels::read_by::<Harness>(paths, 2, |body| chain.query_bytes(PROGRAM, body))
    };
    let scout = Some("Scout".to_owned());
    let mut expected = vec![
        (vec![agent.clone()], scout.clone()),
        (vec!["create".to_owned(), agent.clone()], scout.clone()),
        (vec![agent.clone(), "metrics".to_owned()], scout.clone()),
        (vec!["scout".to_owned()], None),
        (vec!["999999".to_owned()], None),
    ];
    expected.sort();
    let paths: Vec<Vec<String>> = expected.iter().map(|(path, _)| path.clone()).collect();
    assert_eq!(read(&paths), expected);

    chain.at(3, 0);
    let calls = json!([tool_use(
        "toolu_t",
        "thread_topic",
        json!({ "topic": "Finding why payments is slow" })
    )]);
    model_says(chain, calls, "tool_use");
    chain.at(4, 0);
    let_call_run(chain, "toolu_t");
    let (path, topic) = at_place(Some("Finding why payments is slow"));
    assert_eq!(read(std::slice::from_ref(&path)), vec![(path, topic)]);
}

#[test]
fn two_bound_conversations_run_at_once_and_keep_their_inputs_calls_and_context_apart() {
    let world = world();
    let chain = &world.chain;
    super::network_context::told_of_a_network(chain);
    let canonical = answered(&world, "m1", "hello from general");
    let before = frames(chain, canonical);
    room(&world, "j-a");
    room(&world, "j-b");
    let a = bind(&world, ADA, in_room("j-a")).unwrap();
    let b = bind(&world, ADA, in_room("j-b")).unwrap();
    assert_eq!(current(chain, world.agent), Some(canonical));
    say_in(&world, "j-a", "a1", "list the root");
    say_in(&world, "j-b", "b1", "say hi");
    assert_eq!(called(chain).len(), 2, "both conversations ask at once");
    let (to_a, to_b) = (asked_for(chain, a), asked_for(chain, b));
    let asked_a = provider_body(chain, &to_a);
    let asked_b = provider_body(chain, &to_b);
    assert_eq!(asked_a["tools"], asked_b["tools"]);
    let (here_a, shared_a) = system_parts(&asked_a);
    let (here_b, shared_b) = system_parts(&asked_b);
    assert_eq!(
        shared_a, shared_b,
        "everything before the last block is shared"
    );
    let last_shared = shared_a.last().unwrap();
    assert_eq!(last_shared["cache_control"]["type"], "ephemeral");
    let networks = last_shared["text"].as_str().unwrap();
    assert!(
        networks.ends_with("## Network\nA test network."),
        "{networks}"
    );
    for (here, thread, room) in [(here_a, a, "j-a"), (here_b, b, "j-b")] {
        assert!(
            here.starts_with(&format!(
                "- Conversation: conversation {thread}, bound to chat channel {room}. It is one of several conversations you hold at once"
            )),
            "{here}"
        );
        assert!(
            here.contains(r#"Answer there: post at {"#)
                && here.contains(&format!(r#""id":"{room}""#)),
            "{here}"
        );
    }
    let to_b_said = texts(asked_b["messages"].as_array().unwrap());
    assert!(
        to_b_said.iter().all(|text| !text.contains("list the root")),
        "{to_b_said:?}"
    );

    chain.at(4, 0);
    let call = tool_use("toolu_a", "network_accounts", json!({}));
    answer(
        chain,
        &to_a,
        Answer::Output(reply(json!([call]), "tool_use", 10)),
    );
    answer(
        chain,
        &to_b,
        Answer::Output(reply(says("Hi."), "end_turn", 20)),
    );
    assert_eq!(calls(chain, a), ["toolu_a"]);
    assert!(calls(chain, b).is_empty());
    assert_eq!(thread_row(chain, a).context, Context::Measured(18));
    assert_eq!(thread_row(chain, b).context, Context::Measured(28));
    let idle = thread_row(chain, b);
    assert_eq!((idle.asking, idle.closed), (Asking::Idle, false));

    chain.at(5, 0);
    let_call_run(chain, "toolu_a");
    let again = asked_for(chain, a);
    let said = texts(provider_body(chain, &again)["messages"].as_array().unwrap());
    assert!(said[0].ends_with("list the root"), "{said:?}");
    assert!(said.iter().all(|text| !text.contains("say hi")), "{said:?}");
    let [heard_a] = &posts(chain, a)[..] else {
        panic!("{:?}", posts(chain, a));
    };
    assert!(heard_a.ends_with("list the root"), "{heard_a}");
    let [heard_b] = &posts(chain, b)[..] else {
        panic!("{:?}", posts(chain, b));
    };
    assert!(heard_b.ends_with("say hi"), "{heard_b}");
    assert_eq!(frames(chain, canonical), before);
}

#[test]
fn an_input_goes_to_the_conversation_bound_to_its_thread_then_its_channel_else_the_canonical_one() {
    let world = world();
    let chain = &world.chain;
    room(&world, "j-a");
    say_in(&world, "j-a", "a1", "start a thread");
    let canonical = current(chain, world.agent).expect("the first mention opens the canonical one");
    let whole = bind(&world, ADA, in_room("j-a")).unwrap();
    let within = Place::Thread {
        channel: "j-a".into(),
        root: 1,
    };
    let within = bind(&world, ADA, within).unwrap();
    reply_in(&world, "j-a", "a2", 1, "in the thread");
    say_in(&world, "j-a", "a3", "on top");
    world.post(
        ADA,
        "general",
        "g1",
        &format!("<@{}> elsewhere", world.agent),
    );

    let [in_thread] = &posts(chain, within)[..] else {
        panic!("{:?}", posts(chain, within));
    };
    assert!(in_thread.ends_with("in the thread"), "{in_thread}");
    let [on_top] = &posts(chain, whole)[..] else {
        panic!("{:?}", posts(chain, whole));
    };
    assert!(on_top.ends_with("on top"), "{on_top}");
    let heard = posts(chain, canonical);
    assert_eq!(heard.len(), 2, "{heard:?}");
    assert!(heard[0].ends_with("start a thread"), "{heard:?}");
    assert!(heard[1].ends_with("elsewhere"), "{heard:?}");
    assert_eq!(current(chain, world.agent), Some(canonical));
    let mut listed = bound(chain, world.agent);
    listed.sort();
    assert_eq!(listed, [whole, within]);
    assert_eq!(thread_at(chain, world.agent, "chat/j-a/1"), Some(within));
    assert_eq!(thread_at(chain, world.agent, "chat/j-a"), Some(whole));
    assert_eq!(
        thread_at(chain, world.agent, "chat/general"),
        Some(canonical)
    );
    assert_eq!(
        thread_row(chain, within).title,
        format!("conversation {within}, bound to the thread of message 1 in chat channel j-a")
    );
}

#[test]
fn closing_a_bound_conversation_sends_its_place_back_to_the_canonical_one() {
    let world = world();
    let chain = &world.chain;
    room(&world, "j-a");
    let a = bind(&world, ADA, in_room("j-a")).unwrap();
    say_in(&world, "j-a", "a1", "first");
    assert_eq!(posts(chain, a).len(), 1);
    assert_eq!(
        current(chain, world.agent),
        None,
        "a bound conversation is never the canonical one"
    );
    chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread: a })
        .unwrap();
    assert!(bound(chain, world.agent).is_empty());

    say_in(&world, "j-a", "a2", "second");
    let canonical = current(chain, world.agent).expect("the place's input opens the canonical one");
    assert_ne!(canonical, a);
    let [heard] = &posts(chain, canonical)[..] else {
        panic!("{:?}", posts(chain, canonical));
    };
    assert!(heard.ends_with("second"), "{heard}");
    assert_eq!(
        posts(chain, a).len(),
        1,
        "the closed conversation hears nothing more"
    );
    assert_eq!(thread_at(chain, world.agent, "chat/j-a"), Some(canonical));
    let again = bind(&world, ADA, in_room("j-a")).unwrap();
    assert!(again != a && again != canonical);
}

#[test]
fn close_bound_closes_every_conversation_bound_to_a_resource_or_a_thread_in_it_and_no_other() {
    let world = world();
    let chain = &world.chain;
    room(&world, "j-a");
    room(&world, "j-b");
    say_in(&world, "j-a", "a1", "start a thread");
    let whole = bind(&world, ADA, in_room("j-a")).unwrap();
    let within = Place::Thread {
        channel: "j-a".into(),
        root: 1,
    };
    let within = bind(&world, ADA, within).unwrap();
    let other = bind(&world, ADA, in_room("j-b")).unwrap();
    let resource = crate::timelines::address_of("j-a").unwrap().resource;
    let close = Op::CloseBound {
        resource: resource.clone(),
    };
    chain.submit(signed(ADA), PROGRAM, &close).unwrap();
    assert!(thread_row(chain, whole).closed);
    assert!(thread_row(chain, within).closed);
    assert!(!thread_row(chain, other).closed);
    assert_eq!(bound(chain, world.agent), [other]);
    chain
        .submit(signed(ADA), PROGRAM, &close)
        .expect("with none bound there it changes nothing");
    assert!(!thread_row(chain, other).closed);
}

#[test]
fn the_program_a_resource_names_gives_an_agent_one_conversation_there_that_hears_it() {
    let world = world();
    let chain = &world.chain;
    room(&world, "j-a");
    manager_only(&world);
    given_work(&world, "j-a", world.bo);
    assert!(
        bound(chain, world.agent).is_empty(),
        "an account the agent does not answer gives it nothing"
    );

    has_work(&world, &chat::room("j-a"), world.bo, &[]);
    given_work(&world, "j-a", world.ada);
    let given = bound(chain, world.agent);
    assert_eq!(given.len(), 1, "{given:?}");
    let handoff = posts(chain, given[0]);
    assert!(
        handoff.len() == 1 && handoff[0].contains("given to you"),
        "the handoff is its first input: {handoff:?}"
    );
    chain.at(2, 0);
    learn(chain, Some(WINDOW));
    asked_for(chain, given[0]);
    given_work(&world, "j-a", world.ada);
    assert_eq!(bound(chain, world.agent), given);
    assert_eq!(
        posts(chain, given[0]),
        handoff,
        "given again, it is told nothing"
    );

    say_in(&world, "j-a", "a1", "the work");
    assert!(
        posts(chain, given[0])
            .iter()
            .any(|text| text.ends_with("the work")),
        "what reaches the agent there goes to the conversation it was given"
    );
}

#[test]
fn an_agent_given_a_resource_by_its_own_act_gets_its_conversation_whomever_it_answers() {
    let world = world();
    let chain = &world.chain;
    room(&world, "j-a");
    manager_only(&world);
    given_work(&world, "j-a", world.agent);
    let given = bound(chain, world.agent);
    assert_eq!(given.len(), 1, "{given:?}");
}

#[test]
fn the_program_a_resource_names_closes_what_is_bound_there_whatever_the_agents_list_says() {
    let mut world = world();
    world.chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    let chain = &world.chain;
    let agent = world.agent;
    room(&world, "j-a");
    let a = bind(&world, ADA, in_room("j-a")).unwrap();
    chain
        .submit(signed(ADA), PROGRAM, &Op::ClaimConversations { agent })
        .unwrap();
    let resource = crate::timelines::address_of("j-a").unwrap().resource;
    let close = Op::CloseBound {
        resource: resource.clone(),
    };
    let another = ::program::Origin::Program("another".into());
    let refused = chain.submit(another, PROGRAM, &close).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED, "{}", refused.message);
    assert!(!thread_row(chain, a).closed);
    let its_own = ::program::Origin::Program(resource.program.as_str().into());
    chain.submit(its_own, PROGRAM, &close).unwrap();
    assert!(thread_row(chain, a).closed);
    assert!(bound(chain, agent).is_empty());
}

#[test]
fn a_message_to_one_running_conversation_is_held_there_and_the_other_never_sees_it() {
    let world = world();
    let chain = &world.chain;
    answered(&world, "m1", "hello");
    room(&world, "j-a");
    room(&world, "j-b");
    let a = bind(&world, ADA, in_room("j-a")).unwrap();
    let b = bind(&world, ADA, in_room("j-b")).unwrap();
    say_in(&world, "j-a", "a1", "task a");
    say_in(&world, "j-b", "b1", "task b");
    let (to_a, to_b) = (asked_for(chain, a), asked_for(chain, b));
    say_in(&world, "j-a", "a2", "STEER: change course");
    let [steer] = &held(chain, a)[..] else {
        panic!("{:?}", held(chain, a));
    };
    assert!(steer.text().ends_with("STEER: change course"));
    assert!(held(chain, b).is_empty());

    chain.at(4, 0);
    answer(
        chain,
        &to_b,
        Answer::Output(reply(says("Done with b."), "end_turn", 10)),
    );
    assert_eq!(called(chain).len(), 1, "b has nothing more to ask");
    answer(
        chain,
        &to_a,
        Answer::Output(reply(says("On a."), "end_turn", 10)),
    );
    let next = asked_for(chain, a);
    let said = texts(provider_body(chain, &next)["messages"].as_array().unwrap());
    assert!(
        said.last().unwrap().ends_with("STEER: change course"),
        "{said:?}"
    );
    let [only] = &posts(chain, b)[..] else {
        panic!("{:?}", posts(chain, b));
    };
    assert!(only.ends_with("task b"), "{only}");
}

#[test]
fn anyone_opens_a_conversation_once_at_a_place_that_exists() {
    let world = world();
    let chain = &world.chain;
    room(&world, "j-a");
    let a = bind(&world, BO, in_room("j-a")).unwrap();
    let row = thread_row(chain, a);
    assert_eq!((row.place.as_str(), row.manager), ("chat/j-a", world.ada));
    assert_eq!(
        row.title,
        format!("conversation {a}, bound to chat channel j-a")
    );
    assert_eq!(
        current(chain, world.agent),
        None,
        "opening one leaves the canonical conversation alone"
    );

    let twice = bind(&world, ADA, in_room("j-a")).unwrap();
    assert_eq!(twice, a, "the conversation open there stands for both");
    let nowhere = bind(&world, ADA, in_room("nowhere")).unwrap_err();
    assert_eq!(nowhere.code, code::NOT_FOUND);
    let rootless = Place::Thread {
        channel: "j-a".into(),
        root: 9,
    };
    assert_eq!(
        bind(&world, ADA, rootless).unwrap_err().code,
        code::NOT_FOUND
    );
    let no_agent = Op::OpenThread {
        agent: world.bo,
        place: in_room("j-a"),
    };
    assert_eq!(
        renewed(chain, ADA, &no_agent).unwrap_err().code,
        code::NOT_FOUND
    );
    assert_eq!(bound(chain, world.agent), [a]);
}

#[test]
fn a_list_on_its_threads_leaves_closing_them_to_the_agent_or_its_manager() {
    let world = world();
    let chain = &world.chain;
    let canonical = answered(&world, "m1", "hello");
    room(&world, "j-a");
    let a = bind(&world, ADA, in_room("j-a")).unwrap();

    for thread in [canonical, a] {
        let owner = ::program::Ownership::Owner;
        set_list(chain, ADA, PROGRAM, crate::thread_key(thread), owner);
        let refused = chain
            .submit(signed(BO), PROGRAM, &Op::Close { thread })
            .unwrap_err();
        assert_eq!(
            refused.code,
            code::UNAUTHORIZED,
            "a stranger's close would leave the agent's room silent"
        );
        assert!(!thread_row(chain, thread).closed);
    }

    chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread: a })
        .unwrap();
    assert!(thread_row(chain, a).closed);
    assert!(bound(chain, world.agent).is_empty());

    chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread: canonical })
        .unwrap();
    assert!(thread_row(chain, canonical).closed);
}

#[test]
fn where_no_program_fills_the_access_role_a_claimed_rows_policy_decides_and_admits_whom_it_lists() {
    let mut world = world_without_access();
    world.chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    let chain = &world.chain;
    let agent = world.agent;
    let canonical = answered(&world, "m1", "hello");
    room(&world, "j-a");
    let a = bind(&world, ADA, in_room("j-a")).unwrap();
    chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread: a })
        .unwrap();
    assert!(thread_row(chain, a).closed);

    let claim = Op::ClaimConversations { agent };
    chain.submit(signed(ADA), PROGRAM, &claim).unwrap();
    room(&world, "j-b");
    let b = bind(&world, ADA, in_room("j-b")).unwrap();
    for op in [
        Op::Close { thread: canonical },
        Op::Close { thread: b },
        Op::Renew { thread: b },
        Op::NewThread { agent },
        Op::ForkThread { agent },
    ] {
        let refused = chain.submit(signed(BO), PROGRAM, &op).unwrap_err();
        assert_eq!(
            refused.code,
            code::UNAUTHORIZED,
            "{op:?}: {}",
            refused.message
        );
    }
    assert!(!thread_row(chain, canonical).closed);
    assert!(!thread_row(chain, b).closed);
    assert_eq!(current(chain, agent), Some(canonical));
    let close = Op::Close { thread: canonical };
    chain
        .submit(::program::Origin::Root, PROGRAM, &Op::Close { thread: b })
        .unwrap();
    assert!(thread_row(chain, b).closed, "a system frame closes it");

    let listed = ownership::Op::Create {
        name: "bo too".into(),
        write: ownership::Writers::Listed(vec![ownership::Party::Account(world.bo)]),
    };
    let made = chain
        .submit(signed(ADA), ownership::PROGRAM, &listed)
        .unwrap();
    let relink = ownership::Op::Relink {
        program: PROGRAM.into(),
        key: crate::state::CONVERSATIONS.key(&agent),
        policy: abi::decode(&made).unwrap(),
    };
    chain
        .submit(signed(ADA), ownership::PROGRAM, &relink)
        .unwrap();
    chain.submit(signed(BO), PROGRAM, &close).unwrap();
    assert!(
        thread_row(chain, canonical).closed,
        "whom the policy lists closes it"
    );
}

fn may_start(world: &World, account: AccountNumber) -> bool {
    let asked = Query::MayStart {
        agent: world.agent,
        account,
    };
    let Reply::MayStart(may) = world.chain.query(PROGRAM, &asked).unwrap() else {
        panic!("MayStart answers whether")
    };
    may
}

#[test]
fn where_a_program_fills_the_access_role_its_list_says_who_may_start_one() {
    let world = world();
    assert!(may_start(&world, world.agent));
    assert!(may_start(&world, world.ada));
    assert!(!may_start(&world, world.bo));
    let start = Op::NewThread { agent: world.agent };
    let refused = renewed(&world.chain, BO, &start).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED, "{}", refused.message);
    let bo = vec![::program::Party::Account(world.bo)];
    let key = crate::conversation_key(world.agent);
    let list = ::program::Ownership::Listed(bo);
    set_list(&world.chain, ADA, PROGRAM, key, list);
    assert!(may_start(&world, world.bo));
    let started = renewed(&world.chain, BO, &start).unwrap();
    assert_eq!(current(&world.chain, world.agent), Some(started));
}

fn on_its_conversations(agent: AccountNumber, thread: u64) -> [Op; 6] {
    let place = in_room("j-b");
    [
        Op::Bind { thread, place },
        Op::Renew { thread },
        Op::Close { thread },
        Op::NewThread { agent },
        Op::ForkThread { agent },
        Op::ChangeModel {
            thread,
            expected: super::model_change::settings(MODEL),
            destination: super::model_change::settings("claude-next"),
            compact: false,
        },
    ]
}

#[test]
fn an_agents_conversations_handed_over_are_run_by_their_new_owner_and_no_longer_by_the_former() {
    let mut world = world_without_access();
    world.chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    let chain = &world.chain;
    let agent = world.agent;
    answered(&world, "m1", "hello");
    room(&world, "j-a");
    room(&world, "j-b");
    let a = bind(&world, ADA, in_room("j-a")).unwrap();
    let claim = Op::ClaimConversations { agent };
    chain.submit(signed(ADA), PROGRAM, &claim).unwrap();
    let may = |account| may_start(&world, account);
    assert_eq!((may(world.ada), may(world.bo)), (true, false));
    let hand_over = ownership::Op::Transfer {
        program: PROGRAM.into(),
        key: crate::state::CONVERSATIONS.key(&agent),
        to: ownership::Party::Account(world.bo),
    };
    chain
        .submit(signed(ADA), ownership::PROGRAM, &hand_over)
        .unwrap();
    assert_eq!((may(world.ada), may(world.bo)), (false, true));
    for op in on_its_conversations(agent, a) {
        let refused = chain.submit(signed(ADA), PROGRAM, &op).unwrap_err();
        assert_eq!(
            refused.code,
            code::UNAUTHORIZED,
            "{op:?}: {}",
            refused.message
        );
    }
    let [moved_to_j_b, ..] = on_its_conversations(agent, a);
    chain.submit(signed(BO), PROGRAM, &moved_to_j_b).unwrap();
    chain
        .submit(signed(BO), PROGRAM, &Op::Close { thread: a })
        .unwrap();
    assert!(thread_row(chain, a).closed);
}

#[test]
fn where_no_program_fills_the_access_role_a_stranger_acts_on_no_agents_conversation() {
    let mut world = world_without_access();
    world.chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    let chain = &world.chain;
    let agent = world.agent;
    let canonical = answered(&world, "m1", "hello");
    room(&world, "j-a");
    room(&world, "j-b");
    let a = bind(&world, ADA, in_room("j-a")).unwrap();
    for op in on_its_conversations(agent, a) {
        let refused = chain.submit(signed(BO), PROGRAM, &op).unwrap_err();
        assert_eq!(
            refused.code,
            code::UNAUTHORIZED,
            "{op:?}: {}",
            refused.message
        );
    }
    let for_bo = Op::BindFor {
        account: world.bo,
        thread: a,
        place: in_room("j-b"),
    };
    let its_program = Origin::Program(chat::PROGRAM.into());
    let refused = chain.submit(its_program, PROGRAM, &for_bo).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED, "{}", refused.message);
    let which_vote = refused.message.contains("NameOwners");
    assert!(which_vote, "{}", refused.message);
    assert!(!thread_row(chain, a).closed);
    assert_eq!(current(chain, agent), Some(canonical));
    assert!(may_start(&world, world.ada));
    assert!(!may_start(&world, world.bo));

    names_owners(&world, vec![world.bo]);
    chain
        .submit(signed(BO), PROGRAM, &Op::Close { thread: a })
        .unwrap();
    assert!(thread_row(chain, a).closed, "the network's owners close it");
    assert!(may_start(&world, world.bo));
}

#[test]
fn an_agent_handed_to_another_manager_takes_its_open_conversations_along() {
    let world = world_without_access();
    let chain = &world.chain;
    let agent = world.agent;
    room(&world, "j-a");
    room(&world, "j-b");
    let a = bind(&world, ADA, in_room("j-a")).unwrap();
    let hand_over = identity::Op::SetManager {
        account: agent,
        manager: world.bo,
    };
    identity_op(chain, ADA, hand_over).unwrap();
    assert!(!may_start(&world, world.ada));
    assert!(may_start(&world, world.bo));
    for op in on_its_conversations(agent, a) {
        let refused = chain.submit(signed(ADA), PROGRAM, &op).unwrap_err();
        assert_eq!(
            refused.code,
            code::UNAUTHORIZED,
            "{op:?}: {}",
            refused.message
        );
    }
    chain
        .submit(signed(BO), PROGRAM, &Op::Close { thread: a })
        .unwrap();
    assert!(thread_row(chain, a).closed);
}

#[test]
fn a_system_frame_renews_and_closes_an_unclaimed_agents_conversation() {
    let world = world_without_access();
    let chain = &world.chain;
    room(&world, "j-a");
    let a = bind(&world, ADA, in_room("j-a")).unwrap();
    let renewed = chain
        .submit(::program::Origin::Root, PROGRAM, &Op::Renew { thread: a })
        .unwrap();
    let heir: u64 = abi::decode(&renewed).unwrap();
    assert!(
        thread_row(chain, a).closed,
        "no claimed row, and Root passes"
    );
    chain
        .submit(
            ::program::Origin::Root,
            PROGRAM,
            &Op::Close { thread: heir },
        )
        .unwrap();
    assert!(thread_row(chain, heir).closed);
}

#[test]
fn a_bound_access_program_still_narrows_who_closes_a_bound_conversation() {
    let mut world = world();
    world.chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    let chain = &world.chain;
    let agent = world.agent;
    room(&world, "j-a");
    let a = bind(&world, ADA, in_room("j-a")).unwrap();
    chain
        .submit(signed(ADA), PROGRAM, &Op::ClaimConversations { agent })
        .unwrap();
    let listed = ownership::Op::Create {
        name: "bo too".into(),
        write: ownership::Writers::Listed(vec![ownership::Party::Account(world.bo)]),
    };
    let made = chain
        .submit(signed(ADA), ownership::PROGRAM, &listed)
        .unwrap();
    let relink = ownership::Op::Relink {
        program: PROGRAM.into(),
        key: crate::state::CONVERSATIONS.key(&agent),
        policy: abi::decode(&made).unwrap(),
    };
    chain
        .submit(signed(ADA), ownership::PROGRAM, &relink)
        .unwrap();
    let close = Op::Close { thread: a };
    let owner = ::program::Ownership::Owner;
    set_list(chain, ADA, PROGRAM, crate::thread_key(a), owner);
    let refused = chain.submit(signed(BO), PROGRAM, &close).unwrap_err();
    assert_eq!(
        refused.code,
        code::UNAUTHORIZED,
        "the policy admits Bo, but the thread's list is its manager's"
    );
    assert!(!thread_row(chain, a).closed);
    set_list(
        chain,
        ADA,
        PROGRAM,
        crate::thread_key(a),
        ::program::Ownership::Listed(vec![::program::Party::Account(world.bo)]),
    );
    chain.submit(signed(BO), PROGRAM, &close).unwrap();
    assert!(thread_row(chain, a).closed);
}

#[test]
fn closing_a_conversation_closed_already_changes_nothing_for_anyone() {
    let world = world();
    let chain = &world.chain;
    let canonical = answered(&world, "m1", "hello");
    room(&world, "j-a");
    let a = bind(&world, ADA, in_room("j-a")).unwrap();
    chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread: a })
        .unwrap();
    chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread: canonical })
        .unwrap();
    for (who, thread) in [(BO, a), (ADA, a), (BO, canonical), (ADA, canonical)] {
        let before = thread_row(chain, thread);
        chain
            .submit(signed(who), PROGRAM, &Op::Close { thread })
            .unwrap();
        assert_eq!(thread_row(chain, thread), before);
    }
}

#[test]
fn a_post_into_a_room_another_conversation_talks_in_goes_to_that_one_alone() {
    let world = world();
    let chain = &world.chain;
    let canonical = answered(&world, "m1", "hello");
    room(&world, "j-a");
    room(&world, "j-b");
    let a = bind(&world, ADA, in_room("j-a")).unwrap();
    let b = bind(&world, ADA, in_room("j-b")).unwrap();
    say_in(&world, "j-a", "a1", "note it here");
    world.mention("m2", "hand j-b a note");
    chain.at(4, 0);
    let note = tool_use(
        "toolu_h",
        "post",
        json!({ "at": { "resource": { "program": chat::PROGRAM, "kind": "room", "id": "j-b" } }, "text": "note for b" }),
    );
    let handing = reply(json!([note]), "tool_use", 10);
    answer(chain, &asked_for(chain, canonical), Answer::Output(handing));
    chain.at(5, 0);
    let_call_run(chain, "toolu_h");
    let handed = |from: u64, call: &str, to: u64, words: &str| {
        assert!(!result_of(chain, from, call).1, "{call}");
        let its_own = super::refusals::line(chain, format!("harness-{from}-{call}"));
        assert!(its_own.is_none(), "{call} posts nothing itself");
        let heard = posts(chain, to).into_iter();
        let times = heard.filter(|text| text.ends_with(words)).count();
        assert_eq!(times, 1, "{call}: {:?}", posts(chain, to));
    };
    handed(canonical, "toolu_h", b, "note for b");

    chain.at(6, 0);
    let mine = tool_use(
        "toolu_m",
        "post",
        json!({ "at": { "resource": { "program": chat::PROGRAM, "kind": "room", "id": "j-a" } }, "text": "note for myself" }),
    );
    let general = tool_use(
        "toolu_g",
        "post",
        json!({ "at": { "resource": { "program": chat::PROGRAM, "kind": "room", "id": "general" } }, "text": "note for all" }),
    );
    let both = reply(json!([mine, general]), "tool_use", 10);
    answer(chain, &asked_for(chain, a), Answer::Output(both));
    chain.at(7, 0);
    let_call_run(chain, "toolu_m");
    let_call_run(chain, "toolu_g");
    assert!(!result_of(chain, a, "toolu_m").1);
    handed(a, "toolu_g", canonical, "note for all");
    let own = posts(chain, a);
    let hears_itself = own.iter().any(|text| text.contains("note for"));
    assert!(!hears_itself, "the writer hears none of its words: {own:?}");
    assert_eq!(posts(chain, b).len(), 1, "nor does anyone else");
}

pub(super) fn renew_of(world: &World, thread: u64) -> Result<u64, Error> {
    renewed(&world.chain, ADA, &Op::Renew { thread })
}

fn open_at(world: &World, place: &str) -> Vec<u64> {
    let chain = &world.chain;
    bound(chain, world.agent)
        .into_iter()
        .filter(|&id| {
            let row = thread_row(chain, id);
            !row.closed && row.place == place
        })
        .collect()
}

#[test]
fn a_renew_under_every_ordering_leaves_one_open_conversation_at_its_place() {
    let orders: [&[&str]; 5] = [
        &["renew"],
        &["renew", "open"],
        &["open", "renew"],
        &["renew", "close"],
        &["renew", "renew"],
    ];
    for order in orders {
        let world = world();
        let chain = &world.chain;
        room(&world, "j-a");
        let a = bind(&world, ADA, in_room("j-a")).unwrap();
        for step in order {
            let _ = match *step {
                "renew" => renew_of(&world, a),
                "open" => bind(&world, BO, in_room("j-a")),
                _ => chain
                    .submit(signed(BO), PROGRAM, &Op::Close { thread: a })
                    .map(|_| a),
            };
        }
        let open = open_at(&world, "chat/j-a");
        let &[only] = &open[..] else {
            panic!("{order:?}: {open:?}");
        };
        assert_ne!(only, a, "{order:?}");
        assert!(thread_row(chain, a).closed, "{order:?}");
        assert_eq!(
            thread_at(chain, world.agent, "chat/j-a"),
            Some(only),
            "{order:?}"
        );
    }
}

#[test]
fn a_refused_renew_leaves_the_conversation_as_it_was() {
    let world = world();
    let chain = &world.chain;
    let canonical = answered(&world, "m1", "hello");
    let unbound = renew_of(&world, canonical).unwrap_err();
    assert!(
        format!("{unbound:?}").contains("bound to no place"),
        "{unbound:?}"
    );
    assert!(!thread_row(chain, canonical).closed);
    assert_eq!(current(chain, world.agent), Some(canonical));

    room(&world, "j-a");
    let a = bind(&world, ADA, in_room("j-a")).unwrap();
    chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread: a })
        .unwrap();
    let closed = renew_of(&world, a).unwrap_err();
    assert!(
        format!("{closed:?}").contains("closed already"),
        "{closed:?}"
    );
    assert!(
        open_at(&world, "chat/j-a").is_empty(),
        "a refused renew opens nothing"
    );
    assert!(renew_of(&world, 999).is_err());
}

#[test]
fn an_outsiders_renew_a_list_refuses_starts_no_turn() {
    let world = world();
    let chain = &world.chain;
    room(&world, "j-a");
    let a = bind(&world, ADA, in_room("j-a")).unwrap();
    let owner = ::program::Ownership::Owner;
    set_list(chain, ADA, PROGRAM, crate::thread_key(a), owner);
    let asked = called(chain).len();
    let refused = renewed(chain, BO, &Op::Renew { thread: a }).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED, "{}", refused.message);
    assert!(!thread_row(chain, a).closed);
    assert_eq!(open_at(&world, "chat/j-a"), [a]);
    assert_eq!(called(chain).len(), asked, "no heir, no turn");
    renew_of(&world, a).unwrap();
    assert!(thread_row(chain, a).closed, "its manager may");
}

#[test]
fn a_renewed_conversation_hears_its_place_and_is_told_what_it_renews() {
    let world = world();
    let chain = &world.chain;
    room(&world, "j-a");
    let a = bind(&world, ADA, in_room("j-a")).unwrap();
    say_in(&world, "j-a", "a1", "first");
    let b = renew_of(&world, a).unwrap();
    assert!(thread_row(chain, a).closed);
    let told = posts(chain, b);
    let renews = format!("harness renewed from={a} block=");
    assert!(
        told.iter().any(|text| text.starts_with(&renews)),
        "{told:?}"
    );

    say_in(&world, "j-a", "a2", "second");
    let heard = posts(chain, b);
    assert!(
        heard.iter().any(|text| text.ends_with("second")),
        "{heard:?}"
    );
    assert_eq!(
        posts(chain, a).len(),
        1,
        "the renewed one hears nothing more"
    );
    assert_eq!(thread_at(chain, world.agent, "chat/j-a"), Some(b));
}

#[test]
fn a_renewed_conversation_is_no_longer_listed_as_open() {
    let world = world();
    let chain = &world.chain;
    room(&world, "j-a");
    let a = bind(&world, ADA, in_room("j-a")).unwrap();
    let b = renew_of(&world, a).unwrap();
    let live = Query::Sessions {
        agent: world.agent,
        status: Some(SessionStatus::Live),
        page: PageRequest {
            after: None,
            limit: None,
        },
    };
    let Reply::Sessions(page) = chain.query(PROGRAM, &live).unwrap() else {
        panic!("sessions answer as a page")
    };
    let listed: Vec<u64> = page.items.iter().map(|session| session.row.id).collect();
    assert!(listed.contains(&b), "{listed:?}");
    assert!(!listed.contains(&a), "{listed:?}");
    let host = chain.host(PROGRAM);
    let host = host.borrow();
    let state = &host.state;
    let open =
        |id: u64| state.contains_key(&OPEN_BY_AGENT.pairs().key(&(world.agent, newest_first(id))));
    assert!(open(b), "the heir is indexed as open");
    assert!(
        !open(a),
        "the renewed conversation keeps no open-by-agent key"
    );
}

#[test]
fn a_conversation_bound_to_two_places_hears_both_and_its_renew_and_close_take_both() {
    let world = world();
    let chain = &world.chain;
    room(&world, "j-a");
    room(&world, "j-b");
    let a = bind(&world, ADA, in_room("j-a")).unwrap();
    let also = Op::Bind {
        thread: a,
        place: in_room("j-b"),
    };
    let owner = ::program::Ownership::Owner;
    set_list(chain, ADA, PROGRAM, crate::thread_key(a), owner);
    let stranger = chain.submit(signed(BO), PROGRAM, &also).unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED, "{}", stranger.message);
    chain.submit(signed(ADA), PROGRAM, &also).unwrap();
    chain.submit(signed(ADA), PROGRAM, &also).unwrap();
    assert_eq!(
        bind(&world, ADA, in_room("j-b")).unwrap(),
        a,
        "no second conversation opens where one is bound"
    );

    say_in(&world, "j-a", "a1", "from a");
    say_in(&world, "j-b", "b1", "from b");
    let heard = posts(chain, a);
    assert_eq!(heard.len(), 2, "{heard:?}");
    assert!(heard[0].ends_with("from a"), "{heard:?}");
    assert!(heard[1].ends_with("from b"), "{heard:?}");
    assert_eq!(
        current(chain, world.agent),
        None,
        "no canonical one heard either"
    );
    assert_eq!(thread_at(chain, world.agent, "chat/j-b"), Some(a));
    chain.at(2, 0);
    learn(chain, Some(WINDOW));
    let (request, _) = open_request(chain);
    let asked = provider_body(chain, &request);
    let (told, _) = system_parts(&asked);
    assert!(
        told.contains(
            "bound to chat channel j-a and chat channel j-b: only messages from these places"
        ),
        "{told}"
    );

    let heir = renew_of(&world, a).unwrap();
    assert_eq!(thread_at(chain, world.agent, "chat/j-b"), Some(heir));
    let mut listed = bound(chain, world.agent);
    listed.sort();
    assert_eq!(listed, [heir, heir], "both places move to the heir");
    say_in(&world, "j-b", "b2", "after renew");
    assert!(
        posts(chain, heir)
            .iter()
            .any(|text| text.ends_with("after renew"))
    );
    assert_eq!(
        posts(chain, a).len(),
        2,
        "the renewed one hears nothing more"
    );

    chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread: heir })
        .unwrap();
    assert!(bound(chain, world.agent).is_empty());
    say_in(&world, "j-b", "b3", "after close");
    let canonical = current(chain, world.agent).expect("the place's input opens the canonical one");
    assert!(
        posts(chain, canonical)
            .iter()
            .any(|text| text.ends_with("after close"))
    );
    let closed = chain
        .submit(
            signed(ADA),
            PROGRAM,
            &Op::Bind {
                thread: heir,
                place: in_room("j-b"),
            },
        )
        .unwrap_err();
    assert!(closed.message.contains("is closed"), "{}", closed.message);
}

#[test]
fn bind_for_from_a_places_program_judges_the_account_it_names_as_bind_judges_its_sender() {
    let mut world = world();
    world.chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    let chain = &world.chain;
    room(&world, "j-a");
    room(&world, "j-b");
    let a = bind(&world, ADA, in_room("j-a")).unwrap();
    let for_account = |account| Op::BindFor {
        account,
        thread: a,
        place: in_room("j-b"),
    };
    let its_program = Origin::Program(chat::PROGRAM.into());
    let signed_alone = chain
        .submit(signed(ADA), PROGRAM, &for_account(world.ada))
        .unwrap_err();
    assert_eq!(
        signed_alone.code,
        code::UNAUTHORIZED,
        "{}",
        signed_alone.message
    );

    let thread = crate::thread_key(a);
    set_list(
        chain,
        ADA,
        PROGRAM,
        thread.clone(),
        ::program::Ownership::Owner,
    );
    let listed_out = chain
        .submit(its_program.clone(), PROGRAM, &for_account(world.bo))
        .unwrap_err();
    assert_eq!(
        listed_out.code,
        code::UNAUTHORIZED,
        "{}",
        listed_out.message
    );
    assert!(
        listed_out.message.contains(&thread),
        "{}",
        listed_out.message
    );

    set_list(chain, ADA, PROGRAM, thread, ::program::Ownership::Anyone);
    let claim = Op::ClaimConversations { agent: world.agent };
    chain.submit(signed(ADA), PROGRAM, &claim).unwrap();
    let claimed_out = chain
        .submit(its_program.clone(), PROGRAM, &for_account(world.bo))
        .unwrap_err();
    assert_eq!(
        claimed_out.code,
        code::UNAUTHORIZED,
        "{}",
        claimed_out.message
    );
    assert!(
        claimed_out.message.contains("policy"),
        "{}",
        claimed_out.message
    );
    assert_eq!(thread_at(chain, world.agent, "chat/j-b"), None);

    chain
        .submit(its_program, PROGRAM, &for_account(world.ada))
        .unwrap();
    assert_eq!(thread_at(chain, world.agent, "chat/j-b"), Some(a));
}

#[test]
fn a_bind_of_the_canonical_conversation_leaves_it_canonical() {
    let world = world();
    let chain = &world.chain;
    let canonical = answered(&world, "m1", "hello");
    room(&world, "j-a");
    for place in [in_room("general"), in_room("j-a")] {
        chain
            .submit(
                signed(ADA),
                PROGRAM,
                &Op::Bind {
                    thread: canonical,
                    place,
                },
            )
            .unwrap();
    }
    assert!(bound(chain, world.agent).is_empty());
    assert_eq!(current(chain, world.agent), Some(canonical));
    assert!(renew_of(&world, canonical).is_err(), "still canonical");
}

#[test]
fn work_handed_to_the_canonical_conversation_stays_there_and_opens_no_other() {
    let world = world();
    let chain = &world.chain;
    let agent = world.agent;
    let canonical = answered(&world, "m1", "hello");
    room(&world, "j-a");
    let resource = crate::timelines::address_of("j-a").unwrap().resource;
    let from_its_program = |op: &Op| {
        let its_own = Origin::Program(resource.program.as_str().into());
        chain.submit(its_own, PROGRAM, op)
    };
    let hand = |place| Op::BindFor {
        account: world.ada,
        thread: canonical,
        place,
    };
    from_its_program(&hand(in_room("j-a"))).unwrap();
    given_work(&world, "j-a", world.ada);
    assert!(
        bound(chain, agent).is_empty(),
        "the work is done where it was handed, so no second conversation opens"
    );
    assert_eq!(current(chain, agent), Some(canonical));

    let tell = Op::Tell {
        resource: resource.clone(),
        agent,
        by: world.ada,
        text: "the offers are in".into(),
    };
    from_its_program(&tell).unwrap();
    assert!(bound(chain, agent).is_empty());
    assert!(
        posts(chain, canonical)
            .iter()
            .any(|text| text.contains("the offers are in")),
        "what its program tells the agent there reaches the conversation that carries the work"
    );

    let close = Op::CloseBound {
        resource: resource.clone(),
    };
    from_its_program(&close).unwrap();
    assert!(!thread_row(chain, canonical).closed);
    has_work(&world, &chat::room("j-a"), world.ada, &[]);
    given_work(&world, "j-a", world.ada);
    let [own] = bound(chain, agent)[..] else {
        panic!("once the work is over, the place is given anew")
    };
    let taken = from_its_program(&hand(in_room("j-a"))).unwrap_err();
    assert_eq!(taken.code, code::ALREADY_EXISTS, "{}", taken.message);
    assert!(
        taken.message.contains(&format!("conversation {own}")),
        "it names the conversation to close first: {}",
        taken.message
    );
}

#[test]
fn work_an_agent_gives_itself_goes_on_in_the_canonical_conversation_it_bound_there_first() {
    let world = world();
    let chain = &world.chain;
    let agent = world.agent;
    let canonical = answered(&world, "m1", "hello");
    let bind_there = |thread, id: &str| {
        room(&world, id);
        let place = in_room(id);
        let bind = Op::Bind { thread, place };
        chain.submit(signed(ADA), PROGRAM, &bind).unwrap();
    };
    bind_there(canonical, "j-a");
    given_work(&world, "j-a", agent);
    assert!(
        bound(chain, agent).is_empty(),
        "it goes on where it was bound, so no second conversation opens"
    );

    room(&world, "j-b");
    given_work(&world, "j-b", agent);
    assert_eq!(
        bound(chain, agent).len(),
        1,
        "nothing was bound there, so a conversation of its own opens"
    );

    bind_there(canonical, "j-c");
    new_thread_retiring_the_current_one(&world);
    given_work(&world, "j-c", agent);
    assert_eq!(
        bound(chain, agent).len(),
        2,
        "the one that took its place was never bound there"
    );
}

#[test]
fn a_place_the_canonical_conversation_was_bound_to_is_given_anew_once_its_work_went_elsewhere() {
    let world = world();
    let chain = &world.chain;
    let agent = world.agent;
    let canonical = answered(&world, "m1", "hello");
    room(&world, "j-a");
    let place = in_room("j-a");
    let bind = Op::Bind {
        thread: canonical,
        place,
    };
    chain.submit(signed(ADA), PROGRAM, &bind).unwrap();
    given_work(&world, "j-a", world.ada);
    let [first] = bound(chain, agent)[..] else {
        panic!("what somebody else gives it starts in a conversation of its own")
    };

    let resource = crate::timelines::address_of("j-a").unwrap().resource;
    let its_own = Origin::Program(resource.program.as_str().into());
    let close = Op::CloseBound { resource };
    chain.submit(its_own, PROGRAM, &close).unwrap();
    assert!(thread_row(chain, first).closed);
    has_work(&world, &chat::room("j-a"), world.ada, &[]);
    given_work(&world, "j-a", agent);
    let [again] = bound(chain, agent)[..] else {
        panic!("work given there again starts somewhere: nobody would hear of it otherwise")
    };
    assert_ne!(again, first);
}

#[test]
fn a_conversation_names_the_channel_it_was_opened_bound_to() {
    let world = world();
    let chain = &world.chain;
    let canonical = answered(&world, "m1", "hello from general");
    room(&world, "j-a");
    room(&world, "j-b");
    let a = bind(&world, ADA, in_room("j-a")).unwrap();
    let asked = Query::ThreadPlaces {
        conversations: vec![a, canonical, 999_999],
        page: crate::PageRequest::first(20),
    };
    let Reply::ThreadPlaces(places) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!()
    };
    let named: Vec<_> = places
        .items
        .iter()
        .map(|row| (row.conversation, row.channel.clone()))
        .collect();
    assert_eq!(named, [(a, Some("j-a".to_owned())), (canonical, None)]);
}

#[test]
fn where_a_conversation_was_opened_reads_the_same_however_much_is_said_in_it() {
    let world = world();
    let chain = &world.chain;
    let conversation = answered(&world, "m1", "hello from general");
    let (conversations, page) = (vec![conversation, 999_999], crate::PageRequest::first(20));
    let at_a_block = Query::ThreadPlaces {
        conversations: conversations.clone(),
        page: page.clone(),
    };
    let asked = Query::OpenedAt {
        conversations,
        page,
    };
    let read = |query: &Query| {
        let answer: Reply = chain.query(PROGRAM, query).unwrap();
        abi::encode(&answer)
    };
    let (said, opened) = (read(&at_a_block), read(&asked));
    let place = crate::ThreadPlace {
        conversation,
        agent: world.agent,
        channel: None,
    };
    let rows = store::PageRows {
        items: vec![place],
        next: None,
    };
    assert_eq!(opened, abi::encode(&Reply::OpenedAt(rows)));

    let again = format!("<@{}> and hello again", world.agent);
    world.post_owing(ADA, "general", "m2", &again);
    chain.at(4, 0);
    assert_ne!(read(&at_a_block), said);
    assert_eq!(read(&asked), opened);
}

#[test]
fn only_a_row_opened_bound_names_its_channel() {
    let world = world();
    let chain = &world.chain;
    let canonical = answered(&world, "m1", "hello from general");
    room(&world, "j-a");
    let a = bind(&world, ADA, in_room("j-a")).unwrap();
    let opened_bound = |row: &ThreadRow| crate::channels::opened_bound(&row.place, &row.title);
    assert_eq!(opened_bound(&thread_row(chain, a)), Some(in_room("j-a")));
    assert_eq!(opened_bound(&thread_row(chain, canonical)), None);
    let mut in_a_thread = thread_row(chain, a);
    let place = Place::Thread {
        channel: "j-a".into(),
        root: 7,
    };
    in_a_thread.place = place.key();
    in_a_thread.title = crate::channels::bound_title(a, &place);
    assert_eq!(opened_bound(&in_a_thread), Some(place.clone()));
    in_a_thread.title = format!(
        "conversation {a}, a branch of conversation 12, bound to {}",
        place.words()
    );
    assert_eq!(opened_bound(&in_a_thread), Some(place));
    in_a_thread.title = format!("conversation {a}, forked from conversation 12");
    assert_eq!(opened_bound(&in_a_thread), None);
}

#[test]
fn a_place_is_a_chat_room_or_a_resource_and_reads_back_from_its_key() {
    let pages = ::conversations::Resource::new("ducktape-industries/pages", "page", "17");
    let block = ::conversations::Part::new("block", "5");
    let at_block = ::conversations::Address::at(pages.clone(), vec![block]);
    let of = ::conversations::Address::of;
    let places = [
        Place::of(of(chat::room("j-a")), None),
        Place::of(of(chat::room("j-a")), Some(4)),
        Place::of(of(pages.clone()), None),
        Place::of(of(pages.clone()), Some(4)),
        Place::of(of(chat::room("a b c")), None),
        Place::of(at_block.clone(), Some(4)),
    ];
    assert_eq!(places[0], in_room("j-a"));
    assert_eq!(
        places[1],
        Place::Thread {
            channel: "j-a".into(),
            root: 4
        }
    );
    for place in &places {
        assert_eq!(Place::of_key(&place.key()).as_ref(), Some(place));
        assert_eq!(&Place::at(&place.room(), place.root()).unwrap(), place);
    }
    assert_eq!(places[3].resource(), pages);
    assert_eq!(
        places[3].words(),
        "the thread of message 4 in the conversation of ducktape-industries/pages's page 17"
    );
    assert_eq!(places[4].resource(), chat::room("a b c"));
    assert_eq!(places[5].room(), format!("/{}", at_block.root_key()));
    assert_eq!(
        places[5].words(),
        "the thread of message 4 in the conversation at block 5 of ducktape-industries/pages's page 17"
    );
    let row = ::conversations::MsgRow {
        root_key: at_block.root_key(),
        seq: 9,
        ..::conversations::MsgRow::by(::program::Principal::Account(15))
    };
    assert_eq!(crate::timelines::address(&message_of(&row)), at_block);
    assert!(crate::timelines::address_of("/no place").is_err());
    assert_eq!(
        crate::timelines::address_of("j-a").unwrap(),
        ::conversations::Address::of(chat::room("j-a"))
    );
    assert_eq!(crate::timelines::room(&message_of(&row)), places[5].room());
    assert_eq!(
        places[5].thread_address(Some(4)).root_key(),
        at_block.root_key()
    );
    assert_eq!(places[5].thread_address(Some(4)).thread(), Some(4));
}

#[test]
fn an_agent_opens_its_own_work_from_a_handoff_and_hears_when_it_closes() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "take j-w on", Some(WINDOW));
    room(&world, "j-w");
    chain.at(3, 0);
    let handoff = "Build what j-w asks; its brief is at /shared/jobs/J-1/brief.md.";
    let unheard = json!({ "program": chat::PROGRAM, "kind": "room", "id": "j-none" });
    let uses = json!([
        tool_use(
            "toolu_w",
            "open_work",
            json!({ "channel": "j-w", "handoff": handoff })
        ),
        tool_use(
            "toolu_again",
            "open_work",
            json!({ "resource": { "program": chat::PROGRAM, "kind": "room", "id": "j-w" }, "handoff": handoff })
        ),
        tool_use(
            "toolu_unheard",
            "open_work",
            json!({ "resource": unheard, "handoff": handoff })
        ),
        tool_use("toolu_nowhere", "open_work", json!({ "handoff": handoff })),
        tool_use(
            "toolu_blank",
            "open_work",
            json!({ "channel": "general", "handoff": "  " })
        ),
    ]);
    model_says(chain, uses, "tool_use");
    chain.at(4, 0);
    for call in [
        "toolu_w",
        "toolu_again",
        "toolu_unheard",
        "toolu_nowhere",
        "toolu_blank",
    ] {
        let_call_run(chain, call);
    }
    let result_of = |chain: &MockChain, thread: u64, call: &str| {
        let found = frames(chain, thread)
            .into_iter()
            .chain(held(chain, thread))
            .any(|body| matches!(&body, Body::Result { call: done, .. } | Body::Arrived { call: done, .. } if done == call));
        assert!(
            found,
            "{call} has no result; calls {:?}",
            calls(chain, thread)
        );
        result_of(chain, thread, call)
    };
    let (opened, failed) = result_of(chain, thread, "toolu_w");
    assert!(!failed, "{opened}");
    let work = thread_at(chain, world.agent, &in_room("j-w").key()).expect("bound to j-w");
    assert!(opened.contains(&work.to_string()), "{opened}");
    assert_eq!(
        thread_row(chain, work).title,
        format!("conversation {work}, bound to chat channel j-w")
    );
    assert_eq!(posts(chain, work), [handoff]);
    let (again, failed) = result_of(chain, thread, "toolu_again");
    assert!(
        failed && again.contains(&format!("conversation {work}")),
        "a chat room named as a resource is the same place: {again}"
    );
    let (unheard, failed) = result_of(chain, thread, "toolu_unheard");
    assert!(failed && unheard.contains("there is no"), "{unheard}");
    let (nowhere, failed) = result_of(chain, thread, "toolu_nowhere");
    assert!(
        failed && nowhere.contains("a channel or a resource"),
        "{nowhere}"
    );
    let (blank, failed) = result_of(chain, thread, "toolu_blank");
    assert!(failed && blank.contains("handoff"), "{blank}");

    let host = chain.host(PROGRAM);
    let ctx = host.exec(chain.env(PROGRAM));
    crate::state::TOPICS.put(&ctx, &work, &"Building j-w".to_owned());
    chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread: work })
        .unwrap();
    let told = posts(chain, thread);
    let closed = format!(
        "harness work-closed conversation={work} post=ducktape-industries/chat:room:j-w block="
    );
    assert!(
        told.iter()
            .any(|text| text.starts_with(&closed) && text.ends_with("\nBuilding j-w")),
        "{told:?}"
    );
    let ctx = host.exec(chain.env(PROGRAM));
    assert!(crate::state::WORK.get(&ctx, &work).unwrap().is_none());
}

fn chat_thread(channel: &str, root: u64) -> Place {
    Place::Resource {
        resource: ::conversations::Resource::new(chat::PROGRAM, "room", channel),
        root: Some(root),
    }
}

fn bound_places(chain: &MockChain, conversation: u64) -> crate::BoundPlaces {
    let asked = Query::BoundPlaces {
        conversation,
        page: PageRequest::every(),
    };
    let Reply::BoundPlaces(Some(places)) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!()
    };
    places
}

pub(super) fn answering_at(chain: &MockChain, place: &Place) -> Vec<AccountNumber> {
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let key = place.resource().key();
    crate::answering::at(&ctx, &key, place.root())
        .unwrap()
        .at_its_part
}

#[test]
fn a_thread_bound_as_its_rooms_resource_hears_a_mention_there_and_is_listed() {
    let world = world();
    let chain = &world.chain;
    room(&world, "j-a");
    room(&world, "j-b");
    say_in(&world, "j-b", "b1", "start a thread");
    let canonical = current(chain, world.agent).expect("the first mention opens the canonical one");
    let a = bind(&world, ADA, in_room("j-a")).unwrap();
    let owner = ::program::Ownership::Owner;
    set_list(chain, ADA, PROGRAM, crate::thread_key(a), owner);
    let also = Op::Bind {
        thread: a,
        place: chat_thread("j-b", 1),
    };
    chain.submit(signed(ADA), PROGRAM, &also).unwrap();
    let same = Op::Bind {
        thread: a,
        place: Place::Thread {
            channel: "j-b".into(),
            root: 1,
        },
    };
    chain.submit(signed(ADA), PROGRAM, &same).unwrap();
    assert_eq!(
        bound(chain, world.agent),
        [a, a],
        "one place, however it is written"
    );

    reply_in(&world, "j-b", "b2", 1, "in the thread");
    let heard = posts(chain, a);
    assert!(
        heard.iter().any(|text| text.ends_with("in the thread")),
        "{heard:?}"
    );
    let [first] = &posts(chain, canonical)[..] else {
        panic!("{:?}", posts(chain, canonical));
    };
    assert!(first.ends_with("start a thread"), "{first}");
    assert_eq!(thread_at(chain, world.agent, "chat/j-b/1"), Some(a));
    let places = bound_places(chain, a);
    assert_eq!(places.opened, Some(in_room("j-a")));
    let added: Vec<String> = places.added.items.iter().map(Place::key).collect();
    assert_eq!(added, ["chat/j-b/1"]);
}

#[test]
fn a_conversation_answers_where_it_is_bound_until_it_lets_the_place_go() {
    let world = world();
    let chain = &world.chain;
    room(&world, "j-a");
    room(&world, "j-b");
    say_in(&world, "j-b", "b1", "start a thread");
    let a = bind(&world, ADA, in_room("j-a")).unwrap();
    assert_eq!(answering_at(chain, &in_room("j-a")), [world.agent]);
    let owner = ::program::Ownership::Owner;
    set_list(chain, ADA, PROGRAM, crate::thread_key(a), owner);
    let also = Op::Bind {
        thread: a,
        place: chat_thread("j-b", 1),
    };
    chain.submit(signed(ADA), PROGRAM, &also).unwrap();
    assert_eq!(answering_at(chain, &chat_thread("j-b", 1)), [world.agent]);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread: a })
        .unwrap();
    assert!(answering_at(chain, &in_room("j-a")).is_empty());
    assert!(answering_at(chain, &chat_thread("j-b", 1)).is_empty());
}

#[test]
fn a_suspended_agents_answer_is_taken_back_as_its_binding_closes() {
    let world = world();
    let chain = &world.chain;
    room(&world, "j-a");
    let a = bind(&world, ADA, in_room("j-a")).unwrap();
    assert_eq!(answering_at(chain, &in_room("j-a")), [world.agent]);
    let suspend = identity::Op::Suspend {
        account: world.agent,
    };
    identity_op(chain, ADA, suspend).unwrap();
    chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread: a })
        .unwrap();
    assert!(answering_at(chain, &in_room("j-a")).is_empty());
}

#[test]
fn a_chat_place_written_as_its_rooms_resource_keys_as_the_place_itself() {
    let thread = chat_thread("j-b", 7);
    assert_eq!(thread.key(), "chat/j-b/7");
    let room = Place::Resource {
        resource: ::conversations::Resource::new(chat::PROGRAM, "room", "j-b"),
        root: None,
    };
    assert_eq!(room.key(), in_room("j-b").key());
    let task = ::conversations::Resource::new("ducktape-industries/task", "task", "1");
    let place = Place::Resource {
        resource: task.clone(),
        root: None,
    };
    assert_eq!(place.key(), task.key());
}

#[test]
fn close_quiet_closes_for_its_sender_each_bound_conversation_idle_since_a_block_a_page_a_block() {
    let world = world();
    let chain = &world.chain;
    let canonical = answered(&world, "m1", "hello");
    room(&world, "j-a");
    room(&world, "j-b");
    room(&world, "j-c");
    let a = bind(&world, ADA, in_room("j-a")).unwrap();
    let b = bind(&world, ADA, in_room("j-b")).unwrap();
    for thread in [a, b] {
        let owner = ::program::Ownership::Owner;
        set_list(chain, ADA, PROGRAM, crate::thread_key(thread), owner);
    }
    chain.at(6, 0);
    let c = bind(&world, ADA, in_room("j-c")).unwrap();
    let quiet = |limit| Op::CloseQuiet {
        agent: world.agent,
        before: 5,
        limit,
    };

    assert!(chain.submit(signed(ADA), PROGRAM, &quiet(0)).is_err());
    chain.submit(signed(BO), PROGRAM, &quiet(64)).unwrap();
    assert!(
        !thread_row(chain, a).closed,
        "a stranger's sweep closes none it may not close"
    );
    assert!(!thread_row(chain, b).closed);

    chain.submit(signed(ADA), PROGRAM, &quiet(1)).unwrap();
    let refused = chain.submit(signed(BO), PROGRAM, &quiet(64)).unwrap_err();
    assert!(refused.message.contains("under way"), "{}", refused.message);
    chain.at(12, 0);
    assert!(thread_row(chain, a).closed);
    assert!(thread_row(chain, b).closed);
    assert!(
        !thread_row(chain, c).closed,
        "it was opened since the block"
    );
    assert!(
        !thread_row(chain, canonical).closed,
        "the canonical conversation stays"
    );
    assert_eq!(bound(chain, world.agent), [c]);
    chain
        .submit(signed(BO), PROGRAM, &quiet(64))
        .expect("once the sweep has read them all, another may start");
}

#[test]
fn close_quiet_closes_one_conversation_a_block_however_many_its_page_reads() {
    let world = world();
    let chain = &world.chain;
    room(&world, "j-a");
    room(&world, "j-b");
    let a = bind(&world, ADA, in_room("j-a")).unwrap();
    let b = bind(&world, ADA, in_room("j-b")).unwrap();
    chain.at(6, 0);
    let quiet = Op::CloseQuiet {
        agent: world.agent,
        before: 5,
        limit: 64,
    };
    chain.submit(signed(ADA), PROGRAM, &quiet).unwrap();
    let closed = |thread| thread_row(chain, thread).closed;
    assert_eq!(
        [closed(b), closed(a)],
        [true, false],
        "the newest quiet one closes in the send's block, alone"
    );
    chain.at(8, 0);
    assert!(
        closed(a),
        "the next closes in the run booked for the next block"
    );
}

#[test]
fn an_agents_own_close_quiet_from_a_tool_call_starts_a_sweep_and_closes_its_quiet_conversations() {
    use super::schedule::{schemed, succeeded, turn};
    let world = schemed();
    let chain = &world.chain;
    let canonical = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Hi." }]),
        "end_turn",
    );
    room(&world, "j-a");
    let a = bind(&world, ADA, in_room("j-a")).unwrap();
    chain.at(6, 0);
    world.post(
        ADA,
        "general",
        "m2",
        &format!("<@{}> close what is quiet", world.agent),
    );
    let sweep = json!({
        "program": PROGRAM,
        "op": { "close_quiet": { "agent": world.agent, "before": 5, "limit": 64 } },
    });
    turn(&world, 7, &[("q1", "network_call", sweep)]);
    succeeded(chain, canonical, "q1");
    assert!(
        thread_row(chain, a).closed,
        "the agent's own send, arriving from harness, starts the sweep"
    );
    assert!(!thread_row(chain, canonical).closed);
}

#[test]
fn where_no_program_fills_the_access_role_close_quiet_closes_for_the_manager() {
    let mut world = world_without_access();
    world.chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    let chain = &world.chain;
    room(&world, "j-a");
    let a = bind(&world, ADA, in_room("j-a")).unwrap();
    chain.at(6, 0);
    let quiet = Op::CloseQuiet {
        agent: world.agent,
        before: 5,
        limit: 64,
    };
    chain.submit(signed(ADA), PROGRAM, &quiet).unwrap();
    assert!(
        thread_row(chain, a).closed,
        "with no access program, Close's own rule closes it"
    );
}

#[test]
fn a_place_lists_every_conversation_bound_there_with_how_it_stands() {
    let world = world();
    let chain = &world.chain;
    room(&world, "j-a");
    room(&world, "j-b");
    let a = bind(&world, ADA, in_room("j-a")).unwrap();
    bind(&world, ADA, in_room("j-b")).unwrap();
    let at_a = Query::BoundHere {
        at: ::conversations::Address::of(chat::room("j-a")),
        page: crate::PageRequest::first(20),
    };
    let Reply::BoundHere(here) = chain.query(PROGRAM, &at_a).unwrap() else {
        panic!()
    };
    let listed: Vec<_> = here
        .items
        .iter()
        .map(|row| (row.conversation, row.agent, row.waiting.clone()))
        .collect();
    assert_eq!(listed, [(a, world.agent, None)]);
    assert_eq!(here.next, None);
    let named_a = Query::StandingOf {
        conversations: vec![a, 999_999],
        page: crate::PageRequest::first(20),
    };
    let Reply::BoundHere(named) = chain.query(PROGRAM, &named_a).unwrap() else {
        panic!()
    };
    assert_eq!(named.items, here.items);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread: a })
        .unwrap();
    let Reply::BoundHere(here) = chain.query(PROGRAM, &at_a).unwrap() else {
        panic!()
    };
    assert_eq!((here.items, here.next), (vec![], None));
    let Reply::BoundHere(named) = chain.query(PROGRAM, &named_a).unwrap() else {
        panic!()
    };
    assert_eq!(named.items, vec![]);
}

#[test]
fn links_name_the_open_conversations_bound_to_what_they_link() {
    use super::listen::Heard;
    use super::public_activity::{BOARDS, Boards};

    let roles = ::program::MockHost::roles_with(abi::role::CROSSPOND, "crosspond");
    let mut world = world_founded(PROGRAM, roles);
    world.chain.seat::<Heard>("crosspond");
    world.chain.seat::<Boards>(BOARDS);
    let chain = &world.chain;
    let register = abi::kernel::identity::Ask::RegisterProgram {
        program: BOARDS.into(),
    };
    chain
        .kernel(identity::PROGRAM, abi::kernel::Ask::Identity(register))
        .unwrap();
    room(&world, "j-a");
    let in_a_room = bind(&world, ADA, in_room("j-a")).unwrap();
    let on_board = |id: &str| Place::Resource {
        resource: ::conversations::Resource::new(BOARDS, "board", id),
        root: None,
    };
    let first = bind(&world, ADA, on_board("1")).unwrap();
    let second = bind(&world, ADA, on_board("2")).unwrap();
    let label = String::from_utf8(chain.env(PROGRAM).chain_id.to_vec()).unwrap();
    let here = ducklink::ChainId::of(&label, &[0x11; 32])
        .unwrap()
        .to_string();
    let link = |program: &str, tail: &str| ducklink::mint(&here, program, &[tail]).unwrap();
    let boards = [link(BOARDS, "1"), link(BOARDS, "2")];
    let asked = |after| Query::StandingAt {
        links: vec![
            boards[1].clone(),
            boards[0].clone(),
            link(BOARDS, "3"),
            link(chat::PROGRAM, "j-a"),
            "https://example.com".into(),
        ],
        page: crate::PageRequest {
            after,
            limit: Some(1),
        },
    };
    let read = |after| {
        let Reply::StandingAt(page) = chain.query(PROGRAM, &asked(after)).unwrap() else {
            panic!("who is at each link")
        };
        let listed: Vec<_> = (page.items.into_iter())
            .map(|(link, row)| (link, row.conversation, row.agent))
            .collect();
        (listed, page.next)
    };
    let (page, next) = read(None);
    assert_eq!(page, [(boards[0].clone(), first, world.agent)]);
    let (page, next) = read(Some(next.expect("the second board")));
    assert_eq!(page, [(boards[1].clone(), second, world.agent)]);
    assert_eq!(
        next, None,
        "a room's link and a board nobody is at name none"
    );
    chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread: first })
        .unwrap();
    let (page, _) = read(None);
    assert_eq!(page, [(boards[1].clone(), second, world.agent)]);
    let board = ::conversations::Resource::new(BOARDS, "board", "2");
    let cell = ::conversations::Part::new("cell", "5");
    let in_cell = ::conversations::Address::at(board, vec![cell]);
    let at_the_cell = Place::Part {
        at: in_cell.clone(),
        root: None,
    };
    let third = bind(&world, ADA, at_the_cell).unwrap();
    let path = ::conversations::link::path(&in_cell, None);
    let path: Vec<&str> = path.iter().map(String::as_str).collect();
    let cell_link = ducklink::mint(&here, ::conversations::PROGRAM, &path).unwrap();
    let of_both = Query::StandingAt {
        links: vec![boards[1].clone(), cell_link.clone()],
        page: crate::PageRequest::first(20),
    };
    let Reply::StandingAt(both) = chain.query(PROGRAM, &of_both).unwrap() else {
        panic!("who is at each link")
    };
    let mut listed: Vec<_> = (both.items.into_iter())
        .map(|(link, row)| (link, row.conversation))
        .collect();
    listed.sort();
    let mut each_at_its_own = vec![(boards[1].clone(), second), (cell_link, third)];
    each_at_its_own.sort();
    assert_eq!(listed, each_at_its_own, "a part's link is not the whole's");
    let of_each = |after| Query::LinksOf {
        conversations: vec![in_a_room, first, second, third, third + 1],
        page: crate::PageRequest {
            after,
            limit: Some(3),
        },
    };
    let read = |after| {
        let Reply::LinksOf(page) = chain.query(PROGRAM, &of_each(after)).unwrap() else {
            panic!("what each works on")
        };
        (page.items, page.next)
    };
    let (page, next) = read(None);
    let works_on = [(first, boards[0].clone()), (second, boards[1].clone())];
    assert_eq!(page, works_on, "a closed one too, and none for a room");
    let (page, next) = read(Some(next.expect("the rest")));
    assert_eq!(page, [(third, boards[1].clone())], "of a part, the whole");
    assert_eq!(next, None);
}
