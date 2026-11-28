//! Quote composition remains independent of threads and retains only the source reference.
use super::*;

#[test]
fn quote_preview_send_remove_and_original_link_work_in_both_shells() {
    for touch in [false, true] {
        let (mut cx, view) = opened();
        cx.simulate_touch(touch);
        if touch {
            cx.simulate_resize(390., 844.);
        }
        let source_text = "hello from a long quoted source with its full text intact.\n".repeat(80);
        let quoted_text = source_text.clone();
        answer_both(
            &cx.host(),
            rooms_alone(move |query| {
                Ok(match query {
                    Asked::Talk(conversations::Query::Quotes { sources, .. }) => {
                        Answer::Talk(conversations::Reply::Quoted(page(
                            sources
                                .into_iter()
                                .map(|source| (source, Some(row(1, 7, &quoted_text))))
                                .collect(),
                        )))
                    }
                    query => chat_reply(query),
                })
            }),
        );
        cx.update(&view, |chat, window, cx| {
            chat.quote_message(Pane::Timeline, 1, window, cx)
        });
        cx.run_until_parked();
        view.read(|chat| {
            assert!(chat.room.as_ref().unwrap().threads.is_empty());
            let draft = &chat.drafts["draft-general"];
            assert!(draft.quote_preview.as_ref().unwrap().contains("hello"));
            assert!(
                draft
                    .quote_preview
                    .as_ref()
                    .unwrap()
                    .ends_with(&source_text)
            );
            assert!(draft.can_send());
            let stored = serde_json::to_string(draft).unwrap();
            assert!(!stored.contains("hello"));
        });
        assert!(cx.find("draft-general/message-quote").is_some());
        if let Some(out) = ::view::testing::screens("CHAT_SCREEN_EXPORT", "chat/fixtures") {
            let name = if touch {
                "quote-phone"
            } else {
                "quote-desktop"
            };
            std::fs::write(
                out.join(format!("{name}.json")),
                serde_json::to_vec(&cx.whole_frame()).unwrap(),
            )
            .unwrap();
        }
        cx.host().never::<Ask<::conversations::Conversations>>();
        cx.host().stream::<Changes<::chat::Chat>>().send(None);
        cx.run_until_parked();
        view.read(|chat| {
            assert!(
                chat.drafts["draft-general"]
                    .quote_preview
                    .as_ref()
                    .unwrap()
                    .contains("hello")
            );
            assert!(
                chat.quote_spans()
                    .values()
                    .flatten()
                    .any(|span| span.text.contains("hello"))
            );
        });
        let quoted_text = source_text.clone();
        answer_both(
            &cx.host(),
            rooms_alone(move |query| {
                Ok(match query {
                    Asked::Talk(conversations::Query::Quotes { sources, .. }) => {
                        Answer::Talk(conversations::Reply::Quoted(page(
                            sources
                                .into_iter()
                                .map(|source| (source, Some(row(1, 7, &quoted_text))))
                                .collect(),
                        )))
                    }
                    query => chat_reply(query),
                })
            }),
        );
        cx.host()
            .answer_held::<Ask<::conversations::Conversations>>();
        cx.run_until_parked();
        let quotes_asked = |queries: Vec<conversations::Query>| {
            (queries.iter())
                .filter(|query| matches!(query, conversations::Query::Quotes { .. }))
                .count()
        };
        let asked = quotes_asked(cx.host().requests::<Ask<::conversations::Conversations>>());
        let elsewhere = conversations::tables::MESSAGES.key(&(::chat::room("dm-7-8").key(), 1u64));
        (cx.host()
            .stream::<Changes<::conversations::Conversations>>())
        .send(block(50, vec![elsewhere]));
        cx.run_until_parked();
        assert!(
            quotes_asked(cx.host().requests::<Ask<::conversations::Conversations>>()) > asked,
            "a message write reads the quoted rows again"
        );
        assert!(
            !cx.reports().iter().any(|tick| tick.rendered),
            "quoted rows read back as they were draw nothing"
        );

        cx.simulate_click("draft-general/quote-remove");
        assert!(view.read(|chat| chat.drafts["draft-general"].quote.is_none()));
        cx.update(&view, |chat, window, cx| {
            chat.quote_message(Pane::Timeline, 1, window, cx)
        });
        cx.run_until_parked();
        let copied = view.read(|chat| {
            format!(
                "> [Quoted message]({})",
                chat.drafts["draft-general"].quote.as_ref().unwrap()
            )
        });
        cx.host()
            .handle::<view::methods::ClipboardFiles>(move |()| {
                Ok(view::methods::Pasted {
                    files: Vec::new(),
                    text: copied.clone(),
                })
            });
        cx.simulate_click("draft-general/quote-remove");
        cx.simulate_focus("draft-general/editor");
        cx.simulate_field_key("draft-general/editor", "cmd-v");
        cx.run_until_parked();
        assert!(view.read(|chat| chat.drafts["draft-general"].quote.is_some()));
        cx.simulate_input("draft-general/editor", "response");
        assert_eq!(
            view.read(|chat| chat.drafts["draft-general"].body()),
            "response"
        );
        let send = view.read(|chat| crate::composer::Send {
            body: "response".into(),
            quote: chat.drafts["draft-general"].quote.clone(),
            to_channel: false,
        });
        let target = crate::composer::Target::Post {
            channel: "other".into(),
            thread: None,
        };
        let conversations::Op::Post { at, blocks, .. } =
            crate::composer::op("quoted".into(), &send, &[], &target).unwrap()
        else {
            panic!("post");
        };
        assert!(at.thread().is_none());
        assert!(!conversations::plain_text(&blocks).contains("hello"));
        let (link, (room, seq)) = crate::links::quoted_reference(
            &view.read(|chat| chat.session.chain_id.clone()),
            &blocks[0],
        )
        .unwrap();
        assert_eq!((room, seq), ("general".into(), 1));
        cx.host()
            .stream::<view::methods::HostRoute>()
            .send(ducklink::Link::parse(&link).unwrap().tail.join("/"));
        cx.run_until_parked();
        assert_eq!(view.read(|chat| chat.room_id()), "general");
        answer_both(
            &cx.host(),
            rooms_alone(|query| {
                Ok(match query {
                    Asked::Talk(conversations::Query::Quotes { sources, .. }) => {
                        Answer::Talk(conversations::Reply::Quoted(page(
                            sources.into_iter().map(|source| (source, None)).collect(),
                        )))
                    }
                    query => chat_reply(query),
                })
            }),
        );
        cx.host().stream::<Changes<::chat::Chat>>().send(None);
        cx.run_until_parked();
        view.read(|chat| {
            assert!(chat.drafts["draft-general"].quote_preview.is_none());
            assert!(
                chat.quote_spans()
                    .values()
                    .flatten()
                    .all(|span| !span.text.contains("hello"))
            );
        });
    }
}

#[test]
fn a_quoted_message_draws_its_own_blocks_shut_and_opens_on_a_press() {
    for touch in [false, true] {
        let (mut cx, view) = opened();
        cx.simulate_touch(touch);
        if touch {
            cx.simulate_resize(390., 844.);
        }
        let link = view.read(|chat| {
            crate::links::channel_link(&chat.session.chain_id, "general", Some(1)).unwrap()
        });
        let quoting = MsgRow {
            blocks: vec![crate::quoting::block(&link)],
            ..row(2, 8, "")
        };
        let itself = link.clone();
        answer_both(
            &cx.host(),
            rooms_alone(move |query| {
                Ok(match query {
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
                            quoting.clone(),
                        ])))
                    }
                    Asked::Talk(conversations::Query::Quotes { sources, .. }) => {
                        Answer::Talk(conversations::Reply::Quoted(page(
                            sources
                                .into_iter()
                                .map(|source| {
                                    let said = "said **this**\n\n```rust\nfn main() {}\n```";
                                    let mut quoted = parsed_row(1, 7, said);
                                    quoted.blocks.push(crate::quoting::block(&itself));
                                    (source, Some(quoted))
                                })
                                .collect(),
                        )))
                    }
                    query => chat_reply(query),
                })
            }),
        );
        cx.host().stream::<Changes<::chat::Chat>>().send(None);
        cx.run_until_parked();
        let key = "chat-message-m2-block-0";
        assert!(cx.find(&format!("{key}-quoted")).is_some(), "touch {touch}");
        assert!(cx.has_text("fn main() {}"), "its code draws as code");
        assert!(!cx.has_text("```"), "no fence shows as text");
        assert!(
            cx.has_text("Quoted message"),
            "a quote inside the card draws as its link line, not as another card"
        );
        assert!(
            cx.find(&format!("{key}-more")).is_none(),
            "a quote has no fold of its own"
        );
        assert!(
            cx.find("chat-message-m2-fold-0").is_none(),
            "a quoted message is no text for its message to fold"
        );
        assert!(
            cx.style(&format!("{key}-quoted")).max_size.height.is_none(),
            "a quote draws whole inside its message"
        );
    }
}
