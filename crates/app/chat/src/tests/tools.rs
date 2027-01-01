//! What the chat_* tools read of the rooms: each with its owner by name and whether a reader sits
//! there, a room found by name or by its id, and who is in one.
use serde_json::{Value, json};

use super::*;
use crate::tool::{ChannelsArgs, MembersArgs, ToolQuery};

fn tool(chat: &Chat, tool: ToolQuery) -> (Value, bool) {
    match chat.ask(Query::Tool(tool)) {
        Reply::Tool {
            json,
            found_nothing,
        } => (serde_json::from_str(&json).unwrap(), found_nothing),
        other => panic!("Tool answered {other:?}"),
    }
}

fn every_room() -> ChannelsArgs {
    ChannelsArgs {
        name: None,
        account: Some(2),
        member: None,
        limit: None,
        cursor: None,
    }
}

fn named(name: &str) -> ChannelsArgs {
    ChannelsArgs {
        name: Some(name.into()),
        ..every_room()
    }
}

fn rooms(chat: &Chat, args: ChannelsArgs) -> (Vec<String>, bool) {
    let (answer, found_nothing) = tool(chat, ToolQuery::Channels(args));
    let rooms = answer["channels"].as_array().unwrap();
    let ids = rooms.iter().map(|room| room["id"].as_str().unwrap().into());
    (ids.collect(), found_nothing)
}

fn three_rooms() -> Chat {
    let mut chat = Chat::default();
    let engineering = Op::CreateChannel {
        channel_id: "eng-room".into(),
        name: "The Engineering room".into(),
        post_policy: PostPolicy::Open,
    };
    chat.ok(&ADA, engineering);
    chat.ok(&ADA, create("general", PostPolicy::Open));
    chat.ok(&ADA, create("j-071", PostPolicy::MembersOnly));
    let seats_bo = Op::SetMembership {
        channel_id: "j-071".into(),
        principal: BO,
        member: true,
    };
    chat.ok(&ADA, seats_bo);
    chat
}

#[test]
fn a_room_is_listed_with_its_owner_its_last_word_and_the_seat_of_whom_the_call_asks_about() {
    let chat = three_rooms();
    chat.standing(&[("j-071", 7, 1_798_790_400_000)]);
    let (answer, _) = tool(&chat, ToolQuery::Channels(every_room()));
    assert_eq!(answer["next"], Value::Null);
    let of_bo = json!({
        "id": "j-071",
        "name": "j-071",
        "owner": "user1 (account 1)",
        "member": true,
        "members_only": true,
        "archived": false,
        "last_said": "2027-01-01T08:00:00Z",
    });
    assert_eq!(answer["channels"][2], of_bo);
    assert_eq!(answer["channels"][1]["last_said"], Value::Null);
    let seated = |member| ChannelsArgs {
        member: Some(member),
        ..every_room()
    };
    assert_eq!(rooms(&chat, seated(true)).0, ["j-071"]);
    assert_eq!(rooms(&chat, seated(false)).0, ["eng-room", "general"]);
}

#[test]
fn a_room_is_found_by_a_word_of_its_name_in_any_case_and_by_its_id() {
    let chat = three_rooms();
    for name in ["engineering", "ENGIN", "the", "#engineering", " eng-room "] {
        assert_eq!(rooms(&chat, named(name)).0, ["eng-room"], "{name}");
    }
    assert_eq!(rooms(&chat, named("j-071")).0, ["j-071"]);
    assert_eq!(rooms(&chat, named("payroll")), (Vec::new(), true));
}

#[test]
fn the_members_of_a_room_are_its_owner_and_a_page_of_who_sits_there() {
    let chat = three_rooms();
    let seated = |channel: &str| {
        let args = MembersArgs {
            channel: channel.into(),
            limit: None,
            cursor: None,
        };
        Query::Tool(ToolQuery::Members(args))
    };
    let Reply::Tool { json, .. } = chat.ask(seated("j-071")) else {
        panic!("Tool answers a tool");
    };
    let answer: Value = serde_json::from_str(&json).unwrap();
    assert_eq!(answer["owner"], "user1 (account 1)");
    let members = answer["members"].as_array().unwrap();
    assert!(members.contains(&json!("user2 (account 2)")), "{answer}");

    let refused = crate::Chat::query(&chat.reads(), seated("payroll")).unwrap_err();
    assert!(
        refused.to_string().contains("no channel payroll"),
        "{refused}"
    );
}
