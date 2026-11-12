use super::*;

fn open_asks(chain: &MockChain, account: AccountNumber) -> Vec<u64> {
    let asked = chat::Query::Asks {
        account,
        rows: 1,
        page: PageRequest::every(),
    };
    let chat::Reply::Asks(page) = chain.query(chat::PROGRAM, &asked).unwrap() else {
        panic!()
    };
    (page.items.iter())
        .flat_map(|place| place.asks.iter().map(|ask| ask.seq))
        .collect()
}

fn posted(chain: &MockChain, thread: u64, call: &str) -> Option<chat::MsgRow> {
    let asked = chat::Query::MessageById {
        message_id: format!("harness-{thread}-{call}"),
    };
    let chat::Reply::Message(row) = chain.query(chat::PROGRAM, &asked).unwrap() else {
        panic!()
    };
    row
}

fn agent_posts(world: &World, posts: &[(&str, Value)], running: &[&str]) -> u64 {
    let chain = &world.chain;
    let thread = world.opened("m1", "ask bo", Some(WINDOW));
    chain.at(3, 0);
    let calls: Vec<Value> = (posts.iter())
        .map(|(call, input)| tool_use(call, "chat_post", input.clone()))
        .collect();
    model_says(chain, Value::Array(calls), "tool_use");
    chain.at(4, 0);
    for call in running {
        let_call_run(chain, call);
    }
    thread
}

#[test]
fn a_question_put_first_to_a_person_goes_up_as_their_ask() {
    let world = world();
    let chain = &world.chain;
    let text = format!(
        "<@{}> Do we keep the redis cache?\nIt is what runs now.",
        world.bo
    );
    let post = json!({ "channel": "general", "text": text });
    let thread = agent_posts(&world, &[("toolu_q", post)], &["toolu_q"]);
    let (said, failed) = result_of(chain, thread, "toolu_q");
    assert!(!failed, "{said}");
    assert!(said.contains("as an ask"), "{said}");
    let row = posted(chain, thread, "toolu_q").expect("the post went up");
    let ask = chat::asking::read(&row.blocks).expect("the post reads as an ask");
    assert_eq!(ask.to, vec![world.bo]);
    assert_eq!(ask.question, "Do we keep the redis cache?");
    assert_eq!(open_asks(chain, world.bo), vec![row.seq]);
}

#[test]
fn a_mention_line_then_a_question_line_goes_up_as_their_ask() {
    let world = world();
    let chain = &world.chain;
    let text = format!(
        "<@{}>\nDo we keep the redis cache?\nIt is what runs now.",
        world.bo
    );
    let post = json!({ "channel": "general", "text": text });
    let thread = agent_posts(&world, &[("toolu_m", post)], &["toolu_m"]);
    let (said, failed) = result_of(chain, thread, "toolu_m");
    assert!(!failed, "{said}");
    assert!(said.contains("as an ask"), "{said}");
    let row = posted(chain, thread, "toolu_m").expect("the post went up");
    let ask = chat::asking::read(&row.blocks).expect("the post reads as an ask");
    assert_eq!(ask.to, vec![world.bo]);
    assert_eq!(ask.question, "Do we keep the redis cache?");
    assert_eq!(open_asks(chain, world.bo), vec![row.seq]);
}

#[test]
fn a_question_to_a_person_after_the_first_line_goes_up_plain_with_a_hint() {
    let world = world();
    let chain = &world.chain;
    let text = format!(
        "The cache misses climb on dev.\n<@{}> do we keep redis?",
        world.bo
    );
    let post = json!({ "channel": "general", "text": text });
    let thread = agent_posts(&world, &[("toolu_l", post)], &["toolu_l"]);
    let (said, failed) = result_of(chain, thread, "toolu_l");
    assert!(!failed, "{said}");
    assert!(said.contains("put the question first"), "{said}");
    let row = posted(chain, thread, "toolu_l").expect("the post went up");
    assert_eq!(chat::asking::read(&row.blocks), None);
    assert!(open_asks(chain, world.bo).is_empty());
}

#[test]
fn a_question_to_an_agent_goes_up_plain_without_a_hint() {
    let world = world();
    let chain = &world.chain;
    let text = format!("<@{}> Do we keep the redis cache?", world.agent);
    let post = json!({ "channel": "general", "text": text });
    let thread = agent_posts(&world, &[("toolu_a", post)], &["toolu_a"]);
    let (said, failed) = result_of(chain, thread, "toolu_a");
    assert_eq!((said.as_str(), failed), (crate::tools::NIL_ANSWER, false));
    let row = posted(chain, thread, "toolu_a").expect("the post went up");
    assert_eq!(chat::asking::read(&row.blocks), None);
    assert!(open_asks(chain, world.agent).is_empty());
}

#[test]
fn an_ask_field_posts_its_options_ahead_of_the_text_and_a_malformed_one_is_refused() {
    let world = world();
    let chain = &world.chain;
    let ask = json!({
        "channel": "general",
        "text": "Both were measured on dev.",
        "ask": {
            "to": [world.bo],
            "question": "Which cache do we keep?",
            "options": [{ "label": "redis", "detail": "what runs now" }, { "label": "none" }],
            "default": 0
        }
    });
    let lone = json!({
        "channel": "general",
        "ask": { "to": [world.bo], "question": "Which cache?", "options": [{ "label": "redis" }] }
    });
    let posts = [("toolu_o", ask), ("toolu_lone", lone)];
    let thread = agent_posts(&world, &posts, &["toolu_o"]);
    let refused = (frames(chain, thread).into_iter()).find_map(|body| match body {
        Body::Refused { call, problem, .. } if call == "toolu_lone" => Some(problem),
        _ => None,
    });
    let refused = refused.expect("the lone option is refused");
    assert!(refused.contains("2 to 4"), "{refused}");
    assert!(posted(chain, thread, "toolu_lone").is_none());
    let row = posted(chain, thread, "toolu_o").expect("the ask went up");
    assert_eq!(row.author, Principal::Account(world.agent));
    assert!(
        row.text.ends_with("Both were measured on dev."),
        "{}",
        row.text
    );
    let read = chat::asking::read(&row.blocks).expect("the post reads as an ask");
    assert_eq!((read.to.clone(), read.default), (vec![world.bo], Some(0)));
    assert_eq!(chat::asking::answer(&read, "2"), Some(1));
    assert_eq!(open_asks(chain, world.bo), vec![row.seq]);
}

#[test]
fn an_ask_field_keeps_its_options_whole_when_its_text_opens_with_a_numbered_list() {
    let world = world();
    let chain = &world.chain;
    let ask = json!({
        "channel": "general",
        "text": "1. measured on dev\n2. measured on lat1",
        "ask": {
            "to": [world.bo],
            "question": "Which cache do we keep?",
            "options": [{ "label": "redis" }, { "label": "none" }]
        }
    });
    let thread = agent_posts(&world, &[("toolu_n", ask)], &["toolu_n"]);
    let row = posted(chain, thread, "toolu_n").expect("the ask went up");
    let read = chat::asking::read(&row.blocks).expect("the post reads as an ask");
    let labels: Vec<&str> = read
        .options
        .iter()
        .map(|choice| choice.label.as_str())
        .collect();
    assert_eq!(labels, ["redis", "none"]);
    assert!(row.text.ends_with("measured on lat1"), "{}", row.text);
    assert_eq!(open_asks(chain, world.bo), vec![row.seq]);
}

#[test]
fn a_question_first_whose_numbered_lines_are_not_options_says_so() {
    let world = world();
    let chain = &world.chain;
    let text = format!("<@{}> Which cache do we keep?\n1. redis", world.bo);
    let post = json!({ "channel": "general", "text": text });
    let thread = agent_posts(&world, &[("toolu_u", post)], &["toolu_u"]);
    let (said, failed) = result_of(chain, thread, "toolu_u");
    assert!(!failed, "{said}");
    assert!(said.contains("read as its options"), "{said}");
    assert!(!said.contains("put the question first"), "{said}");
    let row = posted(chain, thread, "toolu_u").expect("the post went up");
    assert_eq!(chat::asking::read(&row.blocks), None);
    assert!(open_asks(chain, world.bo).is_empty());
}

#[test]
fn a_post_that_tags_no_account_and_does_not_end_the_chain_is_refused() {
    let world = world();
    let chain = &world.chain;
    for _ in 0..2 {
        let twin = identity::Op::CreateAgent {
            name: "Twin".into(),
        };
        identity_op(chain, ADA, twin).unwrap();
    }
    let posts = [
        (
            "toolu_u",
            json!({ "channel": "general", "text": "the build is green" }),
        ),
        (
            "toolu_a",
            json!({ "channel": "general", "text": "@all the build is green" }),
        ),
        (
            "toolu_k",
            json!({ "channel": "general", "text": "@nobody the build is green" }),
        ),
        (
            "toolu_t",
            json!({ "channel": "general", "text": "@twin the build is green" }),
        ),
    ];
    let running: Vec<&str> = posts.iter().map(|(call, _)| *call).collect();
    let thread = agent_posts(&world, &posts, &running);
    for call in running {
        let (said, failed) = result_of(chain, thread, call);
        assert!(failed, "{said}");
        assert!(said.contains("ends: true"), "{said}");
        assert!(posted(chain, thread, call).is_none(), "{call}");
    }
}

#[test]
fn a_post_that_ends_the_chain_or_names_someone_goes_up() {
    let world = world();
    let chain = &world.chain;
    let tagged = format!("<@{}> the build is green", world.bo);
    let posts = [
        (
            "toolu_e",
            json!({ "channel": "general", "text": "the build is green", "ends": true }),
        ),
        ("toolu_n", json!({ "channel": "general", "text": tagged })),
        (
            "toolu_t",
            json!({ "channel": "general", "text": "@bo the build is green" }),
        ),
    ];
    let running = ["toolu_e", "toolu_n", "toolu_t"];
    let thread = agent_posts(&world, &posts, &running);
    for call in running {
        let (said, failed) = result_of(chain, thread, call);
        assert!(!failed, "{said}");
        assert!(posted(chain, thread, call).is_some(), "{call}");
    }
}

#[test]
fn a_post_that_records_an_answer_given_elsewhere_closes_its_ask_for_everyone_it_names() {
    let world = world();
    let chain = &world.chain;
    let text = format!("<@{}> Do we keep the redis cache?", world.bo);
    let asked = json!({ "channel": "general", "text": text });
    let thread = agent_posts(&world, &[("toolu_q", asked)], &["toolu_q"]);
    let ask = posted(chain, thread, "toolu_q").expect("the ask went up");
    assert_eq!(open_asks(chain, world.bo), vec![ask.seq]);
    let recorded = json!({
        "channel": "general",
        "text": format!("<@{}> keeping redis, as you said in its job room", world.bo),
        "closes_asks": [{ "channel": "general", "seq": ask.seq }]
    });
    let calls = json!([tool_use("toolu_c", "chat_post", recorded)]);
    model_says(chain, calls, "tool_use");
    chain.at(5, 0);
    let_call_run(chain, "toolu_c");
    let (said, failed) = result_of(chain, thread, "toolu_c");
    assert!(!failed, "{said}");
    assert!(posted(chain, thread, "toolu_c").is_some());
    assert!(open_asks(chain, world.bo).is_empty());
}

#[test]
fn a_post_closing_an_ask_another_put_is_refused_and_posts_nothing() {
    let world = world();
    let chain = &world.chain;
    world.post(
        BO,
        "general",
        "b1",
        &format!("<@{}> **Ship it?** #ask", world.ada),
    );
    let by_id = chat::Query::MessageById {
        message_id: "b1".into(),
    };
    let chat::Reply::Message(Some(bos)) = chain.query(chat::PROGRAM, &by_id).unwrap() else {
        panic!()
    };
    let closing = json!({
        "channel": "general",
        "text": format!("<@{}> shipped", world.ada),
        "closes_asks": [{ "channel": "general", "seq": bos.seq }]
    });
    let thread = agent_posts(&world, &[("toolu_x", closing)], &["toolu_x"]);
    let (said, failed) = result_of(chain, thread, "toolu_x");
    assert!(failed, "{said}");
    assert!(posted(chain, thread, "toolu_x").is_none());
    assert_eq!(open_asks(chain, world.ada), vec![bos.seq]);
}
