use super::*;
use std::cell::Cell;
use std::rc::Rc;

#[test]
fn recorded_message_diagnostics_are_debug_only_on_both_shells_and_refresh_in_place() {
    for (phone, stands) in [(false, true), (true, true), (false, false), (true, false)] {
        let mut cx = TestAppContext::new();
        configure(&mut cx);
        answer_both(
            &cx.host(),
            rooms_alone(|query| {
                Ok(match query {
                    Asked::Talk(conversations::Query::Roots { .. }) => {
                        Answer::Talk(conversations::Reply::Roots(page(vec![
                            row(1, 7, "human"),
                            row(2, 8, "first"),
                            row(3, 8, "second"),
                            row(4, 8, "unknown"),
                        ])))
                    }
                    Asked::Talk(conversations::Query::Thread { .. }) => {
                        Answer::Talk(conversations::Reply::Thread {
                            root: Some(row(1, 7, "human")),
                            replies: page(vec![MsgRow {
                                thread: Some(1),
                                ..row(5, 8, "thread answer")
                            }]),
                        })
                    }
                    other => chat_reply(other),
                })
            }),
        );
        let phase = Rc::new(Cell::new(0));
        let state = phase.clone();
        let reads = Rc::new(Cell::new(0));
        let count = reads.clone();
        let standing = stands.then(|| {
            let _ = cx.host().stand::<::chat::Chat>();
            let _ = cx.host().stand::<::conversations::Conversations>();
            cx.host().stand::<harness::Harness>()
        });
        let changed = cx.host().stream::<Changes<harness::Harness>>();
        cx.host().handle::<Ask<harness::Harness>>(move |query| {
            Ok(match query {
                harness::Query::PostFacts {
                    messages,
                    page: asked,
                } => {
                    count.set(count.get() + 1);
                    assert!(!messages.contains(&"m1".into()));
                    assert_eq!(asked.limit, Some(messages.len() as u64));
                    let turn = harness::PostTurn {
                        model: "actual-model".into(),
                        usage: harness::Usage {
                            input: 100,
                            output: 9,
                            cache_read: if state.get() == 2 { 0 } else { 20_000 },
                            cache_write: 3,
                        },
                        context: harness::Context::Measured(250),
                        window: Some(1000),
                    };
                    harness::Reply::PostFacts(harness::PageResponse {
                        height: 1,
                        next: None,
                        items: vec![
                            harness::PostFacts {
                                message: "m2".into(),
                                conversation: 41,
                                bound: None,
                                current: true,
                                topic: None,
                                turn: (state.get() > 0).then_some(turn.clone()),
                            },
                            harness::PostFacts {
                                message: "m3".into(),
                                conversation: 42,
                                bound: None,
                                current: false,
                                topic: None,
                                turn: Some(harness::PostTurn {
                                    window: None,
                                    ..turn.clone()
                                }),
                            },
                            harness::PostFacts {
                                message: "m5".into(),
                                conversation: 43,
                                bound: None,
                                current: false,
                                topic: None,
                                turn: Some(turn),
                            },
                        ]
                        .into_iter()
                        .filter(|facts| messages.contains(&facts.message))
                        .collect(),
                    })
                }
                harness::Query::PostedWork { .. } => {
                    harness::Reply::PostedWork(harness::PageResponse {
                        height: 1,
                        next: None,
                        items: vec![],
                    })
                }
                other => panic!("unexpected {other:?}"),
            })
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
        assert!(cx.find("chat-message-m2-debug").is_none());
        let debug = cx.host().stream::<HostDebug>();
        debug.send(true);
        cx.run_until_parked();
        assert!(cx.has_text("C41"));
        assert!(cx.has_text("C42 · actual-model · In 20,103 / Out 9 · Cached 20,000"));
        assert!(cx.find("chat-message-m1-debug").is_none());
        assert!(cx.find("chat-message-m4-debug").is_none());
        phase.set(1);
        match &standing {
            Some(standing) => standing.moved(),
            None => changed.send(block(4, vec![])),
        }
        cx.run_until_parked();
        assert!(
            cx.has_text("C41 · actual-model · In 20,103 / Out 9 · Cached 20,000 · Context 25%"),
            "phone={phone}, stands={stands}, reads={}, facts={:?}, text={:?}",
            reads.get(),
            view.read(|chat| chat.origins.facts.ready().cloned()),
            cx.texts()
        );
        cx.update(&view, |chat, _, cx| {
            chat.open_thread(1, cx);
            cx.notify();
        });
        cx.run_until_parked();
        assert!(
            cx.has_text("C43 · actual-model · In 20,103 / Out 9 · Cached 20,000 · Context 25%")
        );
        assert_eq!(cx.style("chat-message-m5-debug").text.text_overflow, None);
        phase.set(2);
        match &standing {
            Some(standing) => standing.moved(),
            None => changed.send(block(5, vec![])),
        }
        cx.run_until_parked();
        assert!(cx.has_text("C43 · actual-model · In 103 / Out 9 · Cached 0 · Context 25%"));
        debug.send(false);
        cx.run_until_parked();
        assert!(cx.find("chat-message-m2-debug").is_none());
        assert!(cx.find("chat-message-m3-debug").is_none());
        assert!(cx.find("chat-message-m5-debug").is_none());
    }
}
