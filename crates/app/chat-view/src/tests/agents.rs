//! Authors in the room, read from identity alone: whom an agent would not
//! answer, said before the reader writes; and the card an author's face or
//! name opens, which sends them a message.
use super::*;
use identity::Ownership;

fn agent(number: u64, name: &str, calls: Option<&str>) -> chat::Profile {
    chat::Profile {
        kind: chat::Kind::Program {
            script: calls.map(|calls| identity_contract::Script {
                calls: calls.into(),
                config: String::new(),
            }),
            manager: 10,
            category: chat::Category::Agent,
            standing: chat::Standing::Active,
        },
        ..person(number, name)
    }
}

fn agents() -> (TestAppContext, Entity<Chat>) {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    answer_both(
        &cx.host(),
        rooms_alone(|query| {
            Ok(match query {
                Asked::Chat(Query::Channels { .. }) => Answer::Rooms(page(vec![
                    channel("general", "General", 4),
                    channel("dm-7-11", "dm", 0),
                    channel("dm-7-12", "dm", 0),
                    channel("dm-7-13", "dm", 0),
                ])),
                Asked::Talk(conversations::Query::Roots {
                    at:
                        conversations::Address {
                            resource: conversations::Resource { id: channel_id, .. },
                            ..
                        },
                    ..
                }) if channel_id == "general" => {
                    Answer::Talk(conversations::Reply::Roots(page(vec![
                        row(1, 7, "hello"),
                        row(2, 11, "on it"),
                        row(3, 12, "done"),
                        row(4, 13, "idle"),
                        row(5, 14, "hi"),
                    ])))
                }
                query => chat_reply(query),
            })
        }),
    );
    cx.host().handle::<Ask<Identity>>(|query| {
        Ok(match query {
            identity::Query::List { .. } => accounts(
                [
                    person(7, "eddy"),
                    person(10, "ada"),
                    agent(11, "scout", Some("harness")),
                    agent(12, "atlas", Some("harness")),
                    agent(13, "sage", None),
                    person(14, "bo"),
                ]
                .map(account)
                .to_vec(),
            ),
            identity::Query::Narrowed { .. } => identity::Reply::Narrowed(identity::PageResponse {
                height: 1,
                items: vec![
                    (11, Ownership::Owner),
                    (12, Ownership::Listed(vec![identity::Party::Account(14)])),
                ],
                next: None,
            }),
            identity::Query::Device { .. } => identity::Reply::Device(None),
            identity::Query::Devices { .. } => identity::Reply::Devices(page(Vec::new())),
            identity::Query::DeviceEntry { .. } => identity::Reply::Device(None),
            identity::Query::DeviceEntries { .. } => identity::Reply::Devices(page(Vec::new())),
            identity::Query::Generation { .. } => {
                return Err(view::host::Error::new(
                    "unsupported",
                    "this network keeps no device generations",
                ));
            }
            query => panic!("unexpected identity query: {query:?}"),
        })
    });
    let view = cx.open::<Chat>();
    cx.run_until_parked();
    seat(&mut cx);
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    (cx, view)
}

#[test]
fn a_dm_header_says_when_the_agent_will_not_reply() {
    let (mut cx, view) = agents();
    assert!(cx.find("chat-room-unanswered").is_none(), "a channel");
    for (peer, line) in [
        (
            11,
            Some("scout answers its manager only. Messages here get no reply."),
        ),
        (
            12,
            Some("atlas answers listed people only. Messages here get no reply."),
        ),
        (13, None),
    ] {
        home(&mut cx, &view);
        cx.simulate_click(&format!("chat-sidebar-dm-{peer}"));
        cx.run_until_parked();
        match line {
            Some(line) => assert!(cx.has_text(line), "{:?}", cx.texts()),
            None => assert!(cx.find("chat-room-unanswered").is_none()),
        }
        assert!(cx.find("chat-room-frame").is_some());
    }
}
