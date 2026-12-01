//! Public activity stays distinct for overlapping conversations.
use super::*;

#[test]
fn overlapping_conversations_keep_one_current_line_in_the_message_column() {
    activity_in_shell(false, false);
    activity_in_shell(true, false);
}

#[test]
fn different_agents_keep_separate_public_streams() {
    activity_in_shell(false, true);
    activity_in_shell(true, true);
}

fn activity_in_shell(phone: bool, distinct_agents: bool) {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    let phase = std::rc::Rc::new(std::cell::Cell::new(0));
    let state = phase.clone();
    let standing = cx.host().stand::<harness::Harness>();
    let _ = cx.host().stand::<::chat::Chat>();
    let _ = cx.host().stand::<::conversations::Conversations>();
    cx.host().handle::<Ask<harness::Harness>>(move |_| {
        let items = [41, 42]
            .into_iter()
            .filter(|conversation| state.get() < 7 || (state.get() == 8 && *conversation == 42))
            .map(|conversation| harness::Activity {
                conversation,
                agent: if distinct_agents { conversation } else { 8 },
                place: harness::Place::Channel {
                    channel: "general".into(),
                },
                state: match state.get() {
                    0 => harness::ActivityState::Answering,
                    1 | 8 => harness::ActivityState::Preparing,
                    2 | 3 => harness::ActivityState::Tools,
                    4 => harness::ActivityState::Waiting,
                    5 => harness::ActivityState::Retrying,
                    _ => harness::ActivityState::Stopped,
                },
                text: match state.get() {
                    8 => String::new(),
                    state => format!(
                        "{} answer {conversation}",
                        if state == 0 { "public" } else { "updated" }
                    ),
                },
                tools: harness::PageResponse {
                    height: 1,
                    next: None,
                    items: vec![
                        harness::ActivityTool {
                            id: "read".into(),
                            name: "forge_read".into(),
                            state: if state.get() == 2 {
                                harness::CallState::Relaying
                            } else {
                                harness::CallState::Done {
                                    height: 1,
                                    failed: conversation == 42,
                                }
                            },
                        },
                        harness::ActivityTool {
                            id: "second".into(),
                            name: "pod_exec".into(),
                            state: if matches!(state.get(), 2 | 3) {
                                harness::CallState::Writing
                            } else {
                                harness::CallState::Done {
                                    height: 1,
                                    failed: false,
                                }
                            },
                        },
                    ],
                },
            })
            .collect::<Vec<_>>();
        Ok(harness::Reply::PostedWork(harness::PageResponse {
            height: 1,
            next: None,
            items: items
                .into_iter()
                .map(|activity| harness::PostedWork {
                    activity,
                    message: None,
                    posting: None,
                })
                .collect(),
        }))
    });
    let _view = cx.open::<Chat>();
    if phone {
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
    }
    seat(&mut cx);
    cx.simulate_click(if phone {
        "chat-rooms-channel-general"
    } else {
        "chat-sidebar-channel-general"
    });
    cx.run_until_parked();
    assert!(cx.find("chat-activity-41").is_some());
    assert!(cx.find("chat-activity-42").is_some());
    assert!(cx.has_text("public answer 41"));
    assert!(cx.has_text("public answer 42"));
    for conversation in [41, 42] {
        assert!(
            cx.find(&format!("chat-activity-{conversation}-name"))
                .is_some()
        );
        let content = cx.style(&format!("chat-activity-{conversation}-content"));
        assert_eq!(content.gap.height, Some(design::space::XXS.into()));
    }
    let keys: Vec<_> = cx
        .node("chat-agent-activity-Timeline")
        .children()
        .iter()
        .filter_map(wire::Node::key)
        .collect();
    assert_eq!(keys, ["chat-activity-41", "chat-activity-42"]);
    let list = cx.style("chat-agent-activity-Timeline");
    assert_eq!(list.padding.top, Some(design::space::MD.into()));
    assert_eq!(list.padding.bottom, Some(design::space::HAIR.into()));
    assert_eq!(list.gap.height, Some(design::space::MD.into()));
    phase.set(8);
    standing.moved();
    cx.run_until_parked();
    assert!(cx.find("chat-activity-41").is_none());
    assert!(cx.find("chat-activity-42").is_some());
    let keys: Vec<_> = cx
        .node("chat-agent-activity-Timeline")
        .children()
        .iter()
        .filter_map(wire::Node::key)
        .collect();
    assert_eq!(keys, ["chat-activity-42"]);
    assert!(!cx.has_text("public answer 41"));
    assert!(!cx.has_text("updated answer 42"));
    assert!(cx.find("chat-activity-42-answer").is_none());
    phase.set(0);
    standing.moved();
    cx.run_until_parked();
    assert!(!cx.has_text("forge_read — completed"));
    assert!(!cx.has_text("forge_read — failed"));
    let message = if phone {
        "chat-message-m1-row"
    } else {
        "chat-message-m1-card"
    };
    let framed = cx.style("chat-activity-41");
    assert_eq!(framed.padding.left, cx.style(message).padding.left);
    assert_eq!(framed.gap.width, cx.style(message).gap.width);
    assert!(cx.texts().iter().any(|text| text.contains("thinking…")));
    assert!(!cx.texts().iter().any(|text| text.contains("Preparing")));
    assert!(standing.standing() > 0, "harness activity stands");
    phase.set(1);
    standing.moved();
    cx.run_until_parked();
    assert!(cx.has_text("updated answer 41"));
    assert!(cx.has_text("updated answer 42"));
    assert!(!cx.has_text("public answer 41"));
    phase.set(2);
    standing.moved();
    cx.run_until_parked();
    assert!(cx.find("chat-activity-41").is_some());
    assert!(cx.texts().iter().any(|text| text.contains("forge_read")));
    assert!(!cx.texts().iter().any(|text| text.contains("pod_exec")));
    phase.set(3);
    standing.moved();
    cx.run_until_parked();
    assert!(cx.texts().iter().any(|text| text.contains("pod_exec")));
    assert!(!cx.texts().iter().any(|text| text.contains("forge_read")));
    for state in 4..=7 {
        phase.set(state);
        standing.moved();
        cx.run_until_parked();
        assert!(cx.find("chat-activity-41").is_none());
        assert!(cx.find("chat-activity-42").is_none());
        assert!(!cx.has_text("Waiting"));
        assert!(!cx.has_text("forge_read — completed"));
    }
}

#[test]
fn activity_failure_stays_out_of_the_conversation_in_both_shells() {
    for phone in [false, true] {
        let mut cx = TestAppContext::new();
        configure(&mut cx);
        let _standing = cx.host().stand::<harness::Harness>();
        let changed = cx.host().stream::<Changes<harness::Harness>>();
        cx.host().refuse::<Ask<harness::Harness>>(
            "offline",
            "rpc_client: error sending request for url (http://127.0.0.1:9100/v1/query)",
        );
        let _view = cx.open::<Chat>();
        if phone {
            cx.simulate_touch(true);
            cx.simulate_resize(390., 844.);
        }
        seat(&mut cx);
        cx.simulate_click(if phone {
            "chat-rooms-channel-general"
        } else {
            "chat-sidebar-channel-general"
        });
        cx.run_until_parked();
        for text in [
            "Activity unavailable",
            "rpc_client",
            "/v1/query",
            "Preparing",
            "thinking…",
        ] {
            assert!(!cx.texts().iter().any(|shown| shown.contains(text)));
        }
        assert!(cx.find("activity-unavailable-Timeline").is_none());
        cx.host().handle::<Ask<harness::Harness>>(|_| {
            Ok(harness::Reply::PostedWork(harness::PageResponse {
                height: 2,
                next: None,
                items: vec![harness::PostedWork {
                    message: None,
                    posting: None,
                    activity: harness::Activity {
                        conversation: 41,
                        agent: 8,
                        place: harness::Place::Channel {
                            channel: "general".into(),
                        },
                        state: harness::ActivityState::Preparing,
                        text: String::new(),
                        tools: harness::PageResponse {
                            height: 2,
                            next: None,
                            items: vec![],
                        },
                    },
                }],
            }))
        });
        changed.send(block(4, vec![]));
        cx.run_until_parked();
        assert!(cx.find("chat-activity-41").is_some());
        assert!(cx.has_text("thinking…"));
    }
}

#[test]
fn unsupported_standing_activity_rereads_on_harness_changes() {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    cx.host()
        .refuse::<view::methods::Watch<harness::Harness>>("unsupported", "no standing questions");
    let changed = cx.host().stream::<Changes<harness::Harness>>();
    let _view = cx.open::<Chat>();
    seat(&mut cx);
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    let activity_reads = |cx: &TestAppContext| {
        cx.host()
            .requests::<Ask<harness::Harness>>()
            .iter()
            .filter(|ask| matches!(ask, harness::Query::PostedWork { .. }))
            .count()
    };
    let reads = activity_reads(&cx);
    changed.send(block(4, vec![]));
    cx.run_until_parked();
    assert_eq!(activity_reads(&cx), reads + 1);
}

#[test]
fn timeline_and_thread_ask_for_separate_current_work_places() {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    let _ = cx.host().stand::<harness::Harness>();
    let view = cx.open::<Chat>();
    seat(&mut cx);
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    cx.update(&view, |chat, _, cx| {
        chat.room.as_mut().unwrap().threads.insert(
            1,
            crate::Thread {
                root: 1,
                ..Default::default()
            },
        );
        chat.stand_activity(cx);
        chat.read_activity(cx);
    });
    cx.run_until_parked();
    let asks = cx.host().requests::<Ask<harness::Harness>>();
    assert!(
        asks.iter()
            .any(|ask| matches!(ask, harness::Query::PostedWork { thread: None, .. }))
    );
    assert!(asks.iter().any(|ask| matches!(
        ask,
        harness::Query::PostedWork {
            thread: Some(1),
            ..
        }
    )));
    assert!(
        !asks
            .iter()
            .any(|ask| matches!(ask, harness::Query::Activity { .. }))
    );
}

#[test]
fn post_continuation_updates_cached_message_and_clears_in_both_shells() {
    for phone in [false, true] {
        let mut cx = TestAppContext::new();
        configure(&mut cx);
        let phase = std::rc::Rc::new(std::cell::Cell::new(0));
        let state = phase.clone();
        let standing = cx.host().stand::<harness::Harness>();
        let _ = cx.host().stand::<::chat::Chat>();
        let _ = cx.host().stand::<::conversations::Conversations>();
        cx.host().handle::<Ask<harness::Harness>>(move |_| {
            let items = match state.get() {
                3 => vec![],
                phase => vec![harness::PostedWork {
                    message: Some(if phase == 4 { "m1" } else { "m2" }.into()),
                    posting: None,
                    activity: harness::Activity {
                        conversation: 41,
                        agent: 8,
                        place: harness::Place::Channel {
                            channel: "general".into(),
                        },
                        state: if phase == 1 {
                            harness::ActivityState::Tools
                        } else {
                            harness::ActivityState::Preparing
                        },
                        text: String::new(),
                        tools: harness::PageResponse {
                            height: 1,
                            next: None,
                            items: if phase == 1 {
                                vec![harness::ActivityTool {
                                    id: "read".into(),
                                    name: "forge_read".into(),
                                    state: harness::CallState::Writing,
                                }]
                            } else {
                                vec![]
                            },
                        },
                    },
                }],
            };
            Ok(harness::Reply::PostedWork(harness::PageResponse {
                height: 1,
                items,
                next: (state.get() == 2).then(|| vec![1]),
            }))
        });
        let view = cx.open::<Chat>();
        if phone {
            cx.simulate_touch(true);
            cx.simulate_resize(390., 844.);
        }
        seat(&mut cx);
        cx.simulate_click(if phone {
            "chat-rooms-channel-general"
        } else {
            "chat-sidebar-channel-general"
        });
        cx.run_until_parked();
        assert!(
            cx.find("chat-message-m2-working").is_some(),
            "phone={phone} texts={:?}",
            cx.texts()
        );
        assert!(cx.has_text("Still working · thinking…"));
        assert!(cx.find("chat-activity-41").is_none());
        assert!(cx.find("chat-message-m1-working").is_none());
        for (step, label) in [
            (1, "Still working · forge_read"),
            (2, "Still working · thinking…"),
        ] {
            phase.set(step);
            assert!(standing.standing() > 0);
            standing.moved();
            cx.run_until_parked();
            let actual = cx.update(&view, |chat, _, _| {
                chat.room.as_ref().unwrap().activity.ready().cloned()
            });
            assert!(
                cx.has_text(label),
                "phone={phone} phase={step} actual={actual:?} texts={:?}",
                cx.texts()
            );
            assert!(
                cx.find("chat-message-m2-working").is_some(),
                "phone={phone} texts={:?}",
                cx.texts()
            );
        }
        assert!(
            cx.find("activity-more-Timeline").is_some(),
            "attached first page must not hide later work"
        );
        phase.set(3);
        standing.moved();
        cx.run_until_parked();
        assert!(cx.find("chat-message-m2-working").is_none());
        assert!(!cx.texts().iter().any(|text| text.contains("Still working")));
        phase.set(4);
        standing.moved();
        cx.run_until_parked();
        assert!(
            cx.find("chat-message-m1-working").is_none(),
            "another author cannot acquire this status"
        );
    }
}

#[test]
fn a_block_that_moves_no_work_draws_nothing() {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    let block = std::rc::Rc::new(std::cell::Cell::new(1));
    let height = block.clone();
    let standing = cx.host().stand::<harness::Harness>();
    let _ = cx.host().stand::<::chat::Chat>();
    let _ = cx.host().stand::<::conversations::Conversations>();
    cx.host().handle::<Ask<harness::Harness>>(move |query| {
        if let harness::Query::PostFacts { .. } = query {
            return Ok(harness::Reply::PostFacts(harness::PageResponse {
                height: height.get(),
                items: vec![],
                next: None,
            }));
        }
        let preparing = harness::PostedWork {
            message: None,
            posting: None,
            activity: harness::Activity {
                conversation: 41,
                agent: 8,
                place: harness::Place::Channel {
                    channel: "general".into(),
                },
                state: harness::ActivityState::Preparing,
                text: String::new(),
                tools: harness::PageResponse {
                    height: height.get(),
                    next: None,
                    items: vec![],
                },
            },
        };
        Ok(harness::Reply::PostedWork(harness::PageResponse {
            height: height.get(),
            items: vec![preparing],
            next: None,
        }))
    });
    let _view = cx.open::<Chat>();
    seat(&mut cx);
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    assert!(standing.standing() > 0);
    let renders = cx.renders();
    block.set(2);
    standing.moved();
    cx.run_until_parked();
    assert_eq!(
        cx.renders(),
        renders,
        "the same work read a block later drew again"
    );
}

#[test]
fn quiet_agents_share_one_row_that_names_them_in_both_shells() {
    for phone in [false, true] {
        let mut cx = TestAppContext::new();
        configure(&mut cx);
        let writing = std::rc::Rc::new(std::cell::Cell::new(false));
        let state = writing.clone();
        let standing = cx.host().stand::<harness::Harness>();
        let _ = cx.host().stand::<::chat::Chat>();
        let _ = cx.host().stand::<::conversations::Conversations>();
        cx.host().handle::<Ask<harness::Harness>>(move |_| {
            let items = [41, 42, 43]
                .into_iter()
                .map(|conversation| harness::PostedWork {
                    message: None,
                    posting: None,
                    activity: harness::Activity {
                        conversation,
                        agent: conversation + 100,
                        place: harness::Place::Channel {
                            channel: "general".into(),
                        },
                        state: match conversation {
                            41 => harness::ActivityState::Tools,
                            _ => harness::ActivityState::Preparing,
                        },
                        text: match conversation == 43 && state.get() {
                            true => "public answer 43".into(),
                            false => String::new(),
                        },
                        tools: harness::PageResponse {
                            height: 1,
                            next: None,
                            items: match conversation {
                                41 => vec![harness::ActivityTool {
                                    id: "read".into(),
                                    name: "forge_read".into(),
                                    state: harness::CallState::Relaying,
                                }],
                                _ => vec![],
                            },
                        },
                    },
                })
                .collect();
            Ok(harness::Reply::PostedWork(harness::PageResponse {
                height: 1,
                next: None,
                items,
            }))
        });
        let _view = cx.open::<Chat>();
        if phone {
            cx.simulate_touch(true);
            cx.simulate_resize(390., 844.);
        }
        seat(&mut cx);
        cx.simulate_click(if phone {
            "chat-rooms-channel-general"
        } else {
            "chat-sidebar-channel-general"
        });
        cx.run_until_parked();
        for conversation in [41, 42, 43] {
            assert!(cx.find(&format!("chat-activity-{conversation}")).is_none());
        }
        assert_eq!(cx.node("chat-activity-gathered-faces").children().len(), 3);
        let thinking = cx
            .texts()
            .iter()
            .filter(|text| text.contains("Thinking…"))
            .count();
        assert_eq!(thinking, 1);
        assert!(!cx.has_text("thinking…"));
        assert!(!cx.has_text("forge_read"));
        let Some(wire::Node::Container(view::wire::ContainerNode {
            interactivity: Some(row),
            ..
        })) = cx.find("chat-activity-gathered")
        else {
            panic!("the gathered row is a container");
        };
        let described = row.aria.description.clone().unwrap_or_default();
        assert_eq!(described.split(", ").count(), 3);
        assert!(described.contains("forge_read"));
        assert_eq!(described.matches("thinking…").count(), 2);
        assert!(row.tooltip.is_some(), "hovering names the agents");
        writing.set(true);
        standing.moved();
        cx.run_until_parked();
        assert!(cx.find("chat-activity-43").is_some());
        assert!(cx.has_text("public answer 43"));
        assert_eq!(cx.node("chat-activity-gathered-faces").children().len(), 2);
    }
}

pub(super) fn answering_with(cx: &TestAppContext, text: String) {
    let _ = cx.host().stand::<harness::Harness>();
    cx.host().handle::<Ask<harness::Harness>>(move |_| {
        let activity = harness::Activity {
            conversation: 41,
            agent: 8,
            place: harness::Place::Channel {
                channel: "general".into(),
            },
            state: harness::ActivityState::Answering,
            text: text.clone(),
            tools: harness::PageResponse {
                height: 1,
                next: None,
                items: Vec::new(),
            },
        };
        Ok(harness::Reply::PostedWork(harness::PageResponse {
            height: 1,
            next: None,
            items: vec![harness::PostedWork {
                activity,
                message: None,
                posting: None,
            }],
        }))
    });
}

#[test]
fn an_answer_in_progress_fills_the_timeline_as_its_list_row_on_a_phone_and_a_desk() {
    let link = "duck://testnet-0a1b2c3d/files/shared/jobs/review-j03-headcap4-art7/runs/b51i/before-L1-side-down-1.png";
    for phone in [true, false] {
        let mut cx = TestAppContext::new();
        configure(&mut cx);
        answering_with(&cx, format!("고치기 전:\n{link}"));
        let _view = cx.open::<Chat>();
        if phone {
            cx.simulate_touch(true);
            cx.simulate_resize(390., 844.);
        }
        seat(&mut cx);
        cx.simulate_click(if phone {
            "chat-rooms-channel-general"
        } else {
            "chat-sidebar-channel-general"
        });
        cx.run_until_parked();
        assert!(cx.find("chat-activity-41").is_some());
        let mut filled = div().w_full();
        assert_eq!(
            cx.style("chat-agent-activity-Timeline").size.width,
            filled.style().size.width,
            "the list lays its row out at the list's width, so the answer's longest link cannot widen it past the screen"
        );
    }
}
