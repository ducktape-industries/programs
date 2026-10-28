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
        cx.host()
            .handle::<Ask<::chat::Chat>>(rooms_alone(move |query| {
                Ok(match query {
                    Query::Quotes { sources, .. } => Reply::Quoted(page(
                        sources
                            .into_iter()
                            .map(|source| (source, Some(row(1, 7, &quoted_text))))
                            .collect(),
                    )),
                    query => chat_reply(query),
                })
            }));
        cx.update(&view, |chat, window, cx| {
            chat.quote_message(Pane::Timeline, 1, window, cx)
        });
        cx.run_until_parked();
        view.read(|chat| {
            assert!(chat.room.as_ref().unwrap().thread.is_none());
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
        cx.host().never::<Ask<::chat::Chat>>();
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
        cx.host()
            .handle::<Ask<::chat::Chat>>(rooms_alone(move |query| {
                Ok(match query {
                    Query::Quotes { sources, .. } => Reply::Quoted(page(
                        sources
                            .into_iter()
                            .map(|source| (source, Some(row(1, 7, &quoted_text))))
                            .collect(),
                    )),
                    query => chat_reply(query),
                })
            }));
        cx.host().answer_held::<Ask<::chat::Chat>>();
        cx.run_until_parked();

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
        let Op::PostMessage { blocks, thread, .. } =
            crate::composer::op("quoted".into(), &send, &[], &target).unwrap()
        else {
            panic!("post");
        };
        assert!(thread.is_none());
        assert!(!chat::plain_text(&blocks).contains("hello"));
        let (link, (room, seq)) = crate::links::quoted_reference(
            &view.read(|chat| chat.session.chain_id.clone()),
            &blocks[0],
        )
        .unwrap();
        assert_eq!((room, seq), ("general".into(), 1));
        cx.update(&view, |chat, _window, cx| chat.open_pressed(link, cx));
        cx.run_until_parked();
        assert_eq!(view.read(|chat| chat.room_id()), "general");
        cx.host().handle::<Ask<::chat::Chat>>(rooms_alone(|query| {
            Ok(match query {
                Query::Quotes { sources, .. } => Reply::Quoted(page(
                    sources.into_iter().map(|source| (source, None)).collect(),
                )),
                query => chat_reply(query),
            })
        }));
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
