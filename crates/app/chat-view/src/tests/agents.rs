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

fn opened_link(cx: &TestAppContext) -> Option<String> {
    cx.host().requests::<view::methods::LinkOpen>().pop()
}

fn focus_given(cx: &TestAppContext) -> Option<wire::ElementIdWire> {
    let asked = cx.host().requests::<view::methods::HostWidget>();
    asked.into_iter().rev().find_map(|command| match command {
        wire::WidgetCommand::Focus { target } => target.last().cloned(),
        _ => None,
    })
}

fn named(key: &str) -> Option<wire::ElementIdWire> {
    Some(wire::ElementIdWire::Name(key.into()))
}

#[test]
fn the_mention_menu_says_which_agents_would_not_answer_the_writer() {
    let (_cx, view) = agents();
    let hints: Vec<(String, Option<String>)> = view.read(|chat| {
        let choices = chat.mention_choices();
        choices.into_iter().map(|c| (c.label, c.hint)).collect()
    });
    let hint = |label: &str| {
        let (_, hint) = hints.iter().find(|(l, _)| l == label).expect(label);
        hint.clone()
    };
    assert_eq!(hint("scout").as_deref(), Some("Answers its manager only"));
    assert_eq!(hint("atlas").as_deref(), Some("Answers listed people only"));
    assert_eq!(hint("sage"), None);
    assert_eq!(hint("ada"), None);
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
        assert!(cx.find(&format!("draft-dm-7-{peer}/editor")).is_some());
    }
}

#[test]
fn an_agents_face_opens_its_card() {
    let (mut cx, view) = agents();
    assert!(
        cx.interactivity("chat-message-m3-avatar")
            .aria
            .label
            .as_deref()
            .is_some_and(|label| label.ends_with("’s card")),
        "an agent's face says it opens a card"
    );
    cx.simulate_click("chat-message-m3-avatar");
    cx.run_until_parked();
    view.read(|chat| {
        let menu = chat.menu.as_ref().expect("the card is open");
        assert_eq!((menu.seq, menu.mode), (3, Mode::Profile));
    });
    assert!(opened_link(&cx).is_none(), "no link yet");
    assert!(cx.find("chat-card-badge").is_some());
    assert!(cx.has_text("Agent · managed by ada"));
    assert!(cx.has_text("Answers its manager and bo"));
    assert!(cx.find("chat-card-work-record").is_none());
    assert_eq!(
        focus_given(&cx),
        named("chat-card-send-message"),
        "its first button takes the keys"
    );
    cx.simulate_click("chat-card-open-profile");
    cx.run_until_parked();
    assert_eq!(
        opened_link(&cx).as_deref(),
        Some("duck://testnet-0a1b2c3d/identity/12")
    );
    view.read(|chat| assert!(chat.menu.is_none()));

    cx.simulate_click("chat-message-m2-author");
    cx.run_until_parked();
    assert!(cx.has_text("Answers its manager only"));
    cx.simulate_click("chat-card-send-message");
    cx.run_until_parked();
    view.read(|chat| {
        assert!(chat.menu.is_none());
        let room = chat.room.as_ref().map(|room| room.id.as_str());
        assert_eq!(room, Some("dm-7-11"), "the room already open");
    });
}

#[test]
fn a_persons_card_sends_them_a_message_in_a_room_not_yet_open() {
    let (mut cx, view) = agents();
    cx.simulate_click("chat-message-m5-avatar");
    cx.run_until_parked();
    assert!(opened_link(&cx).is_none(), "the card, not the profile page");
    view.read(|chat| {
        let menu = chat.menu.as_ref().expect("the card is open");
        assert_eq!((menu.seq, menu.mode), (5, Mode::Profile));
    });
    assert!(
        cx.find("chat-card-answers").is_none(),
        "only an agent's answers"
    );
    assert_eq!(focus_given(&cx), named("chat-card-send-message"));
    cx.simulate_click("chat-card-send-message");
    cx.run_until_parked();
    view.read(|chat| {
        assert!(chat.menu.is_none());
        let room = chat.room.as_ref().map(|room| room.id.as_str());
        assert_eq!(room, Some("dm-7-14"));
    });
    assert!(cx.find("draft-dm-7-14/editor").is_some(), "its composer");
}

#[test]
fn the_readers_own_card_offers_no_message() {
    let (mut cx, view) = agents();
    cx.simulate_click("chat-message-m1-author");
    cx.run_until_parked();
    view.read(|chat| {
        let mode = chat.menu.as_ref().map(|menu| menu.mode);
        assert_eq!(mode, Some(Mode::Profile));
    });
    assert!(cx.find("chat-card-send-message").is_none());
    assert_eq!(focus_given(&cx), named("chat-card-open-profile"));
}
