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

#[test]
fn chat_ask_posts_an_ask_its_addressee_finds_in_asks_and_refuses_a_malformed_one() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "ask bo", Some(WINDOW));
    chain.at(3, 0);
    let ask = json!({
        "channel": "general",
        "to": [world.bo],
        "question": "Which cache do we keep?",
        "options": [{ "label": "redis", "detail": "what runs now" }, { "label": "none" }],
        "default": 0
    });
    let lone = json!({
        "channel": "general",
        "to": [world.bo],
        "question": "Which cache?",
        "options": [{ "label": "redis" }]
    });
    let calls = json!([
        tool_use("toolu_a", "chat_ask", ask),
        tool_use("toolu_l", "chat_ask", lone)
    ]);
    model_says(chain, calls, "tool_use");
    chain.at(4, 0);
    let_call_run(chain, "toolu_a");
    let (answer, failed) = result_of(chain, thread, "toolu_a");
    assert!(!failed, "{answer}");
    let answer: Value = serde_json::from_str(&answer).unwrap();
    let seq = answer["seq"].as_u64().unwrap();
    assert_eq!(answer["channel"], "general");
    let refused = frames(chain, thread)
        .into_iter()
        .find_map(|body| match body {
            Body::Refused { call, problem, .. } if call == "toolu_l" => Some(problem),
            _ => None,
        });
    let refused = refused.expect("the lone option is refused");
    assert!(refused.contains("2 to 4"), "{refused}");
    assert!(posted(chain, thread, "toolu_l").is_none());
    assert_eq!(open_asks(chain, world.bo), vec![seq]);
    let row = posted(chain, thread, "toolu_a").unwrap();
    assert_eq!(row.author, Principal::Account(world.agent));
    let read = chat::asking::read(&row.blocks).unwrap();
    assert_eq!((read.to.clone(), read.default), (vec![world.bo], Some(0)));
    assert_eq!(chat::asking::answer(&read, "2"), Some(1));
}
