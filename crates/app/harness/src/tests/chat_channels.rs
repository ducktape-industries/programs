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

#[test]
fn chat_channels_says_each_rooms_owner_and_whose_seat_and_chat_members_lists_the_seated() {
    let world = world();
    let chain = &world.chain;
    for (id, policy) in [
        ("crew", chat::PostPolicy::MembersOnly),
        ("lobby", chat::PostPolicy::Open),
    ] {
        let create = chat::Op::CreateChannel {
            channel_id: id.into(),
            name: id.into(),
            post_policy: policy,
        };
        chain.submit(signed(ADA), chat::PROGRAM, &create).unwrap();
    }
    let seat_agent = chat::Op::SetMembership {
        channel_id: "crew".into(),
        principal: Principal::Account(world.agent),
        member: true,
    };
    chain
        .submit(signed(ADA), chat::PROGRAM, &seat_agent)
        .unwrap();
    let with_agent = chat::Op::CreateDmChannel {
        counterpart: world.agent,
        name: "ada and the agent".into(),
    };
    chain
        .submit(signed(ADA), chat::PROGRAM, &with_agent)
        .unwrap();
    let with_bo = chat::Op::CreateDmChannel {
        counterpart: world.bo,
        name: "ada and bo".into(),
    };
    chain.submit(signed(ADA), chat::PROGRAM, &with_bo).unwrap();
    let agent_dm = chat::dm_channel_id(world.ada, world.agent);
    let bo_dm = chat::dm_channel_id(world.ada, world.bo);
    let thread = world.opened("m1", "which rooms am I in?", Some(WINDOW));
    super::forge_tools::turn(
        chain,
        3,
        &[
            ("all", "chat_channels", json!({})),
            ("mine", "chat_channels", json!({ "member": true })),
            (
                "bo_in",
                "chat_channels",
                json!({ "account": world.bo, "member": true }),
            ),
            ("crew", "chat_members", json!({ "channel": "crew" })),
            ("ours", "chat_members", json!({ "channel": agent_dm })),
            ("theirs", "chat_members", json!({ "channel": bo_dm })),
            ("nowhere", "chat_members", json!({ "channel": "nowhere" })),
        ],
    );
    let answer = |call| super::forge_tools::answered(chain, thread, call);
    let all = answer("all");
    let row = |id: &str| {
        all["channels"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["id"] == id)
            .cloned()
            .unwrap()
    };
    let ada = json!(format!("account {}", world.ada));
    let agent = json!(format!("account {}", world.agent));
    let bo = json!(format!("account {}", world.bo));
    assert_eq!(row("crew")["owner"], ada);
    assert_eq!(row("crew")["member"], true);
    assert_eq!(row("lobby")["member"], false);
    assert_eq!(row(&agent_dm)["member"], true);
    assert_eq!(row(&bo_dm)["member"], false);
    let mut mine = ids(&answer("mine").to_string());
    mine.retain(|id| id != "general");
    let mut expected = vec!["crew".to_owned(), agent_dm.clone()];
    expected.sort();
    assert_eq!(mine, expected);
    assert_eq!(ids(&answer("bo_in").to_string()), [bo_dm]);
    let crew = answer("crew");
    assert_eq!(crew["owner"], ada);
    assert_eq!(crew["members"], json!([ada, agent]));
    let ours = answer("ours")["members"].as_array().unwrap().clone();
    assert!(ours.contains(&ada), "{ours:?}");
    assert!(ours.contains(&agent), "{ours:?}");
    assert!(!ours.contains(&bo), "{ours:?}");
    let refused = super::forge_tools::refusal(chain, thread, "theirs");
    assert!(refused.contains("only its two peers"), "{refused}");
    let missing = super::forge_tools::refusal(chain, thread, "nowhere");
    assert!(missing.contains("no channel nowhere"), "{missing}");
}
