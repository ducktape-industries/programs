//! Citation source data stays distinct from the answer and its editable reference identity.
use super::*;

#[test]
fn old_posts_project_unknown_provider_references_without_fabricating_links() {
    let row = row(
        3,
        7,
        "Literal [^] then Answer \u{e200}cite\u{e202}turn1view1\u{e201}.",
    );
    let message = crate::message::chat_message(
        row,
        &conversations::view::Names::empty(),
        &crate::links::Rooms::new("testnet-0a1b2c3d", []),
    );
    assert!(message.body.contains("Answer [1]."));
    assert!(!message.body.contains('\u{e200}'));
    assert!(message.edit_body.contains("[^turn1view1]"));
    let conversations::Block::Citations(citations) = message.blocks.last().unwrap() else {
        panic!()
    };
    assert_eq!(citations[0].source, None);
    assert!(
        crate::message::citation_spans(&citations[0], 0)
            .iter()
            .all(|span| span.marks.is_empty())
    );
}

#[test]
fn source_block_renders_and_opens_the_recorded_link_in_both_shells() {
    for touch in [false, true] {
        let (mut cx, view) = opened();
        cx.simulate_touch(touch);
        if touch {
            cx.simulate_resize(390., 844.);
        }
        let citation = conversations::Citation {
            reference: "recorded".into(),
            source: Some(conversations::CitationSource {
                title: "Recorded source".into(),
                url: "https://docs.example/source".into(),
            }),
        };
        let mut message = row(3, 7, "Answer [^recorded].");
        message.blocks = conversations::citations::normalize(
            &conversations::parse_message(&message.text),
            &[citation],
        );
        cx.update(&view, |chat, _, cx| {
            chat.room
                .as_mut()
                .unwrap()
                .messages
                .ready_mut()
                .unwrap()
                .push(message);
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.has_text("Sources"));
        let Some(wire::Node::RichText {
            text,
            clickable_ranges,
            ..
        }) = cx.find("chat-message-m3-block-1-source-recorded")
        else {
            panic!()
        };
        assert!(text.contains("[1] Recorded source"));
        assert_eq!(clickable_ranges.len(), 1);
        cx.simulate_rich_click("chat-message-m3-block-1-source-recorded", 0);
        super::peek::open_the_preview(&mut cx);
        assert_eq!(
            cx.host()
                .requests::<view::methods::LinkOpen>()
                .last()
                .unwrap(),
            "https://docs.example/source"
        );
    }
}

fn show_cited_answer(cx: &mut TestAppContext, view: &Entity<Chat>, text: &str) {
    let supplied = [
        ("first", "Rust Versions — releases.rs"),
        ("second", "Announcing Rust 1.99.0"),
    ]
    .map(|(reference, title)| conversations::Citation {
        reference: reference.into(),
        source: Some(conversations::CitationSource {
            title: title.into(),
            url: format!("https://docs.example/{reference}"),
        }),
    });
    let mut message = row(3, 7, text);
    message.blocks = conversations::citations::normalize(
        &conversations::parse_message(&message.text),
        &supplied,
    );
    cx.update(view, |chat, _, cx| {
        chat.room
            .as_mut()
            .unwrap()
            .messages
            .ready_mut()
            .unwrap()
            .push(message);
        cx.notify();
    });
    cx.run_until_parked();
}

#[test]
fn body_references_draw_as_raised_figures_in_both_shells() {
    for touch in [false, true] {
        let (mut cx, view) = opened();
        cx.simulate_touch(touch);
        if touch {
            cx.simulate_resize(390., 844.);
        }
        show_cited_answer(
            &mut cx,
            &view,
            "Answer [^first][^second] and [^first] [^second] `[^code]`.",
        );
        let Some(wire::Node::RichText { text, .. }) = cx.find("chat-message-m3-block-0") else {
            panic!()
        };
        assert!(text.contains("Answer¹\u{2009}² and¹\u{2009}² "), "{text}");
        assert!(text.contains("[^code]"), "{text}");
        assert!(!text.contains("[1]"), "{text}");
    }
}

#[test]
fn export_citation_screens() {
    let shown = [
        ("citations-desktop", 1100, 760, false),
        ("citations-phone", 390, 844, true),
    ]
    .map(|(name, width, height, touch)| ::view::testing::Screen {
        name,
        state: "cited",
        width,
        height,
        touch,
    });
    ::view::testing::export_screens(
        "CHAT_SCREEN_EXPORT",
        "chat/citations",
        &shown,
        |_| {
            let (mut cx, view) = opened();
            show_cited_answer(
                &mut cx,
                &view,
                "Rust 1.99.1 is the current stable release [^first]. It follows 1.99.0, which stabilized new const APIs[^second][^first].",
            );
            cx
        },
        |frame| serde_json::to_vec(frame).unwrap(),
    );
}
