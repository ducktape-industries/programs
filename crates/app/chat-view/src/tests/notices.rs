//! The pane's side of notices: it posts none and counts no badge, tells the
//! host where each room was read (`host.shown`) and reads it back
//! (`host.read_places`), and names the room on screen to the host.
use super::*;

#[test]
fn a_pane_posts_nothing_and_takes_a_read_rooms_notices_down() {
    use view::methods::{HostBadge, HostShowing, NotifyPost, TellShown};
    let (mut cx, view) = opened();
    assert_eq!(
        cx.host().requests::<HostShowing>().last().unwrap(),
        "general"
    );
    answer_both(
        &cx.host(),
        rooms_alone(|query| {
            Ok(match query {
                Asked::Talk(conversations::Query::Roots {
                    at:
                        conversations::Address {
                            resource: conversations::Resource { id: channel_id, .. },
                            ..
                        },
                    ..
                }) => Answer::Talk(conversations::Reply::Roots(page(
                    (1..=2)
                        .map(|seq| MsgRow {
                            root_key: ::chat::room(&channel_id).key(),
                            ..row(seq, 8, "a message")
                        })
                        .collect(),
                ))),
                Asked::Chat(Query::Members { .. }) => {
                    Answer::Chat(Reply::Members(page(Vec::new())))
                }
                query @ Asked::Talk(conversations::Query::MessagesAroundAt { .. }) => {
                    chat_reply(query)
                }
                Asked::Chat(Query::Seated { channel_ids, .. }) => {
                    Answer::Chat(Reply::Seated(channel_ids))
                }
                Asked::Chat(Query::Peer { .. }) => Answer::Chat(Reply::Peer(None)),
                query => ambient(query),
            })
        }),
    );
    cx.update(&view, |chat, _, cx| {
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
        chat.channels_landed(
            vec![channel("general", "General", 3), channel("dm-7-8", "dm", 2)],
            cx,
        );
    });
    cx.run_until_parked();
    assert!(cx.host().requests::<NotifyPost>().is_empty());
    assert!(cx.host().requests::<HostBadge>().is_empty());
    home(&mut cx, &view);
    assert!(cx.find("chat-sidebar-dm-8-unread").is_some());
    cx.update(&view, |chat, _, cx| {
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
        chat.choose("dm-7-8".into(), cx)
    });
    cx.run_until_parked();
    let told = cx.host().requests::<TellShown>();
    assert!(
        told.iter()
            .any(|place| place.conversation == "chat/room/dm-7-8"),
        "{told:?}"
    );
    assert_eq!(
        cx.host().requests::<HostShowing>().last().unwrap(),
        "dm-7-8"
    );
    assert!(cx.host().requests::<NotifyPost>().is_empty());
}

#[test]
fn kept_cursors_are_carried_to_the_host_once_and_bring_the_badge_back() {
    use std::collections::BTreeMap;
    use view::methods::{self, StoreGet, StoreSet};
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    cx.host().handle::<StoreGet>(|key| {
        Ok((key == "reads/0102").then(|| {
            methods::encode(&BTreeMap::from([
                ("general".to_owned(), 1u64),
                ("dm-7-8".to_owned(), 0),
                ("gone".to_owned(), 4),
            ]))
        }))
    });
    answer_both(
        &cx.host(),
        rooms_alone(|query| {
            Ok(match query {
                Asked::Chat(Query::Channels { .. }) => Answer::Rooms(page(vec![
                    channel("general", "General", 3),
                    channel("dm-7-8", "dm", 1),
                ])),
                Asked::Talk(conversations::Query::Roots { .. }) => Answer::Talk(
                    conversations::Reply::Roots(page(vec![row(3, 8, "a message")])),
                ),
                Asked::Chat(Query::Members { .. }) => {
                    Answer::Chat(Reply::Members(page(Vec::new())))
                }
                query @ Asked::Talk(conversations::Query::MessagesAroundAt { .. }) => {
                    chat_reply(query)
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
    cx.open::<Chat>();
    seat(&mut cx);
    assert!(cx.find("chat-sidebar-channel-general-unread").is_some());
    assert!(cx.find("chat-sidebar-dm-8-unread").is_some());

    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    let told = cx.host().requests::<view::methods::TellShown>();
    let general = (told.iter())
        .rfind(|place| place.conversation == "chat/room/general")
        .expect("the read is told to the host");
    assert_eq!((general.since, general.read_to), (1, 3));
    let removed = cx.host().requests::<StoreSet>();
    assert!(
        (removed.iter()).any(|(key, value)| key == "reads/0102" && value.is_none()),
        "the older store is carried once and removed"
    );
}

#[test]
fn the_hosts_read_place_is_the_panes_position() {
    use view::methods::{ReadPlace, ReadPlaces, WatchReadPlaces};
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    let mut position = conversations::ReadPosition::at(1);
    position.timeline = 3;
    position.threads.insert(2, 4);
    cx.host().stream::<WatchReadPlaces>().hold(ReadPlaces {
        places: vec![ReadPlace {
            conversation: "chat/room/general".into(),
            read_to: 3,
            threads: vec![(2, 4)],
            since: 1,
        }],
    });
    let view = cx.open::<Chat>();
    seat(&mut cx);
    view.read(|chat| assert_eq!(chat.reads.places.positions["general"], position));
}

#[test]
fn a_read_another_pane_told_the_host_joins_this_panes_position() {
    use view::methods::{ReadPlace, ReadPlaces, WatchReadPlaces};
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    let place = |read_to, threads: Vec<(u64, u64)>| ReadPlaces {
        places: vec![ReadPlace {
            conversation: "chat/room/general".into(),
            read_to,
            threads,
            since: 1,
        }],
    };
    let places = cx.host().stream::<WatchReadPlaces>();
    places.hold(place(1, vec![(1, 2)]));
    let view = cx.open::<Chat>();
    seat(&mut cx);
    places.hold(place(3, vec![(2, 4)]));
    cx.run_until_parked();
    let mut joined = conversations::ReadPosition::at(1);
    joined.timeline = 3;
    joined.threads.insert(1, 2);
    joined.threads.insert(2, 4);
    view.read(|chat| assert_eq!(chat.reads.places.positions["general"], joined));
}

#[test]
fn a_refused_store_read_does_not_overwrite_kept_positions() {
    use view::host::malformed;
    use view::methods::{StoreGet, StoreSet};
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    cx.host().handle::<StoreGet>(|key| match key.as_str() {
        "reads/0102" => Err(malformed("the store is unavailable".into())),
        _ => Ok(None),
    });
    answer_both(
        &cx.host(),
        rooms_alone(|query| {
            Ok(match query {
                Asked::Chat(Query::Channels { .. }) => {
                    Answer::Rooms(page(vec![channel("general", "General", 3)]))
                }
                Asked::Talk(conversations::Query::Roots { .. }) => {
                    Answer::Talk(conversations::Reply::Roots(page(Vec::new())))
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
    cx.open::<Chat>();
    seat(&mut cx);
    let asked = cx.host().requests::<StoreGet>();
    assert_eq!(
        asked.iter().filter(|key| *key == "reads/0102").count(),
        1,
        "{asked:?}"
    );
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    assert!(
        !cx.host()
            .requests::<StoreSet>()
            .iter()
            .any(|(key, _)| { key == "reads/0102" || key == "read-places/0102" })
    );
}

#[test]
fn carried_reads_read_away_the_old_notifiers_rows_once() {
    use view::methods::{NotifySeenAll, StoreGet};
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    let kept = std::collections::BTreeMap::from([("general".to_string(), 2u64)]);
    let kept = borsh::to_vec(&kept).unwrap();
    cx.host().handle::<StoreGet>(move |key| match key.as_str() {
        "reads/0102" => Ok(Some(kept.clone())),
        _ => Ok(None),
    });
    answer_both(
        &cx.host(),
        rooms_alone(|query| {
            Ok(match query {
                Asked::Chat(Query::Channels { .. }) => {
                    Answer::Rooms(page(vec![channel("general", "General", 3)]))
                }
                Asked::Talk(conversations::Query::Roots { .. }) => {
                    Answer::Talk(conversations::Reply::Roots(page(Vec::new())))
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
    cx.open::<Chat>();
    seat(&mut cx);
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<NotifySeenAll>().len(), 1);
}

#[test]
fn the_details_choose_a_rooms_notices() {
    use view::methods::Submit;
    let (mut cx, _view) = opened();
    answer_both(
        &cx.host(),
        rooms_alone(|query| {
            Ok(match query {
                Asked::Talk(conversations::Query::Notices { .. }) => {
                    Answer::Talk(conversations::Reply::Notices(page(vec![(
                        ::chat::room("general"),
                        conversations::Notices::Mentions,
                    )])))
                }
                query => chat_reply(query),
            })
        }),
    );
    cx.simulate_click("chat-room-details");
    cx.run_until_parked();
    let group = cx.interactivity("chat-details-notices").role;
    assert_eq!(group, Some(view::Role::RadioGroup));
    let checked = |cx: &TestAppContext, slug| {
        let id = format!("chat-details-notices-{slug}");
        cx.interactivity(&id).aria.toggled
    };
    assert_eq!(checked(&cx, "mentions"), Some(view::Toggled::True));
    assert_eq!(checked(&cx, "all"), Some(view::Toggled::False));
    assert!(cx.has_text("Every new message, in every thread too"));

    let sent = |cx: &TestAppContext| {
        cx.host()
            .requests::<Submit<::conversations::Conversations>>()
    };
    let before = sent(&cx).len();
    cx.simulate_focus("chat-details-notices");
    cx.simulate_key_down("chat-details-notices", "down");
    cx.run_until_parked();
    assert_eq!(sent(&cx).len(), before, "a step is no write");
    let off = cx.interactivity("chat-details-notices-off");
    assert!(off.aria.active_descendant);
    assert_eq!(off.aria.toggled, Some(view::Toggled::False));
    cx.simulate_key_down("chat-details-notices", "enter");
    cx.run_until_parked();
    assert_eq!(
        sent(&cx).last(),
        Some(&conversations::Op::SetNotices {
            resource: chat::room("general"),
            notices: Some(conversations::Notices::Off),
        })
    );

    cx.simulate_click("chat-details-notices-all");
    cx.simulate_click("chat-details-notices-off");
    cx.run_until_parked();
    let sent = sent(&cx);
    assert_eq!(
        sent[sent.len() - 2..],
        [
            conversations::Op::Listen {
                resource: chat::room("general"),
                listening: true,
            },
            conversations::Op::SetNotices {
                resource: chat::room("general"),
                notices: Some(conversations::Notices::Off),
            },
        ]
    );
}

fn eddys_agents(cx: &TestAppContext) {
    let agent = |number, name: &str, standing| chat::Profile {
        kind: chat::Kind::Program {
            script: None,
            manager: 7,
            category: chat::Category::Agent,
            standing,
        },
        ..person(number, name)
    };
    let roster = vec![
        person(7, "eddy"),
        agent(8, "reviewer", chat::Standing::Active),
        agent(11, "scout", chat::Standing::Active),
        agent(12, "retired", chat::Standing::Revoked),
    ];
    knowing(cx, roster.into_iter().map(account));
    answer_both(
        &cx.host(),
        rooms_alone(move |query| {
            Ok(match query {
                Asked::Talk(conversations::Query::ChosenBy {
                    resource: conversations::Resource { id: channel_id, .. },
                    accounts,
                }) => {
                    assert_eq!(channel_id, "general");
                    assert_eq!(accounts, [8, 11], "the agents that act, in one read");
                    Answer::Talk(conversations::Reply::ChosenBy(
                        accounts
                            .into_iter()
                            .map(|account| conversations::AccountChoice {
                                account,
                                listening: false,
                                notices: (account == 8).then_some(conversations::Notices::Off),
                            })
                            .collect(),
                    ))
                }
                query => chat_reply(query),
            })
        }),
    );
    cx.host().handle::<Ask<access::Access>>(|query| {
        Ok(match query {
            access::Query::List { .. } => access::Reply::List(None),
            query => panic!("unexpected access query: {query:?}"),
        })
    });
}

#[test]
fn the_details_choose_what_the_readers_agents_hear() {
    use view::methods::Submit;
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    eddys_agents(&cx);
    let view = cx.open::<Chat>();
    seat(&mut cx);
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    cx.simulate_click("chat-room-details");
    cx.run_until_parked();
    assert!(
        cx.find("chat-details-agent-12").is_none(),
        "a revoked agent"
    );
    let pick = |whose: &str| format!("chat-details-{whose}-pick");
    let said = |cx: &TestAppContext, whose: &str| cx.interactivity(&pick(whose)).aria.label.clone();
    assert_eq!(
        said(&cx, "agent-8").as_deref(),
        Some("What reviewer hears: Off")
    );
    assert_eq!(
        said(&cx, "agent-11").as_deref(),
        Some("What scout hears: Mentions")
    );
    assert_eq!(
        said(&cx, "agents-all").as_deref(),
        Some("What your agents hear: Mixed")
    );

    let sent = |cx: &TestAppContext| {
        cx.host()
            .requests::<Submit<::conversations::Conversations>>()
    };
    let before = sent(&cx).len();
    cx.simulate_click(&pick("agents-all"));
    cx.run_until_parked();
    assert!(
        cx.find("chat-notices-menu").is_none(),
        "it waits for its button's place"
    );
    cx.simulate_bounds("chat-notices-menu-anchor", (700., 400.), (140., 32.));
    cx.run_until_parked();
    assert!(cx.find("chat-notices-menu").is_some());
    cx.simulate_click("chat-notices-menu/mentions");
    cx.run_until_parked();
    assert!(cx.find("chat-notices-menu").is_none(), "a pick closes it");
    cx.simulate_click(&pick("agent-11"));
    cx.run_until_parked();
    cx.simulate_bounds("chat-notices-menu-anchor", (700., 480.), (140., 32.));
    cx.run_until_parked();
    cx.simulate_click("chat-notices-menu/all");
    cx.run_until_parked();
    let general = || "general".to_owned();
    assert_eq!(
        sent(&cx)[before..],
        [
            conversations::Op::ChooseForMany {
                accounts: vec![8, 11],
                resource: chat::room(&general()),
                listening: false,
                notices: Some(conversations::Notices::Mentions),
            },
            conversations::Op::ChooseForMany {
                accounts: vec![11],
                resource: chat::room(&general()),
                listening: true,
                notices: None,
            },
        ]
    );

    cx.update(&view, |chat, _, cx| {
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
        chat.choose("dm-7-8".into(), cx)
    });
    cx.run_until_parked();
    if cx.find("chat-details-notices").is_none() {
        cx.simulate_click("chat-room-details");
        cx.run_until_parked();
    }
    assert!(cx.find("chat-details-notices").is_some());
    assert!(cx.find(&pick("agent-8")).is_none(), "a direct room");
}

#[test]
fn export_details_screens() {
    let Some(out) = ::view::testing::screens("CHAT_SCREEN_EXPORT", "chat/fixtures") else {
        return;
    };
    let mut manifest = Vec::new();
    for (touch, (width, height)) in [(false, (1000, 900)), (true, (390, 1400))] {
        let mut cx = TestAppContext::new();
        configure(&mut cx);
        eddys_agents(&cx);
        let only = a_policy(4, 7, ownership::ONLY_ME, ownership::Writers::Owner);
        let general = chat::tables::CHANNELS.key(&"general".to_owned());
        owned(&cx, general, 7, only.clone(), vec![only]);
        cx.host().handle::<HostId>(|kind| Ok(format!("{kind}-1")));
        cx.open::<Chat>();
        cx.simulate_touch(touch);
        cx.simulate_resize(width as f32, height as f32);
        cx.run_until_parked();
        seat(&mut cx);
        let (device, room, details) = match touch {
            true => ("phone", "chat-rooms-channel-general", "Channel details"),
            false => (
                "desktop",
                "chat-sidebar-channel-general",
                "chat-room-details",
            ),
        };
        cx.simulate_click(room);
        cx.run_until_parked();
        cx.simulate_click(details);
        cx.run_until_parked();
        for state in ["list", "choosing"] {
            if state == "choosing" {
                cx.simulate_click("chat-details-agents-all-pick");
                cx.run_until_parked();
                if !touch {
                    cx.simulate_bounds("chat-notices-menu-anchor", (790., 422.), (148., 28.));
                    cx.run_until_parked();
                }
            }
            let name = format!("details-{device}-{state}");
            let frame = serde_json::to_vec(&cx.whole_frame()).unwrap();
            std::fs::write(out.join(format!("{name}.json")), frame).unwrap();
            let size = serde_json::json!({ "name": name, "width": width, "height": height });
            manifest.push(size);
        }
    }
    let listed = serde_json::to_vec_pretty(&manifest).unwrap();
    std::fs::write(out.join("details-manifest.json"), listed).unwrap();
}

#[test]
fn opening_before_kept_reads_land_preserves_the_unopened_thread() {
    use view::methods::{ReadPlace, ReadPlaces, StoreGet, TellShown, WatchReadPlaces};
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    cx.host().never::<StoreGet>();
    let places = cx.host().stream::<WatchReadPlaces>();
    places.unhold();
    answer_both(
        &cx.host(),
        rooms_alone(|query| {
            Ok(match query {
                Asked::Chat(Query::Channels { .. }) => {
                    Answer::Rooms(page(vec![channel("general", "General", 4)]))
                }
                Asked::Talk(conversations::Query::Roots { .. }) => {
                    let mut root = row(3, 7, "a topic");
                    root.reply_count = 1;
                    root.last_reply_seq = Some(4);
                    Answer::Talk(conversations::Reply::Roots(page(vec![root])))
                }
                query => chat_reply(query),
            })
        }),
    );
    let view = cx.open::<Chat>();
    seat(&mut cx);
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    assert!(cx.host().requests::<TellShown>().is_empty());
    cx.host().handle::<StoreGet>(|_| Ok(None));
    cx.host().answer_held::<StoreGet>();
    places.hold(ReadPlaces {
        places: vec![ReadPlace {
            conversation: "chat/room/general".into(),
            read_to: 1,
            threads: Vec::new(),
            since: 1,
        }],
    });
    cx.run_until_parked();
    view.read(|chat| {
        let position = &chat.reads.places.positions["general"];
        assert_eq!(position.since, 1);
        assert_eq!(position.timeline, 3);
        assert_eq!(position.cursor(Some(3)), 1);
        assert!(!chat.unread(&channel("general", "General", 4)));
    });
    cx.update(&view, |chat, _, cx| {
        chat.close_room();
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    view.read(|chat| {
        assert!(!chat.unread(&channel("general", "General", 4)));
        assert!(chat.unread(&channel("general", "General", 5)));
    });
}

#[test]
fn a_rooms_mark_compares_ids_and_its_number_is_the_hosts_unread_notices() {
    use view::methods::{
        NoticeCount, NoticeCounts, ReadPlace, ReadPlaces, WatchNoticeCounts, WatchReadPlaces,
    };
    let count = |unread| NoticeCounts {
        counts: vec![NoticeCount {
            conversation: "chat/room/general".into(),
            unread,
        }],
    };
    let mine = |head| ChannelInfo {
        head_mine: true,
        ..channel("general", "General", head)
    };
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    let places = cx.host().stream::<WatchReadPlaces>();
    places.hold(ReadPlaces {
        places: vec![ReadPlace {
            conversation: "chat/room/general".into(),
            read_to: 3,
            threads: Vec::new(),
            since: 3,
        }],
    });
    let counts = cx.host().stream::<WatchNoticeCounts>();
    counts.hold(NoticeCounts::default());
    let view = cx.open::<Chat>();
    seat(&mut cx);
    view.read(|chat| {
        assert!(!chat.unread(&channel("general", "General", 3)));
        assert!(chat.unread(&channel("general", "General", 4)));
        assert_eq!(chat.unread_count(&channel("general", "General", 4)), None);
        assert!(!chat.unread(&mine(4)), "the reader wrote the newest");
    });
    counts.hold(count(2));
    cx.run_until_parked();
    view.read(|chat| {
        assert!(chat.unread(&channel("general", "General", 3)));
        assert_eq!(
            chat.unread_count(&channel("general", "General", 3))
                .as_deref(),
            Some("2")
        );
        assert!(
            chat.unread(&mine(4)),
            "a notice outranks the reader's own newest"
        );
    });
    counts.hold(count(0));
    cx.run_until_parked();
    view.read(|chat| {
        assert!(!chat.unread(&channel("general", "General", 3)));
        assert_eq!(chat.unread_count(&channel("general", "General", 3)), None);
    });
}

#[test]
fn a_direct_room_in_view_reads_its_roots_replies_and_a_room_does_not() {
    use view::methods::TellShown;
    let (mut cx, view) = opened();
    answer_both(
        &cx.host(),
        rooms_alone(|query| {
            Ok(match query {
                Asked::Talk(conversations::Query::Roots {
                    at:
                        conversations::Address {
                            resource: conversations::Resource { id: channel_id, .. },
                            ..
                        },
                    ..
                }) => Answer::Talk(conversations::Reply::Roots(page(
                    (1..=2)
                        .map(|seq| MsgRow {
                            root_key: ::chat::room(&channel_id).key(),
                            reply_count: u64::from(seq == 2),
                            last_reply_seq: (seq == 2).then_some(5),
                            ..row(seq, 8, "a message")
                        })
                        .collect(),
                ))),
                Asked::Chat(Query::Members { .. }) => {
                    Answer::Chat(Reply::Members(page(Vec::new())))
                }
                query @ Asked::Talk(conversations::Query::MessagesAroundAt { .. }) => {
                    chat_reply(query)
                }
                Asked::Chat(Query::Seated { channel_ids, .. }) => {
                    Answer::Chat(Reply::Seated(channel_ids))
                }
                Asked::Chat(Query::Peer { .. }) => Answer::Chat(Reply::Peer(None)),
                query => ambient(query),
            })
        }),
    );
    cx.update(&view, |chat, _, cx| {
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
        chat.channels_landed(
            vec![channel("general", "General", 2), channel("dm-7-8", "dm", 2)],
            cx,
        );
    });
    cx.run_until_parked();
    for room in ["general", "dm-7-8"] {
        cx.update(&view, |chat, _, cx| {
            chat.settle(crate::settle::Moved::ALL, cx);
            cx.notify();
            chat.choose(room.into(), cx)
        });
        cx.run_until_parked();
    }
    let told = cx.host().requests::<TellShown>();
    let in_room = |conversation: &str| {
        (told.iter())
            .filter(|place| place.conversation == conversation)
            .collect::<Vec<_>>()
    };
    assert!(
        in_room("chat/room/general")
            .iter()
            .all(|place| place.threads.is_empty()),
        "a room's folded thread stays unread: {told:?}"
    );
    let direct = in_room("chat/room/dm-7-8");
    let last = direct.last().expect("the direct room's read is told");
    assert_eq!(last.threads, vec![(2, 5)], "{told:?}");
}
