//! Who reads: the seated key, the account it gains, the names it learns.
use super::*;

#[test]
fn an_account_gained_later_re_enables_create_channel() {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    let props = cx.host().stream::<HostSession>();
    let key = cx.host().stream::<view::methods::WatchKey>();
    let view = cx.open::<Chat>();
    key.send(view::methods::KeyState::Open("0102".into()));
    props.send(Session {
        account: None,
        ..session()
    });
    cx.host().stream::<HostVisible>().send(true);
    cx.run_until_parked();
    view.read(|chat| assert_eq!(chat.write_gate(), Some(crate::session::Gate::NoAccount)));
    cx.simulate_click("chat-sidebar-new-channel");
    cx.run_until_parked();
    assert!(cx.has_text("Create an account to create a channel"));

    props.send(session());
    cx.run_until_parked();

    assert!(!cx.has_text("Create an account to create a channel"));
    view.read(|chat| assert_eq!(chat.my_account(), Some(7)));
}

#[test]
fn the_write_gate_follows_the_key_the_host_hands_never_the_signer() {
    use crate::session::Gate;
    use view::methods::KeyState;
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    let props = cx.host().stream::<HostSession>();
    let key = cx.host().stream::<view::methods::WatchKey>();
    let view = cx.open::<Chat>();
    props.send(Session {
        signer: "0102".into(),
        account: None,
        ..session()
    });
    cx.host().stream::<HostVisible>().send(true);
    cx.run_until_parked();
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    view.read(|chat| assert_eq!(chat.write_gate(), Some(Gate::Opening)));
    let locked = crate::words::gate(Gate::Locked, "");
    assert!(
        !cx.has_text(&locked),
        "a notice before the key said anything"
    );
    let cases = [
        (KeyState::Opening, Gate::Opening),
        (KeyState::Locked, Gate::Locked),
        (KeyState::Password, Gate::Locked),
        (KeyState::Closed, Gate::Locked),
        (KeyState::Failed("no keychain".into()), Gate::Failed),
        (KeyState::Absent, Gate::NoAccount),
        (KeyState::Open("0102".into()), Gate::NoAccount),
    ];
    for (state, gate) in cases {
        key.send(state.clone());
        cx.run_until_parked();
        view.read(|chat| assert_eq!(chat.write_gate(), Some(gate), "{state:?}"));
    }
    key.send(KeyState::Opening);
    cx.run_until_parked();
    assert!(!cx.has_text(&locked), "opening drew the locked notice");
    key.send(KeyState::Failed("no keychain".into()));
    cx.run_until_parked();
    assert!(cx.has_text(&crate::words::gate(Gate::Failed, "no keychain")));
    key.send(KeyState::Locked);
    cx.run_until_parked();
    assert!(cx.has_text(&locked), "the locked notice did not show");
}

#[test]
fn a_reader_with_no_key_seated_is_offered_the_unlock_not_an_account() {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    let props = cx.host().stream::<HostSession>();
    let key = cx.host().stream::<view::methods::WatchKey>();
    let view = cx.open::<Chat>();
    key.send(view::methods::KeyState::Locked);
    props.send(Session {
        signer: String::new(),
        account: None,
        ..session()
    });
    cx.host().stream::<HostVisible>().send(true);
    cx.run_until_parked();
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    view.read(|chat| assert_eq!(chat.write_gate(), Some(crate::session::Gate::Locked)));
    cx.simulate_click("chat-room-unlock");
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<view::methods::HostShow>(),
        [view::methods::Place::Account]
    );
}

fn answer_by_account(cx: &TestAppContext) {
    answer_both(
        &cx.host(),
        rooms_alone(|query| {
            Ok(match query {
                Asked::Talk(conversations::Query::Listening { account: 7, .. }) => Answer::Talk(
                    conversations::Reply::Listening(page(vec![::chat::room("general")])),
                ),
                Asked::Talk(conversations::Query::PostedIn { account: 7, .. }) => Answer::Talk(
                    conversations::Reply::PostedIn(page(vec![::chat::room("general")])),
                ),
                query => chat_reply(query),
            })
        }),
    );
}

fn switch_to_ada(cx: &mut TestAppContext) {
    cx.host().stream::<HostSession>().send(Session {
        signer: "0a0b".into(),
        account: Some(10),
        ..session()
    });
    cx.run_until_parked();
}

#[test]
fn a_key_switched_while_connected_reads_the_new_accounts_rooms_in_place_of_the_old() {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    answer_by_account(&cx);
    let view = cx.open::<Chat>();
    cx.run_until_parked();
    seat(&mut cx);
    view.read(|chat| {
        assert!(chat.listening.contains("general") && chat.posted.contains("general"));
    });

    cx.host().stream::<HostSession>().send(Session {
        signer: "0a0b".into(),
        account: Some(10),
        ..session()
    });
    cx.run_until_parked();
    view.read(|chat| {
        assert!(chat.listening.is_empty(), "{:?}", chat.listening);
        assert!(chat.posted.is_empty(), "{:?}", chat.posted);
    });
    let asked = cx.host().requests::<Ask<::conversations::Conversations>>();
    assert!(
        (asked.iter())
            .any(|query| matches!(query, conversations::Query::Listening { account: 10, .. })),
        "the new account's rooms are asked"
    );
}

#[test]
fn a_key_switched_while_connected_reads_the_open_room_for_the_new_viewer() {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    answer_by_account(&cx);
    cx.open::<Chat>();
    cx.run_until_parked();
    seat(&mut cx);
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    let ada = vec![Principal::Account(10)];
    let read_for_ada = |cx: &TestAppContext| {
        (cx.host()
            .requests::<Ask<::conversations::Conversations>>()
            .iter())
        .any(|query| match query {
            conversations::Query::Roots {
                at:
                    conversations::Address {
                        resource: conversations::Resource { id: channel_id, .. },
                        ..
                    },
                viewer,
                ..
            }
            | conversations::Query::MessagesAroundAt {
                at:
                    conversations::Address {
                        resource: conversations::Resource { id: channel_id, .. },
                        ..
                    },
                viewer,
                ..
            } => channel_id == "general" && *viewer == ada,
            _ => false,
        })
    };
    assert!(!read_for_ada(&cx));
    switch_to_ada(&mut cx);
    assert!(
        read_for_ada(&cx),
        "the room is read again as the new viewer"
    );
}

#[test]
fn the_old_accounts_answers_landing_after_a_switch_are_dropped() {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    answer_by_account(&cx);
    let view = cx.open::<Chat>();
    cx.run_until_parked();
    seat(&mut cx);
    let asked_for_eddy = |cx: &TestAppContext| {
        (cx.host()
            .requests::<Ask<::conversations::Conversations>>()
            .iter())
        .filter(|query| matches!(query, conversations::Query::Listening { account: 7, .. }))
        .count()
    };
    let answered = asked_for_eddy(&cx);
    cx.host().never::<Ask<::chat::Chat>>();
    cx.host().never::<Ask<::conversations::Conversations>>();
    cx.host().stream::<Changes<::chat::Chat>>().send(None);
    cx.run_until_parked();
    assert!(
        asked_for_eddy(&cx) > answered,
        "eddy's rooms are asked again, and held"
    );

    answer_by_account(&cx);
    switch_to_ada(&mut cx);
    view.read(|chat| assert!(chat.listening.is_empty() && chat.posted.is_empty()));
    cx.host().answer_held::<Ask<::chat::Chat>>();
    cx.run_until_parked();
    view.read(|chat| {
        assert!(chat.listening.is_empty(), "{:?}", chat.listening);
        assert!(chat.posted.is_empty(), "{:?}", chat.posted);
    });
}

#[test]
fn a_peers_name_gained_later_replaces_its_numeric_fallback() {
    let known = std::rc::Rc::new(std::cell::Cell::new(false));
    let has_gary = known.clone();
    let mut cx = TestAppContext::new();
    quiet_methods(&mut cx);
    cx.host().handle::<Ask<Identity>>(move |query| match query {
        identity::Query::List { .. } => {
            let mut roster = vec![account(person(7, "eddy"))];
            if has_gary.get() {
                roster.push(account(person(9, "gary")));
            }
            Ok(accounts(roster))
        }
        identity::Query::Narrowed { .. } => Ok(none_narrowed()),
        identity::Query::Device { .. } => Ok(identity::Reply::Device(None)),
        identity::Query::Devices { .. } => Ok(identity::Reply::Devices(page(Vec::new()))),
        query => panic!("unexpected identity query: {query:?}"),
    });
    answer_both(
        &cx.host(),
        rooms_alone(move |query| {
            Ok(match query {
                Asked::Chat(Query::Channels { .. }) => {
                    Answer::Rooms(page(vec![channel("general", "General", 2)]))
                }
                Asked::Talk(conversations::Query::Roots { .. }) => {
                    Answer::Talk(conversations::Reply::Roots(page(vec![
                        row(1, 7, "hello"),
                        row(2, 9, "hi from gary"),
                    ])))
                }
                Asked::Chat(Query::Members { .. }) => {
                    Answer::Chat(Reply::Members(page(Vec::new())))
                }
                Asked::Chat(Query::Seated { channel_ids, .. }) => {
                    Answer::Chat(Reply::Seated(channel_ids))
                }
                Asked::Talk(conversations::Query::PostedIn { .. }) => {
                    Answer::Talk(conversations::Reply::PostedIn(page(Vec::new())))
                }
                Asked::Talk(conversations::Query::Listening { .. }) => {
                    Answer::Talk(conversations::Reply::Listening(page(Vec::new())))
                }
                Asked::Chat(Query::Peer { .. }) => Answer::Chat(Reply::Peer(None)),
                query => ambient(query),
            })
        }),
    );
    cx.host()
        .handle::<Submit<::chat::Chat>>(|_| Ok(view::testing::applied(Vec::new())));

    let live = cx.host().stream::<Changes<Identity>>();
    let view = cx.open::<Chat>();
    seat(&mut cx);
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();

    let offered = |view: &Entity<Chat>| {
        view.read(|chat| {
            chat.mention_choices()
                .iter()
                .any(|choice| choice.label == "gary")
        })
    };
    assert!(
        cx.has_text("account 9"),
        "an unregistered-at-load author falls back to a numeric label"
    );
    assert!(!cx.has_text("gary"));
    assert!(!offered(&view), "not known to the roster yet");

    known.set(true);
    live.send(None);
    cx.run_until_parked();

    assert!(
        cx.has_text("gary"),
        "identity's re-read word reads the roster again"
    );
    assert!(!cx.has_text("account 9"));
    assert!(offered(&view), "the re-read roster offers the peer too");
}

#[test]
fn the_roster_is_read_past_its_first_page() {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    cx.host().handle::<Ask<Identity>>(|query| match query {
        identity::Query::List { page } => {
            let start = page.after.map_or(1, |after| after[0] as u64 * 256 + 1);
            let end = (start + 255).min(600);
            let next = (end < 600).then(|| vec![(end / 256) as u8]);
            Ok(identity::Reply::Accounts(identity::PageResponse {
                height: 1,
                items: (start..=end)
                    .map(|number| account(person(number, &format!("user{number}"))))
                    .collect(),
                next,
            }))
        }
        identity::Query::Narrowed { .. } => Ok(none_narrowed()),
        identity::Query::Device { .. } => Ok(identity::Reply::Device(None)),
        identity::Query::Devices { .. } => Ok(identity::Reply::Devices(page(Vec::new()))),
        query => panic!("unexpected identity query: {query:?}"),
    });
    answer_both(
        &cx.host(),
        rooms_alone(|query| {
            Ok(match query {
                Asked::Chat(Query::Channels { .. }) => Answer::Rooms(page(Vec::new())),
                Asked::Talk(conversations::Query::PostedIn { .. }) => {
                    Answer::Talk(conversations::Reply::PostedIn(page(Vec::new())))
                }
                Asked::Talk(conversations::Query::Listening { .. }) => {
                    Answer::Talk(conversations::Reply::Listening(page(Vec::new())))
                }
                Asked::Chat(Query::Peer { .. }) => Answer::Chat(Reply::Peer(None)),
                query => ambient(query),
            })
        }),
    );
    let view = cx.open::<Chat>();
    seat(&mut cx);
    view.read(|chat| {
        let names = chat.names.ready().expect("the roster landed");
        assert_eq!(names.people().count(), 600);
        assert_eq!(names.name(&Principal::Account(600)), Some("user600"));
    });
}

#[test]
fn a_roster_that_would_not_read_says_so_where_names_show_and_reads_again_on_the_next_block() {
    for touch in [false, true] {
        let design = if touch { "phone" } else { "desktop" };
        let mut cx = TestAppContext::new();
        configure(&mut cx);
        let refused = std::rc::Rc::new(std::cell::Cell::new(true));
        let refusing = refused.clone();
        cx.host().handle::<Ask<Identity>>(move |query| match query {
            identity::Query::List { .. } if refusing.get() => {
                Err(view::host::Error::new("refused", "the node is busy"))
            }
            identity::Query::List { .. } => Ok(accounts(roster())),
            identity::Query::Narrowed { .. } => Ok(none_narrowed()),
            identity::Query::Device { .. } => Ok(identity::Reply::Device(None)),
            identity::Query::Devices { .. } => Ok(identity::Reply::Devices(page(Vec::new()))),
            query => panic!("unexpected identity query: {query:?}"),
        });
        let changes_talk = cx
            .host()
            .stream::<Changes<::conversations::Conversations>>();
        cx.open::<Chat>();
        if touch {
            cx.simulate_touch(true);
            cx.simulate_resize(390., 844.);
        }
        cx.run_until_parked();
        seat(&mut cx);
        cx.simulate_click(match touch {
            true => "chat-rooms-channel-general",
            false => "chat-sidebar-channel-general",
        });
        cx.run_until_parked();
        assert!(cx.has_text("account 7"), "{design}: {:?}", cx.texts());
        assert!(
            cx.find("chat-names-unread").is_some(),
            "{design}: names fell back to account numbers and nothing said why"
        );
        refused.set(false);
        changes_talk.send(block(4, posted("general")));
        cx.run_until_parked();
        assert!(
            cx.find("chat-names-unread").is_none(),
            "{design}: the roster read again on the next block"
        );
        assert!(cx.has_text("eddy"), "{design}: {:?}", cx.texts());
    }
}
