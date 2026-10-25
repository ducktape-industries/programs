use super::*;

fn shown(chain: &MockChain) -> Vec<Activity> {
    let Reply::Activity(page) = chain
        .query(
            PROGRAM,
            &Query::Activity {
                tool_limit: None,
                channel: "general".into(),
                page: PageRequest::first(1),
            },
        )
        .unwrap()
    else {
        panic!()
    };
    page.items
}

#[test]
fn preparation_is_public_but_model_transcript_and_tool_arguments_are_not() {
    let world = world();
    let thread = world.opened("m1", "hello", Some(WINDOW));
    assert_eq!(shown(&world.chain)[0].conversation, thread);
    assert_eq!(shown(&world.chain)[0].state, ActivityState::Preparing);
    assert!(shown(&world.chain)[0].text.is_empty());
    assert!(shown(&world.chain)[0].tools.items.is_empty());
    world.chain.at(3, 0);
    model_says(
        &world.chain,
        json!([{ "type": "text", "text": "not a chat post" }]),
        "end_turn",
    );
    assert!(shown(&world.chain).is_empty());
}

#[test]
fn tool_projection_has_names_and_outcomes_without_inputs() {
    let world = world();
    let thread = world.opened("m1", "hello", Some(WINDOW));
    world.chain.at(3, 0);
    model_says(
        &world.chain,
        json!([{ "type": "tool_use", "id": "read", "name": "chat_channels", "input": {} }]),
        "tool_use",
    );
    let Reply::ActivityTools(page) = world
        .chain
        .query(
            PROGRAM,
            &Query::ActivityTools {
                conversation: thread,
                page: PageRequest::first(1),
            },
        )
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(page.items[0].id, "read");
    assert_eq!(page.items[0].name, "chat_channels");
    assert!(!matches!(page.items[0].state, CallState::Showing));
}

#[test]
fn waiting_is_real_and_close_clears_the_display() {
    let world = super::schedule::schemed();
    let thread = world.opened("waiting", "wait", Some(WINDOW));
    super::schedule::turn(
        &world,
        3,
        &[("wait", "wait_for", json!({"event": {"height": 100}}))],
    );
    assert_eq!(shown(&world.chain)[0].state, ActivityState::Waiting);
    world
        .chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread })
        .unwrap();
    assert!(shown(&world.chain).is_empty());
}

#[test]
fn activity_and_tools_have_continuations_not_total_caps() {
    let world = world();
    let thread = world.opened("pages", "read", Some(WINDOW));
    world.chain.at(3, 0);
    model_says(
        &world.chain,
        json!([
            {"type":"tool_use","id":"a","name":"chat_channels","input":{}},
            {"type":"tool_use","id":"b","name":"chat_channels","input":{}}
        ]),
        "tool_use",
    );
    let Reply::ActivityTools(first) = world
        .chain
        .query(
            PROGRAM,
            &Query::ActivityTools {
                conversation: thread,
                page: PageRequest::first(1),
            },
        )
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(first.items.len(), 1);
    assert!(first.next.is_some());
    let Reply::ActivityTools(second) = world
        .chain
        .query(
            PROGRAM,
            &Query::ActivityTools {
                conversation: thread,
                page: PageRequest::resume(first.next, 1),
            },
        )
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(second.items.len(), 1);
    assert_ne!(first.items[0].id, second.items[0].id);
    assert!(second.next.is_none());
}

#[test]
fn closing_one_of_the_same_agents_conversations_does_not_clear_the_other() {
    let world = world();
    let first = world.opened("overlap", "first", Some(WINDOW));
    let second: u64 = abi::decode(
        &world
            .chain
            .submit(
                signed(ADA),
                PROGRAM,
                &Op::OpenThread {
                    agent: world.agent,
                    place: Place::Thread {
                        channel: "general".into(),
                        root: 1,
                    },
                },
            )
            .unwrap(),
    )
    .unwrap();
    world
        .chain
        .submit(
            signed(ADA),
            chat::PROGRAM,
            &chat::Op::PostMessage {
                channel_id: "general".into(),
                message_id: "second".into(),
                thread: Some(1),
                blocks: chat::parse_message(&format!("<@{}> second", world.agent)),
            },
        )
        .unwrap();
    let query = || Query::Activity {
        channel: "general".into(),
        page: PageRequest::first(10),
        tool_limit: None,
    };
    let Reply::Activity(both) = world.chain.query(PROGRAM, &query()).unwrap() else {
        panic!()
    };
    assert_eq!(both.items.len(), 2);
    assert!(both.items.iter().any(|row| row.conversation == first));
    assert!(both.items.iter().any(|row| row.conversation == second
        && row.place
            == Place::Thread {
                channel: "general".into(),
                root: 1
            }));
    world
        .chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread: first })
        .unwrap();
    let Reply::Activity(left) = world.chain.query(PROGRAM, &query()).unwrap() else {
        panic!()
    };
    assert_eq!(left.items.len(), 1);
    assert_eq!(left.items[0].conversation, second);
}

#[test]
fn a_duplicate_call_does_not_replace_the_running_call() {
    let world = world();
    let thread = world.opened("m1", "hello", Some(WINDOW));
    world.chain.at(3, 0);
    let call = json!({ "type": "tool_use", "id": "read", "name": "chat_channels", "input": {} });
    model_says(&world.chain, json!([call.clone(), call]), "tool_use");
    let activity = shown(&world.chain);
    assert_eq!(activity[0].tools.items.len(), 1);
    assert_eq!(activity[0].tools.items[0].state, CallState::Relaying);
    world.chain.at(4, 0);
    relay_back(&world.chain, "read");
    assert_eq!(thread_row(&world.chain, thread).open_calls, 0);
}

#[test]
fn a_notice_starts_public_preparation() {
    let world = world();
    let notify = chat::Op::Notify {
        channel_id: "general".into(),
        message_id: "activity-notice".into(),
        thread: None,
        notice: chat::Notice {
            kind: "pod".into(),
            group: "activity".into(),
            subject: "work".into(),
            link: None,
            status: chat::message::Status::Failed,
            detail: "ended".into(),
            concerns: vec![world.agent],
        },
    };
    world
        .chain
        .submit(signed(BO), chat::PROGRAM, &notify)
        .unwrap();
    let activity = shown(&world.chain);
    assert_eq!(activity.len(), 1);
    assert_eq!(activity[0].state, ActivityState::Preparing);
}

#[test]
fn a_held_notice_changes_the_display_place_only_when_consumed() {
    let world = world();
    world.opened("m1", "hello", Some(WINDOW));
    let chat::Reply::Message(Some(post)) = world
        .chain
        .query(
            chat::PROGRAM,
            &chat::Query::MessageById {
                message_id: "m1".into(),
            },
        )
        .unwrap()
    else {
        panic!()
    };
    let notify = chat::Op::Notify {
        channel_id: "general".into(),
        message_id: "held-notice".into(),
        thread: Some(post.seq),
        notice: chat::Notice {
            kind: "pod".into(),
            group: "activity".into(),
            subject: "work".into(),
            link: None,
            status: chat::message::Status::Failed,
            detail: "ended".into(),
            concerns: vec![world.agent],
        },
    };
    world
        .chain
        .submit(signed(BO), chat::PROGRAM, &notify)
        .unwrap();
    assert_eq!(
        shown(&world.chain)[0].place,
        Place::Channel {
            channel: "general".into()
        }
    );
    world.chain.at(3, 0);
    model_says(
        &world.chain,
        json!([{ "type": "text", "text": "done" }]),
        "end_turn",
    );
    let activity = shown(&world.chain);
    assert_eq!(
        activity[0].place,
        Place::Thread {
            channel: "general".into(),
            root: post.seq
        }
    );
    assert_eq!(activity[0].state, ActivityState::Preparing);
}
