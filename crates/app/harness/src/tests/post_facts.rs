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
            "chat_post",
            json!({"channel":"general","text":"answer"}),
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
    assert_eq!(
        facts(&world.chain, messages, PageRequest::first(1)).items,
        before.items
    );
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
            "chat_post",
            json!({"channel":"general","text":"answer"}),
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
            "chat_post",
            json!({"channel":"missing", "text":"not posted"}),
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
    let input = json!({"channel":"general", "text":"answer"});
    super::schedule::turn(&world, 3, &[("post", "chat_post", input.clone())]);
    let messages = vec![format!("harness-{thread}-post")];
    let before = facts(&world.chain, messages.clone(), PageRequest::first(1));
    world.chain.at(5, 0);
    model_says_after(
        &world.chain,
        json!([tool_use("post", "chat_post", input)]),
        "tool_use",
        1234,
    );
    assert_eq!(
        facts(&world.chain, messages, PageRequest::first(1)).items,
        before.items
    );
}
