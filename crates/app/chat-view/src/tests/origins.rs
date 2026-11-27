use super::*;
use std::cell::RefCell;
use std::rc::Rc;

fn facts(
    message: &str,
    conversation: u64,
    bound: Option<harness::Place>,
    current: bool,
) -> harness::PostFacts {
    harness::PostFacts {
        message: message.into(),
        conversation,
        bound,
        current,
        topic: None,
        turn: None,
    }
}

#[test]
fn each_agent_post_names_the_conversation_that_wrote_it_on_both_shells() {
    for phone in [false, true] {
        let mut cx = TestAppContext::new();
        configure(&mut cx);
        answer_both(
            &cx.host(),
            rooms_alone(|query| {
                Ok(match query {
                    Asked::Talk(conversations::Query::Roots { .. }) => {
                        Answer::Talk(conversations::Reply::Roots(page(vec![
                            row(1, 7, "human"),
                            row(2, 8, "from the inbox"),
                            row(3, 8, "from the job room"),
                            row(4, 8, "from a thread"),
                            row(5, 8, "from a script"),
                        ])))
                    }
                    other => chat_reply(other),
                })
            }),
        );
        let asked = Rc::new(RefCell::new(Vec::new()));
        let seen = asked.clone();
        cx.host().handle::<Ask<harness::Harness>>(move |query| {
            Ok(match query {
                harness::Query::PostFacts { messages, page: _ } => {
                    seen.borrow_mut().push(messages.clone());
                    let job = harness::PostFacts {
                        topic: Some("Fixing the build".into()),
                        ..facts(
                            "m3",
                            42,
                            Some(harness::Place::Channel {
                                channel: "j-763".into(),
                            }),
                            false,
                        )
                    };
                    let thread = harness::Place::Thread {
                        channel: "general".into(),
                        root: 1,
                    };
                    let items = vec![
                        facts("m2", 41, None, true),
                        job,
                        facts("m4", 43, Some(thread), false),
                    ];
                    harness::Reply::PostFacts(harness::PageResponse {
                        height: 1,
                        next: None,
                        items,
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
        cx.open::<Chat>();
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
        let agent_posts: Vec<String> = ["m2", "m3", "m4", "m5"].map(String::from).into();
        assert!(
            asked
                .borrow()
                .iter()
                .all(|messages| *messages == agent_posts),
            "one read names every agent post shown: {:?}",
            asked.borrow()
        );
        assert!(cx.has_text("· inbox"), "phone={phone}: {:?}", cx.texts());
        assert!(cx.has_text("· j-763"));
        assert!(cx.has_text("· General thread"));
        assert!(cx.find("chat-message-m1-conversation").is_none());
        assert!(cx.find("chat-message-m5-conversation").is_none());
        for post in ["m2", "m3", "m4", "m5"] {
            assert!(
                cx.find(&format!("chat-message-{post}-header")).is_some(),
                "phone={phone}: {post} opens its own run"
            );
        }
        let Some(wire::Node::Container(view::wire::ContainerNode {
            interactivity: Some(label),
            ..
        })) = cx.find("chat-message-m3-conversation")
        else {
            panic!("the label is a container");
        };
        assert_eq!(
            label.aria.description.as_deref(),
            Some("Fixing the build · conversation 42")
        );
        assert!(label.tooltip.is_some(), "the topic shows on hover");
    }
}
