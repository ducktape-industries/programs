//! Exact message landing and its visible focus through the host route.
use super::*;

fn boot(touch: bool) -> (TestAppContext, Entity<Chat>) {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    threaded(&cx, 300, |seq| (11..=200).contains(&seq).then_some(10));
    let view = cx.open::<Chat>();
    cx.simulate_touch(touch);
    if touch {
        cx.simulate_resize(390., 844.);
    } else {
        cx.simulate_resize(1280., 800.);
    }
    seat(&mut cx);
    (cx, view)
}

fn route(cx: &mut TestAppContext, seq: u64) {
    cx.host()
        .stream::<view::methods::HostRoute>()
        .send(format!("general/{seq}"));
    cx.run_until_parked();
}

fn background(cx: &TestAppContext, touch: bool, seq: u64) -> Option<view::Hsla> {
    let id = match touch {
        true => format!("chat-message-m{seq}-row"),
        false => format!("chat-message-m{seq}-card"),
    };
    let Some(wire::Node::Container(node)) = cx.find(&id) else {
        return None;
    };
    cx.styles()[node.style]
        .background
        .as_ref()
        .and_then(|fill| fill.color())
        .and_then(|color| color.as_solid())
}

fn focused(cx: &TestAppContext, touch: bool, seq: u64) {
    assert_eq!(
        background(cx, touch, seq),
        Some(view::Theme::light().accent_soft),
        "exact target {seq} must be visibly focused"
    );
    let Some(wire::Node::Container(row)) = cx.find(&format!("chat-message-m{seq}-row")) else {
        panic!("linked message row must exist");
    };
    assert_eq!(
        row.interactivity
            .as_ref()
            .unwrap()
            .aria
            .description
            .as_deref(),
        Some("Linked message")
    );
}

#[test]
fn root_links_focus_the_exact_row_in_both_shells_and_replace_stale_threads() {
    for touch in [false, true] {
        let (mut cx, view) = boot(touch);
        route(&mut cx, 150);
        route(&mut cx, 250);
        assert!(view.read(|chat| chat.room.as_ref().unwrap().threads.is_empty()));
        focused(&cx, touch, 250);
        route(&mut cx, 300);
        focused(&cx, touch, 300);
        route(&mut cx, 250);
        focused(&cx, touch, 250);
    }
}

#[test]
fn a_link_to_a_message_with_replies_opens_its_thread_and_one_without_closes_it() {
    for touch in [false, true] {
        let mut cx = TestAppContext::new();
        configure(&mut cx);
        threaded_counting_replies(&cx, 300, |seq| (11..=200).contains(&seq).then_some(10));
        let view = cx.open::<Chat>();
        cx.simulate_touch(touch);
        match touch {
            true => cx.simulate_resize(390., 844.),
            false => cx.simulate_resize(1280., 800.),
        }
        seat(&mut cx);
        let open = |view: &Entity<Chat>| {
            view.read(|chat| {
                let room = chat.room.as_ref().unwrap();
                room.threads.keys().copied().collect::<Vec<u64>>()
            })
        };
        route(&mut cx, 10);
        assert_eq!(open(&view), [10]);
        route(&mut cx, 250);
        assert_eq!(open(&view), Vec::<u64>::new());
    }
}

#[test]
fn a_link_to_a_message_the_room_shown_holds_lands_there_without_reading_the_room_again() {
    for touch in [false, true] {
        let mut cx = TestAppContext::new();
        configure(&mut cx);
        threaded_counting_replies(&cx, 300, |seq| (11..=200).contains(&seq).then_some(10));
        let view = cx.open::<Chat>();
        cx.simulate_touch(touch);
        match touch {
            true => cx.simulate_resize(390., 844.),
            false => cx.simulate_resize(1280., 800.),
        }
        seat(&mut cx);
        let reads = |cx: &TestAppContext| {
            let asked = cx
                .host()
                .requests::<view::methods::Query<::conversations::Conversations>>();
            (asked.iter())
                .filter(|query| {
                    matches!(
                        query,
                        conversations::Query::MessagesAroundAt { .. }
                            | conversations::Query::Roots { .. }
                    )
                })
                .count()
        };
        let open = |view: &Entity<Chat>| {
            view.read(|chat| {
                let room = chat.room.as_ref().unwrap();
                room.threads.keys().copied().collect::<Vec<u64>>()
            })
        };
        route(&mut cx, 10);
        assert_eq!(open(&view), [10]);
        let read = reads(&cx);
        route(&mut cx, 9);
        assert_eq!(open(&view), Vec::<u64>::new());
        focused(&cx, touch, 9);
        route(&mut cx, 10);
        assert_eq!(open(&view), [10]);
        assert_eq!(reads(&cx), read, "the room shown is not read again");
        view.read(|chat| {
            let room = chat.room.as_ref().unwrap();
            assert!(room.messages.ready().is_some());
            assert_eq!(
                (room.landed, room.target),
                (true, 10),
                "the room records where it landed"
            );
        });
    }
}

#[test]
fn reply_links_focus_the_reply_even_when_its_root_is_outside_the_window() {
    for touch in [false, true] {
        let (mut cx, view) = boot(touch);
        route(&mut cx, 150);
        assert_eq!(
            view.read(|chat| chat
                .room
                .as_ref()
                .unwrap()
                .threads
                .keys()
                .next()
                .copied()
                .unwrap()),
            10
        );
        focused(&cx, touch, 150);
        cx.host()
            .stream::<Changes<::conversations::Conversations>>()
            .send(block(4, posted("general")));
        cx.run_until_parked();
        focused(&cx, touch, 150);
        route(&mut cx, 160);
        focused(&cx, touch, 160);
    }
}

#[test]
fn a_same_room_link_leaves_the_tag_filter_and_old_actions() {
    for touch in [false, true] {
        let (mut cx, view) = boot(touch);
        route(&mut cx, 250);
        answer_both(
            &cx.host(),
            rooms_alone(|query| {
                Ok(match query {
                    Asked::Talk(conversations::Query::TagSearch { .. }) => Answer::Talk(
                        conversations::Reply::TagHits(page(vec![row(300, 7, "filtered")])),
                    ),
                    query => chat_reply(query),
                })
            }),
        );
        cx.update(&view, |chat, _, cx| {
            chat.pick_filter(Some("tag".into()), cx);
            chat.show_menu(Pane::Timeline, 300, 0, Mode::More);
            cx.notify();
        });
        cx.run_until_parked();
        route(&mut cx, 250);
        view.read(|chat| {
            assert!(chat.filtered().is_none());
            assert!(chat.menu.is_none());
        });
        focused(&cx, touch, 250);
    }
}

#[test]
fn a_missing_target_never_selects_a_neighbour_and_a_refusal_stays_a_refusal() {
    for touch in [false, true] {
        let (mut cx, view) = boot(touch);
        answer_both(
            &cx.host(),
            rooms_alone(|query| match query {
                Asked::Talk(conversations::Query::MessagesAroundAt { seq: 250, .. }) => {
                    Ok(Answer::Talk(conversations::Reply::Messages(vec![
                        row(249, 7, "before"),
                        row(251, 7, "after"),
                    ])))
                }
                Asked::Talk(conversations::Query::MessagesAroundAt { .. }) => {
                    Err(wire::Error::new("refused", "private room"))
                }
                query => Ok(chat_reply(query)),
            }),
        );
        route(&mut cx, 250);
        view.read(|chat| assert!(chat.room.as_ref().unwrap().messages.failed().is_some()));
        assert!(background(&cx, touch, 251).is_none());
        route(&mut cx, 260);
        view.read(|chat| assert!(chat.room.as_ref().unwrap().messages.failed().is_some()));
    }
}

#[test]
fn an_unavailable_or_refused_reply_can_retry_the_same_target() {
    for touch in [false, true] {
        for refused in [false, true] {
            let (mut cx, view) = boot(touch);
            answer_both(
                &cx.host(),
                rooms_alone(move |query| match query {
                    Asked::Talk(conversations::Query::MessagesAroundAt { seq: 150, .. }) => {
                        Ok(Answer::Talk(conversations::Reply::Messages(vec![MsgRow {
                            thread: Some(10),
                            ..row(150, 7, "linked reply")
                        }])))
                    }
                    Asked::Talk(conversations::Query::MessagesAroundAt { seq: 10, .. }) => Ok(
                        Answer::Talk(conversations::Reply::Messages(vec![row(10, 7, "root")])),
                    ),
                    Asked::Talk(conversations::Query::Thread { .. }) if refused => {
                        Err(wire::Error::new("refused", "private thread"))
                    }
                    Asked::Talk(conversations::Query::Thread { .. }) => {
                        Ok(Answer::Talk(conversations::Reply::Thread {
                            root: Some(row(10, 7, "root")),
                            replies: page(vec![MsgRow {
                                thread: Some(10),
                                ..row(151, 7, "neighbour")
                            }]),
                        }))
                    }
                    query => Ok(chat_reply(query)),
                }),
            );
            route(&mut cx, 150);
            view.read(|chat| {
                let thread = chat.room.as_ref().unwrap().threads.values().next().unwrap();
                assert!(thread.replies.failed().is_some());
                assert_eq!(thread.target, 150);
            });
            assert!(background(&cx, touch, 151).is_none());
            threaded(&cx, 300, |seq| (11..=200).contains(&seq).then_some(10));
            if touch {
                cx.simulate_click("chat-messages-retry");
            } else {
                cx.host()
                    .stream::<Changes<::conversations::Conversations>>()
                    .send(block(4, posted("general")));
            }
            cx.run_until_parked();
            focused(&cx, touch, 150);
        }
    }
}

#[test]
fn retrying_an_unreadable_root_window_keeps_the_original_linked_reply() {
    for touch in [false, true] {
        for refused in [false, true] {
            let (mut cx, view) = boot(touch);
            answer_both(
                &cx.host(),
                rooms_alone(move |query| match query {
                    Asked::Talk(conversations::Query::MessagesAroundAt { seq: 150, .. }) => {
                        Ok(Answer::Talk(conversations::Reply::Messages(vec![MsgRow {
                            thread: Some(10),
                            ..row(150, 7, "linked reply")
                        }])))
                    }
                    Asked::Talk(conversations::Query::MessagesAroundAt { seq: 10, .. })
                        if refused =>
                    {
                        Err(wire::Error::new("refused", "private root"))
                    }
                    Asked::Talk(conversations::Query::MessagesAroundAt { seq: 10, .. }) => Ok(
                        Answer::Talk(conversations::Reply::Messages(vec![row(9, 7, "neighbour")])),
                    ),
                    Asked::Talk(conversations::Query::Thread { .. }) => {
                        Ok(Answer::Talk(conversations::Reply::Thread {
                            root: Some(row(10, 7, "root")),
                            replies: page(vec![MsgRow {
                                thread: Some(10),
                                ..row(150, 7, "linked reply")
                            }]),
                        }))
                    }
                    query => Ok(chat_reply(query)),
                }),
            );
            route(&mut cx, 150);
            view.read(|chat| {
                let room = chat.room.as_ref().unwrap();
                assert!(room.messages.failed().is_some());
                assert_eq!(room.threads.values().next().unwrap().target, 150);
            });
            threaded(&cx, 300, |seq| (11..=200).contains(&seq).then_some(10));
            cx.host()
                .stream::<Changes<::conversations::Conversations>>()
                .send(block(4, posted("general")));
            cx.run_until_parked();
            view.read(|chat| {
                let room = chat.room.as_ref().unwrap();
                assert!(room.messages.ready().is_some());
                assert_eq!(room.threads.values().next().unwrap().root, 10);
                assert_eq!(room.focused, Some((Pane::Thread(10), 150)));
            });
            focused(&cx, touch, 150);
        }
    }
}

#[test]
fn export_deeplink_screens() {
    let Some(out) = ::view::testing::screens("CHAT_SCREEN_EXPORT", "chat/fixtures") else {
        return;
    };
    let mut listed = Vec::new();
    for touch in [false, true] {
        for theme in [view::Theme::light(), view::Theme::dark()] {
            let (mut cx, _) = boot(touch);
            cx.set_global(theme);
            answer_both(
                &cx.host(),
                rooms_alone(|query| {
                    Ok(match query {
                        Asked::Talk(conversations::Query::MessagesAroundAt {
                            seq: 150, ..
                        }) => Answer::Talk(conversations::Reply::Messages(vec![MsgRow {
                            thread: Some(10),
                            ..row(150, 7, "This is the linked message.")
                        }])),
                        Asked::Talk(conversations::Query::MessagesAroundAt { seq: 10, .. }) => {
                            Answer::Talk(conversations::Reply::Messages(vec![row(
                                10,
                                7,
                                "The thread root.",
                            )]))
                        }
                        Asked::Talk(conversations::Query::Thread { .. }) => {
                            Answer::Talk(conversations::Reply::Thread {
                                root: Some(row(10, 7, "The thread root.")),
                                replies: page(vec![MsgRow {
                                    thread: Some(10),
                                    ..row(150, 7, "This is the linked message.")
                                }]),
                            })
                        }
                        query => chat_reply(query),
                    })
                }),
            );
            route(&mut cx, 150);
            assert_eq!(background(&cx, touch, 150), Some(theme.accent_soft));
            let shell = if touch { "phone" } else { "desktop" };
            let mode = if theme == view::Theme::light() {
                "light"
            } else {
                "dark"
            };
            let name = format!("deeplink-{shell}-{mode}");
            std::fs::write(
                out.join(format!("{name}.json")),
                serde_json::to_vec(&cx.whole_frame()).unwrap(),
            )
            .unwrap();
            let (width, height) = cx.viewport();
            listed.push(serde_json::json!({"name": name, "width": width as u32, "height": height as u32, "theme": mode}));
        }
    }
    std::fs::write(
        out.join("deeplink-manifest.json"),
        serde_json::to_vec(&listed).unwrap(),
    )
    .unwrap();
}

fn inline(cx: &mut TestAppContext) {
    let given = view::Given {
        inline: true,
        ..view::Given::default()
    };
    cx.host()
        .stream::<view::methods::FrameGiven>()
        .send(view::methods::Framed {
            given: given.to_bytes(),
            hears: false,
            ..view::methods::Framed::default()
        });
    cx.run_until_parked();
}

fn timeline(view: &Entity<Chat>) -> Vec<u64> {
    view.read(|chat| {
        (chat.shown(crate::Pane::Timeline))
            .map(|row| row.seq)
            .collect()
    })
}

#[test]
fn an_inline_embed_of_a_message_link_shows_that_message_and_its_thread_alone() {
    for touch in [false, true] {
        let mut cx = TestAppContext::new();
        configure(&mut cx);
        threaded_counting_replies(&cx, 300, |seq| (11..=200).contains(&seq).then_some(10));
        let view = cx.open::<Chat>();
        cx.simulate_touch(touch);
        match touch {
            true => cx.simulate_resize(390., 844.),
            false => cx.simulate_resize(1280., 800.),
        }
        seat(&mut cx);
        inline(&mut cx);
        route(&mut cx, 10);
        assert_eq!(timeline(&view), [10], "the linked message alone");
        let below = view.read(|chat| {
            let room = chat.room.as_ref().unwrap();
            room.threads.contains_key(&10) && chat.threads_below()
        });
        assert!(below, "its thread opens under it");
        assert!(
            cx.find("chat-message-m11-row").is_some(),
            "with its replies"
        );
        assert!(
            cx.find("chat-message-m9-row").is_none(),
            "and no other message of the room"
        );
        assert!(cx.find("chat-room-header").is_none(), "no room header");
        assert!(cx.find("chat-room-composer").is_none(), "no composer");
        if !touch {
            assert_eq!(
                cx.style("chat-root").size.height,
                None,
                "as tall as what it shows"
            );
        }
        route(&mut cx, 250);
        assert_eq!(timeline(&view), [250], "a message with no replies, alone");
    }
}

#[test]
fn a_room_link_inline_and_a_message_link_in_a_pane_show_the_room() {
    for touch in [false, true] {
        let (mut cx, view) = boot(touch);
        route(&mut cx, 250);
        assert!(
            timeline(&view).len() > 1,
            "a pane opens the room at the message"
        );
        inline(&mut cx);
        cx.host()
            .stream::<view::methods::HostRoute>()
            .send("general".to_owned());
        cx.run_until_parked();
        assert!(
            timeline(&view).len() > 1,
            "an inline room link shows the room"
        );
    }
}
