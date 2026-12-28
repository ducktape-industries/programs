//! Chat names the room it shows, on screen or not, and follows the host. Only a legacy migration
//! tells a cursor.
use super::*;

#[test]
fn the_room_stays_named_while_the_pane_is_off_screen() {
    use view::methods::{HostShowing, HostVisible};
    let (mut cx, _view) = opened();
    assert_eq!(
        cx.host().requests::<HostShowing>().last().unwrap(),
        "general"
    );
    cx.host().stream::<HostVisible>().send(false);
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<HostShowing>().last().unwrap(),
        "general"
    );
}

#[test]
fn the_host_hears_that_a_room_was_left_whatever_left_it() {
    use view::methods::{HostShowing, HostTitle};
    let (mut cx, view) = opened();
    cx.update(&view, |chat, _, cx| {
        chat.room = None;
        cx.notify();
    });
    cx.run_until_parked();
    let title = cx.host().requests::<HostTitle>().pop();
    let showing = cx.host().requests::<HostShowing>().pop();
    assert_eq!((title.as_deref(), showing.as_deref()), (Some(""), Some("")));
}

#[test]
fn a_pane_names_its_room_without_posting_or_claiming_to_have_read_it() {
    use view::methods::{
        HostBadge, HostShowing, NoticeCount, NoticeCounts, NotifyPost, TellShown, WatchNoticeCounts,
    };
    let (mut cx, view) = opened_with(super::seen::earlier_host);
    assert_eq!(
        cx.host().requests::<HostShowing>().last().unwrap(),
        "general"
    );
    answer_both(&cx.host(), |query| {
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
            Asked::Chat(Query::Members { .. }) => Answer::Chat(Reply::Members(page(Vec::new()))),
            query @ Asked::Talk(conversations::Query::MessagesAroundAt { .. }) => chat_reply(query),
            Asked::Chat(Query::Peer { .. }) => Answer::Chat(Reply::Peer(None)),
            Asked::Chat(Query::Rooms { .. }) => Answer::Rooms(page(vec![
                channel("general", "General", 3),
                channel("dm-7-8", "dm", 2),
            ])),
            query => ambient(query),
        })
    });
    cx.host().stand::<::chat::Chat>().moved();
    cx.run_until_parked();
    assert!(cx.host().requests::<NotifyPost>().is_empty());
    assert!(cx.host().requests::<HostBadge>().is_empty());
    cx.host().stream::<WatchNoticeCounts>().hold(NoticeCounts {
        counts: vec![NoticeCount {
            conversation: "@ducktape-industries/chat/room/dm-7-8".into(),
            unread: 1,
        }],
    });
    home(&mut cx, &view);
    assert!(cx.find("chat-sidebar-dm-8-unread").is_some());
    cx.update(&view, |chat, _, cx| {
        cx.notify();
        chat.choose("dm-7-8".into(), cx)
    });
    cx.run_until_parked();
    assert!(cx.host().requests::<TellShown>().is_empty());
    assert_eq!(
        cx.host().requests::<HostShowing>().last().unwrap(),
        "dm-7-8"
    );
    assert!(cx.host().requests::<NotifyPost>().is_empty());
}

#[test]
fn the_hosts_read_place_is_the_panes_position() {
    use view::methods::{ReadPlace, ReadPlaces, WatchReadPlaces};
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    super::seen::earlier_host(&mut cx);
    let mut position = conversations::ReadPosition::at(1);
    position.timeline = 3;
    position.threads.insert(2, 4);
    cx.host().stream::<WatchReadPlaces>().hold(ReadPlaces {
        places: vec![ReadPlace {
            conversation: "@ducktape-industries/chat/room/general".into(),
            read_to: 3,
            threads: vec![(2, 4)],
            since: 1,
            ..ReadPlace::default()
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
    super::seen::earlier_host(&mut cx);
    let place = |read_to, threads: Vec<(u64, u64)>| ReadPlaces {
        places: vec![ReadPlace {
            conversation: "@ducktape-industries/chat/room/general".into(),
            read_to,
            threads,
            since: 1,
            ..ReadPlace::default()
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
fn the_details_choose_a_rooms_notices() {
    use view::methods::Submit;
    let (mut cx, _view) = opened();
    answer_both(&cx.host(), |query| {
        Ok(match query {
            Asked::Talk(conversations::Query::Notices { .. }) => {
                Answer::Talk(conversations::Reply::Notices(page(vec![(
                    ::chat::room("general"),
                    conversations::Notices::Mentions,
                )])))
            }
            query => chat_reply(query),
        })
    });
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

#[test]
fn a_choice_shows_from_its_press_and_goes_back_only_where_it_was_refused() {
    use conversations::Notices;
    type Sends = view::methods::Submit<::conversations::Conversations>;
    let (mut cx, _view) = opened();
    let kept = Rc::new(std::cell::Cell::new(Notices::Mentions));
    let read = kept.clone();
    answer_both(&cx.host(), move |query| {
        Ok(match query {
            Asked::Talk(conversations::Query::Notices { .. }) => {
                let chosen = vec![(::chat::room("general"), read.get())];
                Answer::Talk(conversations::Reply::Notices(page(chosen)))
            }
            query => chat_reply(query),
        })
    });
    cx.simulate_click("chat-room-details");
    cx.run_until_parked();
    let chosen = |cx: &TestAppContext| {
        let is_on = |slug: &&str| {
            let id = format!("chat-details-notices-{slug}");
            cx.interactivity(&id).aria.toggled == Some(view::Toggled::True)
        };
        let slugs = ["all", "mentions", "off"].into_iter();
        slugs.filter(is_on).collect::<Vec<_>>()
    };
    assert_eq!(chosen(&cx), ["mentions"]);
    cx.host().never::<Sends>();
    cx.simulate_click("chat-details-notices-off");
    cx.run_until_parked();
    assert_eq!(chosen(&cx), ["off"], "on its way");
    cx.host()
        .handle::<Sends>(|_| Err(view::host::Error::new("refused", "Not permitted")));
    cx.host().answer_held::<Sends>();
    cx.run_until_parked();
    assert_eq!(chosen(&cx), ["mentions"], "refused");

    let keeps = kept.clone();
    cx.host().handle::<Sends>(move |_| {
        keeps.set(Notices::Off);
        Ok(view::testing::applied(Vec::new()))
    });
    cx.simulate_click("chat-details-notices-off");
    cx.run_until_parked();
    assert_eq!(chosen(&cx), ["off"], "landed");
    kept.set(Notices::Mentions);
    cx.host().stand::<::conversations::Conversations>().moved();
    cx.run_until_parked();
    assert_eq!(chosen(&cx), ["mentions"], "as another device set it since");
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
        chat::Profile {
            kind: chat::Kind::Program {
                script: None,
                manager: 7,
                category: chat::Category::Computer,
                standing: chat::Standing::Active,
            },
            ..person(13, "validator")
        },
    ];
    knowing(cx, roster.into_iter().map(account));
    answer_both(&cx.host(), move |query| {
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
    });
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
    assert!(cx.find("chat-details-agent-13").is_none(), "a computer");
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
    let opens = cx.interactivity(&pick("agent-8")).aria.has_popup;
    assert_eq!(opens, Some(view::accesskit::HasPopup::Menu));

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
        let general = chat::owned_key("general");
        owned(&cx, general, 7, only.clone(), vec![only]);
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
    super::seen::earlier_host(&mut cx);
    cx.host().never::<StoreGet>();
    let places = cx.host().stream::<WatchReadPlaces>();
    places.unhold();
    answer_both(&cx.host(), |query| {
        Ok(match query {
            Asked::Chat(Query::Rooms { .. }) => {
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
    });
    let view = cx.open::<Chat>();
    seat(&mut cx);
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    assert!(cx.host().requests::<TellShown>().is_empty());
    cx.host().handle::<StoreGet>(|_| Ok(None));
    cx.host().answer_held::<StoreGet>();
    places.hold(ReadPlaces {
        places: vec![ReadPlace {
            conversation: "@ducktape-industries/chat/room/general".into(),
            read_to: 3,
            since: 1,
            ..ReadPlace::default()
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
        cx.notify();
    });
    cx.run_until_parked();
    view.read(|chat| {
        assert!(!chat.unread(&channel("general", "General", 4)));
        assert!(!chat.unread(&channel("general", "General", 5)));
    });
}

#[test]
fn a_room_mark_and_its_number_follow_notices_even_with_a_later_reply() {
    use view::methods::{
        NoticeCount, NoticeCounts, ReadPlace, ReadPlaces, WatchNoticeCounts, WatchReadPlaces,
    };
    let count = |unread| NoticeCounts {
        counts: vec![NoticeCount {
            conversation: "@ducktape-industries/chat/room/general".into(),
            unread,
        }],
    };
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    super::seen::earlier_host(&mut cx);
    let places = cx.host().stream::<WatchReadPlaces>();
    places.hold(ReadPlaces {
        places: vec![ReadPlace {
            conversation: "@ducktape-industries/chat/room/general".into(),
            read_to: 3,
            since: 3,
            ..ReadPlace::default()
        }],
    });
    let counts = cx.host().stream::<WatchNoticeCounts>();
    counts.hold(NoticeCounts::default());
    let view = cx.open::<Chat>();
    seat(&mut cx);
    view.read(|chat| {
        assert!(!chat.unread(&channel("general", "General", 3)));
        assert!(!chat.unread(&channel("general", "General", 4)));
        assert_eq!(chat.unread_count(&channel("general", "General", 4)), None);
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
        assert!(chat.unread(&channel("general", "General", 4)));
    });
    counts.hold(count(0));
    cx.run_until_parked();
    view.read(|chat| {
        assert!(!chat.unread(&channel("general", "General", 3)));
        assert!(!chat.unread(&channel("general", "General", 4)));
        assert_eq!(chat.unread_count(&channel("general", "General", 3)), None);
    });
}

#[test]
fn details_offer_no_notices_to_a_reader_without_an_account() {
    for touch in [false, true] {
        let (mut cx, view, _held) = channel_meta::details(touch, 7);
        let drawn = |cx: &TestAppContext| cx.find("chat-details-notices").is_some();
        assert!(drawn(&cx));
        cx.host().stream::<HostSession>().send(Session {
            account: None,
            ..session()
        });
        cx.run_until_parked();
        assert!(view.read(|chat| chat.details.is_some()));
        assert!(!drawn(&cx) & !cx.has_text(&words::NOTIFICATIONS));
    }
}

#[test]
fn the_details_are_drawn_once_all_that_stands_over_the_rest_is_read() {
    for touch in [false, true] {
        let mut cx = TestAppContext::new();
        configure(&mut cx);
        eddys_agents(&cx);
        cx.host().never::<Ask<Identity>>();
        let view = cx.open::<Chat>();
        if touch {
            cx.simulate_touch(true);
            cx.simulate_resize(390., 640.);
        }
        seat(&mut cx);
        cx.update(&view, |chat, _, cx| chat.choose("general".into(), cx));
        cx.run_until_parked();
        cx.simulate_click(match touch {
            true => "Channel details",
            false => "chat-room-details",
        });
        cx.run_until_parked();
        assert!(
            cx.find("chat-details-reading").is_some(),
            "touch: {touch}, {:?}",
            cx.texts()
        );
        assert!(cx.find("chat-details-notices").is_none(), "touch: {touch}");
        eddys_agents(&cx);
        cx.host().answer_held::<Ask<Identity>>();
        cx.run_until_parked();
        assert!(cx.find("chat-details-reading").is_none(), "touch: {touch}");
        assert!(cx.find("chat-details-notices").is_some(), "touch: {touch}");
        let said = cx.interactivity("chat-details-agent-8-pick");
        let said = said.aria.label.as_deref();
        assert_eq!(said, Some("What reviewer hears: Off"));
    }
}
