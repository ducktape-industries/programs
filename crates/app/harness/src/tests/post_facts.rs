use super::*;

fn facts(chain: &MockChain, messages: Vec<String>, page: PageRequest) -> PageResponse<PostFacts> {
    let Reply::PostFacts(page) = chain
        .query(PROGRAM, &Query::PostFacts { messages, page })
        .unwrap()
    else {
        panic!()
    };
    page
}

#[test]
fn successful_posts_keep_their_origin_and_recorded_answer_after_later_turns_and_close() {
    let world = world();
    let thread = world.opened("input", "hello", Some(WINDOW));
    super::schedule::turn(
        &world,
        3,
        &[(
            "post",
            "post",
            json!({"at":room_at("general"),"text":"answer"}),
        )],
    );
    let messages = vec![format!("harness-{thread}-post")];
    let before = facts(&world.chain, messages.clone(), PageRequest::first(1));
    let post = &before.items[0];
    assert_eq!(post.conversation, thread);
    let turn = post.turn.as_ref().unwrap();
    assert_eq!(turn.model, "claude-test");
    assert_eq!(
        turn.usage,
        Usage {
            input: 10,
            output: 5,
            cache_read: 3,
            cache_write: 0
        }
    );
    assert_eq!(turn.window, Some(WINDOW));
    assert_eq!(turn.context, Context::Measured(18));
    world.mention("later", "and then?");
    world.chain.at(5, 0);
    model_says_after(
        &world.chain,
        json!([{"type":"text","text":"done"}]),
        "end_turn",
        1234,
    );
    world
        .chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread })
        .unwrap();
    let after = facts(&world.chain, messages, PageRequest::first(1));
    let after = &after.items[0];
    assert_eq!(
        (after.conversation, &after.turn),
        (post.conversation, &post.turn)
    );
}

#[test]
fn a_post_names_where_its_conversation_is_bound_its_topic_and_whether_it_is_still_current() {
    let world = world();
    let thread = world.opened("input", "hello", Some(WINDOW));
    super::schedule::turn(
        &world,
        3,
        &[
            (
                "topic",
                "thread_topic",
                json!({"topic":"Finding why payments is slow"}),
            ),
            (
                "post",
                "post",
                json!({"at":room_at("general"),"text":"answer"}),
            ),
        ],
    );
    let Reply::Thread(Some(row)) = world
        .chain
        .query(PROGRAM, &Query::Thread { thread })
        .unwrap()
    else {
        panic!()
    };
    assert!(
        !row.place.is_empty(),
        "it was opened at the room it woke in"
    );
    let messages = vec![format!("harness-{thread}-post")];
    let open = facts(&world.chain, messages.clone(), PageRequest::first(1));
    let post = &open.items[0];
    assert_eq!(post.bound, None, "the agent's inbox is bound to no place");
    assert!(post.current);
    assert_eq!(post.topic.as_deref(), Some("Finding why payments is slow"));
    world.mention("later", "and then?");
    world.chain.at(5, 0);
    model_says_after(
        &world.chain,
        json!([{"type":"text","text":"done"}]),
        "end_turn",
        1234,
    );
    world
        .chain
        .submit(signed(ADA), PROGRAM, &Op::NewThread { agent: world.agent })
        .unwrap();
    let renewed = facts(&world.chain, messages, PageRequest::first(1));
    let post = &renewed.items[0];
    assert!(
        !post.current,
        "its heir is the agent's current conversation now"
    );
    assert_eq!(post.bound, None);
    assert_eq!(post.topic.as_deref(), Some("Finding why payments is slow"));
}

#[test]
fn message_selection_pages_before_reading_origins_and_unknown_posts_stay_unknown() {
    let world = world();
    let thread = world.opened("input", "hello", Some(WINDOW));
    super::schedule::turn(
        &world,
        3,
        &[(
            "post",
            "post",
            json!({"at":room_at("general"),"text":"answer"}),
        )],
    );
    let messages = vec!["unknown".into(), format!("harness-{thread}-post")];
    let first = facts(&world.chain, messages.clone(), PageRequest::first(1));
    assert!(first.items.is_empty());
    let second = facts(&world.chain, messages, PageRequest::resume(first.next, 1));
    assert_eq!(second.items[0].conversation, thread);
    assert!(second.next.is_none());
}

#[test]
fn refused_posts_have_no_origin() {
    let world = world();
    let thread = world.opened("input", "hello", Some(WINDOW));
    super::schedule::turn(
        &world,
        3,
        &[(
            "post",
            "post",
            json!({"at":room_at("missing"), "text":"not posted"}),
        )],
    );
    assert!(
        facts(
            &world.chain,
            vec![format!("harness-{thread}-post")],
            PageRequest::first(1)
        )
        .items
        .is_empty()
    );
}

#[test]
fn reused_tool_id_cannot_relabel_a_successful_posts_answer() {
    let world = world();
    let thread = world.opened("input", "hello", Some(WINDOW));
    let input = json!({"at":room_at("general"), "text":"answer"});
    super::schedule::turn(&world, 3, &[("post", "post", input.clone())]);
    let messages = vec![format!("harness-{thread}-post")];
    let before = facts(&world.chain, messages.clone(), PageRequest::first(1));
    world.mention("later", "and then?");
    world.chain.at(5, 0);
    model_says_after(
        &world.chain,
        json!([tool_use("post", "post", input)]),
        "tool_use",
        1234,
    );
    assert_eq!(
        facts(&world.chain, messages, PageRequest::first(1)).items,
        before.items
    );
}

#[test]
fn posts_keep_the_effort_of_their_request_across_a_pending_change() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("input", "hello", Some(WINDOW));
    let (original, _) = open_request(chain);
    assert!(body(chain, &original).get("thinking").is_none());
    let expected = ModelKept {
        model: MODEL.into(),
        provider: model_wire::anthropic::PROVIDER.into(),
        max_tokens: 1024,
        thinking: None,
        compact_at: None,
        service: None,
    };
    chain
        .submit(
            signed(ADA),
            PROGRAM,
            &Op::ChangeModel {
                thread,
                destination: ModelKept {
                    thinking: Some(Thinking::Off),
                    ..expected.clone()
                },
                expected,
                compact: false,
            },
        )
        .unwrap();
    let input = json!({"at":room_at("general"), "text":"answer"});
    assert_eq!(open_request(chain).0.id, original.id);
    super::schedule::turn(&world, 3, &[("first", "post", input.clone())]);
    let sent = body(chain, &open_request(chain).0);
    assert_eq!(sent["thinking"], "off");
    super::schedule::turn(&world, 5, &[("second", "post", input)]);
    let messages = vec![
        format!("harness-{thread}-first"),
        format!("harness-{thread}-second"),
    ];
    let page = PageRequest::first(messages.len() as u64);
    let old = facts(chain, messages.clone(), page.clone());
    let Reply::PostDetails(details) = chain
        .query(PROGRAM, &Query::PostDetails { messages, page })
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(details.items.len(), 2);
    assert_eq!(details.items[0].thinking, None);
    assert_eq!(details.items[1].thinking, Some(Thinking::Off));
    for (post, detail) in old.items.iter().zip(details.items) {
        assert_eq!(post, &detail.facts);
    }
}
