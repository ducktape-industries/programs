use super::*;

fn ids(text: &str) -> Vec<String> {
    let answer: Value = serde_json::from_str(text).unwrap();
    assert_eq!(answer["next"], Value::Null, "{text}");
    let channels = answer["channels"].as_array().unwrap();
    let mut ids: Vec<String> = channels
        .iter()
        .map(|channel| channel["id"].as_str().unwrap().to_owned())
        .collect();
    ids.sort();
    ids
}

#[test]
fn chat_channels_with_a_name_lists_only_the_channels_whose_name_or_id_holds_it_in_any_case() {
    let world = world();
    let chain = &world.chain;
    for (id, name) in [("j-071", "j-071 · efficiency"), ("eng-room", "Engineering")] {
        let create = chat::Op::CreateChannel {
            channel_id: id.into(),
            name: name.into(),
            post_policy: chat::PostPolicy::Open,
        };
        chain.submit(signed(ADA), chat::PROGRAM, &create).unwrap();
    }
    let thread = world.opened("m1", "which room is j-071?", Some(WINDOW));
    chain.at(3, 0);
    let calls = json!([
        tool_use("toolu_id", "chat_channels", json!({ "name": "J-071" })),
        tool_use("toolu_name", "chat_channels", json!({ "name": "engineer" })),
        tool_use("toolu_none", "chat_channels", json!({ "name": "nowhere" })),
        tool_use("toolu_all", "chat_channels", json!({})),
    ]);
    model_says(chain, calls, "tool_use");
    chain.at(4, 0);
    for call in ["toolu_id", "toolu_name", "toolu_none", "toolu_all"] {
        let_call_run(chain, call);
    }
    let answer = |call| {
        let (text, failed) = result_of(chain, thread, call);
        assert!(!failed, "{text}");
        ids(&text)
    };
    assert_eq!(answer("toolu_id"), ["j-071"]);
    assert_eq!(answer("toolu_name"), ["eng-room"]);
    assert!(answer("toolu_none").is_empty());
    assert_eq!(answer("toolu_all"), ["eng-room", "general", "j-071"]);
}

#[test]
fn named_channel_pages_preserve_matches_and_empty_page_continuations() {
    let world = world();
    let chain = &world.chain;
    let names = ["a-match", "b-else", "c-match"];
    for name in names {
        chain
            .submit(
                signed(ADA),
                chat::PROGRAM,
                &chat::Op::CreateChannel {
                    channel_id: name.into(),
                    name: name.into(),
                    post_policy: chat::PostPolicy::Open,
                },
            )
            .unwrap();
    }
    let thread = world.opened("m1", "find matching rooms", Some(WINDOW));
    let mut cursor = Value::Null;
    let mut found = Vec::new();
    let mut height = 3;
    let mut empty_with_next = false;
    loop {
        let call = format!("page-{height}");
        super::forge_tools::turn(
            chain,
            height,
            &[(
                &call,
                "chat_channels",
                json!({"name":"MATCH", "limit":1, "cursor":cursor}),
            )],
        );
        let answer = super::forge_tools::answered(chain, thread, &call);
        let items = answer["channels"].as_array().unwrap();
        assert!(items.len() <= 1);
        cursor = answer["next"].clone();
        empty_with_next |= items.is_empty() && !cursor.is_null();
        found.extend(
            items
                .iter()
                .map(|item| item["id"].as_str().unwrap().to_owned()),
        );
        if cursor.is_null() {
            break;
        }
        height += 2;
    }
    assert_eq!(found, ["a-match", "c-match"]);
    assert!(empty_with_next);
}

#[test]
fn default_named_channel_result_does_not_gather_all_pages() {
    let world = world();
    let chain = &world.chain;
    for index in 0..=store::LISTED {
        let id = format!("match-{index:04}");
        chain
            .submit(
                signed(ADA),
                chat::PROGRAM,
                &chat::Op::CreateChannel {
                    channel_id: id.clone(),
                    name: id,
                    post_policy: chat::PostPolicy::Open,
                },
            )
            .unwrap();
    }
    let thread = world.opened("m1", "find matching rooms", Some(WINDOW));
    super::forge_tools::turn(
        chain,
        3,
        &[("default", "chat_channels", json!({"name":"match"}))],
    );
    let value = super::forge_tools::answered(chain, thread, "default");
    assert!(value["channels"].as_array().unwrap().len() <= store::LISTED as usize);
    assert!(!value["next"].is_null());
}
