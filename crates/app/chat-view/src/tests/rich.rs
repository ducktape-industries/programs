use super::*;

#[test]
fn rich_message_keeps_styles_and_dispatches_each_link_by_value() {
    let (mut cx, view) = opened();
    let spans = vec![
        conversations::Span {
            text: "bold ".into(),
            marks: vec![conversations::Mark::Bold],
        },
        conversations::Span {
            text: "italic ".into(),
            marks: vec![conversations::Mark::Italic],
        },
        conversations::Span {
            text: "first ".into(),
            marks: vec![conversations::Mark::Link("https://one.example".into())],
        },
        conversations::Span {
            text: "reviewer".into(),
            marks: vec![conversations::Mark::Mention(chat::Principal::Account(8))],
        },
        conversations::Span {
            text: " code".into(),
            marks: vec![conversations::Mark::Code],
        },
    ];
    cx.update(&view, |chat, _, cx| {
        chat.room
            .as_mut()
            .unwrap()
            .messages
            .ready_mut()
            .unwrap()
            .push(MsgRow {
                root_key: ::chat::room("general").key(),
                seq: 3,
                message_id: "rich".into(),
                height: 2,
                blocks: vec![
                    conversations::Block::Paragraph(spans),
                    conversations::Block::Code {
                        lang: Some("rust".into()),
                        text: "fn main() {}".into(),
                    },
                    conversations::Block::Quote(vec![conversations::Span {
                        text: "quoted".into(),
                        marks: vec![conversations::Mark::Italic],
                    }]),
                ],
                text: "rich".into(),
                ..MsgRow::by(Principal::Account(7))
            });
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    let key = "chat-message-rich-block-0";
    let Some(wire::Node::RichText {
        text,
        runs,
        clickable_ranges,
        font_family_overrides,
        marks,
        ..
    }) = cx.find(key)
    else {
        panic!("message paragraph is one rich text node");
    };
    assert_eq!(text, "bold italic first @reviewer code");
    let wire::RichTextRuns::Highlights(highlights) = runs else {
        panic!("chat authors highlight ranges");
    };
    assert_eq!(highlights.len(), 5);
    assert!(highlights[0].1.font_weight.is_some());
    assert!(highlights[1].1.font_style.is_some());
    assert!(highlights[4].1.background_color.is_none());
    assert!(font_family_overrides.is_empty());
    assert_eq!(marks.len(), 1);
    assert!(matches!(marks[0].mark, wire::Mark::Code));
    assert_eq!(clickable_ranges.len(), 2);
    assert!(cx.has_text("rust"));
    assert!(cx.has_text("fn main() {}"));
    assert!(cx.has_text("quoted"));
    let seq = view.read(|chat| {
        chat.shown(Pane::Timeline)
            .find(|row| row.message_id == "rich")
            .map(|row| row.seq)
            .expect("the rich row")
    });
    super::message::hover(&mut cx, &view, seq);
    assert!(matches!(
        cx.find("chat-message-rich-more"),
        Some(wire::Node::Container (view::wire::ContainerNode { interactivity: Some(interactivity), .. }))
            if interactivity.aria.label.as_deref() == Some("More message actions")
    ));

    cx.simulate_rich_click(key, 0);
    super::peek::open_the_preview(&mut cx);
    cx.simulate_rich_click(key, 1);
    let opened = cx.host().requests::<view::methods::LinkOpen>();
    assert_eq!(
        opened[opened.len().saturating_sub(2)..],
        ["https://one.example", "duck://testnet-0a1b2c3d/identity/8"]
    );
}

#[test]
fn a_room_link_names_the_room_and_the_app_opens_it_here() {
    let (mut cx, view) = opened();
    let text = "see [#old](duck://testnet-0a1b2c3d/chat/forge%3Aweb%3A3) and #general";
    cx.update(&view, |chat, _, cx| {
        let mut linked = parsed_row(3, 7, text);
        linked.message_id = "rooms".into();
        let room = chat.room.as_mut().unwrap();
        room.messages.ready_mut().unwrap().push(linked);
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    let key = "chat-message-rooms-block-0";
    let Some(wire::Node::RichText {
        text,
        clickable_ranges,
        ..
    }) = cx.find(key)
    else {
        panic!("the paragraph is one rich text node");
    };
    assert_eq!(text, "see #Review web#3 and #general");
    assert_eq!(clickable_ranges.len(), 2);
    cx.simulate_rich_click(key, 0);
    super::peek::open_the_preview(&mut cx);
    let link = "duck://testnet-0a1b2c3d/chat/forge%3Aweb%3A3";
    let opened = cx.host().requests::<view::methods::LinkOpen>();
    assert_eq!(opened.last().map(String::as_str), Some(link));
    cx.host()
        .stream::<view::methods::HostRoute>()
        .send(ducklink::Link::parse(link).unwrap().tail.join("/"));
    cx.run_until_parked();
    view.read(|chat| assert_eq!(chat.room.as_ref().unwrap().id, "forge:web:3"));
}

#[test]
fn an_avatar_opens_its_authors_card_whose_profile_is_the_mentions_page() {
    let (mut cx, view) = opened();
    assert_eq!(
        cx.interactivity("chat-message-m1-avatar")
            .aria
            .label
            .as_deref(),
        Some("Open eddy’s card")
    );
    cx.simulate_click("chat-message-m1-avatar");
    cx.run_until_parked();
    assert!(cx.host().requests::<view::methods::LinkOpen>().is_empty());
    view.read(|chat| {
        let mode = chat.menu.as_ref().map(|menu| menu.mode);
        assert_eq!(mode, Some(crate::Mode::Profile));
        assert!(chat.copy.is_none());
    });
    cx.simulate_click("chat-card-open-profile");
    cx.run_until_parked();
    let opened = cx.host().requests::<view::methods::LinkOpen>();
    assert_eq!(
        opened.last().map(String::as_str),
        Some("duck://testnet-0a1b2c3d/identity/7")
    );
    view.read(|chat| assert!(chat.menu.is_none()));
}

#[test]
fn a_headers_block_number_opens_explorer_at_that_block() {
    let (mut cx, view) = opened();
    cx.update(&view, |chat, _, cx| {
        // Start a new author run so the header shows its block number.
        let mut late = row(3, 7, "late");
        late.message_id = "late".into();
        late.height = 12_345;
        chat.room
            .as_mut()
            .unwrap()
            .messages
            .ready_mut()
            .unwrap()
            .push(late);
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.has_text("block 12,345"));
    cx.simulate_click("chat-message-late-height");
    let opened = cx.host().requests::<view::methods::LinkOpen>();
    assert_eq!(
        opened.last().map(String::as_str),
        Some("duck://explorer/block/12345")
    );
}

/// A run's header says when it was posted beside its block, and a new day
/// opens under a divider naming it.
#[test]
fn a_header_tells_the_time_and_a_new_day_opens_under_a_divider() {
    let (mut cx, view) = opened();
    // 24 Sep 2026, 15:42 UTC, and the next morning
    let today = 1_790_264_527_000;
    let tomorrow = today + 18 * 3_600_000;
    cx.update(&view, |chat, _, cx| {
        let messages = chat.room.as_mut().unwrap().messages.ready_mut().unwrap();
        for (seq, time) in [(3, today), (4, tomorrow)] {
            let mut late = row(seq, 7, "late");
            late.height = 4_908;
            late.time = time;
            messages.push(late);
        }
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.has_text("3:42 PM ·"));
    assert!(cx.has_text("block 4,908"));
    assert!(cx.has_text("9:42 AM ·"), "a new day reopens the run");
    assert!(
        cx.find("chat-day-m3").is_some(),
        "the first dated row opens its day"
    );
    assert!(cx.has_text("24 Sep 2026"));
    assert!(cx.find("chat-day-m4").is_some());
    assert!(cx.has_text("25 Sep 2026"));
}

// Two rows an hour apart that UTC puts on one day: two hours east of it, the reader's midnight
// falls between them, and on the desktop the later opens Today under the earlier's Yesterday.
#[test]
fn a_day_turns_at_the_readers_midnight_and_says_today_and_yesterday() {
    let (mut cx, view) = opened();
    let hour = 3_600_000;
    let evening = 20 * 24 * hour + 21 * hour + hour / 2;
    let morning = evening + hour;
    cx.simulate_offset(120);
    cx.update(&view, |chat, _, cx| {
        let messages = chat.room.as_mut().unwrap().messages.ready_mut().unwrap();
        **messages = vec![
            MsgRow {
                time: evening,
                ..row(1, 7, "late")
            },
            MsgRow {
                time: morning,
                ..row(2, 7, "early")
            },
        ];
        chat.today = Some(crate::message::day_of(morning));
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.find("chat-day-m1").is_some() && cx.find("chat-day-m2").is_some());
    assert!(
        cx.has_text("Yesterday") && cx.has_text("Today"),
        "{:?}",
        cx.texts()
    );
}

/// A line typed as `- x` or `1. x` renders as a list row: its marker in a
/// gutter and the item, marks and all, beside it, wrapping in what the
/// gutter leaves of the row. The room and the thread draw a message
/// through one card, so this holds in both panes.
#[test]
fn list_lines_render_as_list_rows() {
    use view::px;
    let (mut cx, view) = opened();
    cx.update(&view, |chat, _, cx| {
        let mut list = parsed_row(3, 7, "- **apples**\n2. pears\nplain");
        list.message_id = "list".into();
        chat.room
            .as_mut()
            .unwrap()
            .messages
            .ready_mut()
            .unwrap()
            .push(list);
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.find("chat-message-list-block-0-item").is_some());
    assert!(cx.has_text("•"));
    let Some(wire::Node::RichText { text, .. }) = cx.find("chat-message-list-block-0") else {
        panic!("the item is one rich text node");
    };
    assert_eq!(text, "apples", "the marker leaves the item's text");
    // as wide as the whole row (its `w_full`) beside the gutter, the item
    // would run past the pane's right edge by the gutter's width
    let item = cx.style("chat-message-list-block-0");
    assert_eq!(
        (item.flex_grow, item.min_size.width),
        (Some(1.), Some(px(0.).into())),
        "the item takes the row's rest and may wrap under its widest line"
    );
    assert!(cx.find("chat-message-list-block-1-item").is_some());
    assert!(cx.has_text("2."));
    assert!(
        cx.find("chat-message-list-block-2-item").is_none(),
        "a plain line stays a paragraph"
    );
}

#[test]
fn an_indented_list_line_nests_under_the_item_above_it_on_a_desk_and_a_phone() {
    let (mut cx, view) = opened();
    cx.update(&view, |chat, _, cx| {
        let mut list = parsed_row(3, 7, "- fruit\n  - apples\n    - green\n- nuts");
        list.message_id = "list".into();
        chat.room
            .as_mut()
            .unwrap()
            .messages
            .ready_mut()
            .unwrap()
            .push(list);
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    for touch in [false, true] {
        cx.simulate_touch(touch);
        cx.run_until_parked();
        assert!(cx.find("chat-message-list-block-0-nested").is_none());
        let indents = |cx: &TestAppContext, block: usize| {
            let node = cx.node(&format!("chat-message-list-block-{block}-nested"));
            node.children().len() - 1
        };
        assert_eq!((indents(&cx, 1), indents(&cx, 2)), (1, 2), "touch {touch}");
        assert!(cx.find("chat-message-list-block-3-nested").is_none());
    }
}

#[test]
fn a_nested_list_line_and_each_card_it_links_indent_apart() {
    let (mut cx, view) = opened();
    let board = "duck://testnet-0a1b2c3d/files/shared/board.html";
    let notes = "duck://testnet-0a1b2c3d/files/shared/notes.html";
    let text = format!("- fruit\n  - see [board]({board}) and [notes]({notes})");
    cx.update(&view, |chat, _, cx| {
        let mut list = parsed_row(3, 7, &text);
        list.message_id = "list".into();
        chat.room
            .as_mut()
            .unwrap()
            .messages
            .ready_mut()
            .unwrap()
            .push(list);
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    for touch in [false, true] {
        cx.simulate_touch(touch);
        cx.run_until_parked();
        for id in ["block-1", "block-1-embed-0", "block-1-embed-1"] {
            let nested = format!("chat-message-list-{id}-nested");
            assert!(cx.find(&nested).is_some(), "{nested} touch {touch}");
        }
        cx.frame_bytes();
    }
}

/// The reader's offset landing after the rows moves the day dividers onto
/// the reader's midnights without a refresh.
#[test]
fn an_offset_landing_late_moves_the_day_dividers() {
    let (mut cx, view) = opened();
    // 24 Sep 2026, 13:00 and 16:00 UTC: one UTC day, two in Seoul
    let afternoon = 1_790_254_800_000;
    let evening = afternoon + 3 * 3_600_000;
    cx.update(&view, |chat, _, cx| {
        let messages = chat.room.as_mut().unwrap().messages.ready_mut().unwrap();
        for (seq, time) in [(3, afternoon), (4, evening)] {
            let mut late = row(seq, 7, "late");
            late.time = time;
            messages.push(late);
        }
        chat.watch(cx);
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.find("chat-day-m3").is_some());
    assert!(cx.find("chat-day-m4").is_none(), "one UTC day");
    cx.simulate_offset(540);
    assert!(
        cx.find("chat-day-m4").is_some(),
        "Seoul's midnight falls between"
    );
    assert!(cx.has_text("25 Sep 2026"));
}

// A table and a heading typed into a message draw as the shared ones (the
// markdown crate's), the table's marks kept and its separator gone, and the
// line after the table stays a paragraph.
#[test]
fn a_typed_table_and_heading_draw_as_the_shared_ones() {
    let (mut cx, view) = opened();
    let text =
        "## Footprint\n| share | idle |\n|---|---|\n| **total** | 104.8 |\n| heap | 30.9 |\nafter";
    cx.update(&view, |chat, _, cx| {
        let mut table = parsed_row(3, 7, text);
        table.message_id = "table".into();
        let room = chat.room.as_mut().unwrap();
        room.messages.ready_mut().unwrap().push(table);
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(
        cx.find("chat-message-table-block-0-h").is_some(),
        "{:?}",
        cx.texts()
    );
    assert!(cx.find("chat-message-table-block-1-table").is_some());
    let Some(wire::Node::RichText { text, runs, .. }) = cx.find("chat-message-table-block-1-1-0")
    else {
        panic!("a body cell is one rich text node");
    };
    assert_eq!(text, "total");
    let wire::RichTextRuns::Highlights(highlights) = runs else {
        panic!("the cell's marks are highlight ranges");
    };
    assert!(highlights[0].1.font_weight.is_some(), "total stays bold");
    assert!(cx.has_text("30.9") && !cx.has_text("|---|---|"));
    assert!(cx.find("chat-message-table-block-5").is_some());
}

#[test]
fn every_link_on_this_chain_draws_its_line_and_its_embed_under_it() {
    let (mut cx, view) = opened();
    let page = "duck://testnet-0a1b2c3d/files/shared/artifacts/plan.html";
    let blob = format!("duck://testnet-0a1b2c3d/blobs/{}", "ab".repeat(32));
    let lines = [
        page.to_owned(),
        format!("see {page} here"),
        blob.clone(),
        "duck://testnet-0a1b2c3d/files/shared/notes.md".to_owned(),
        "duck://testnet-0a1b2c3e/files/shared/artifacts/plan.html".to_owned(),
        format!("[The plan]({page})"),
        "duck://testnet-0a1b2c3d/blobs/abab".to_owned(),
    ];
    cx.update(&view, |chat, _, cx| {
        let mut pages = parsed_row(3, 7, &lines.join("\n"));
        pages.message_id = "pages".into();
        let room = chat.room.as_mut().unwrap();
        room.messages.ready_mut().unwrap().push(pages);
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    let drawn: Vec<Option<String>> = (0..lines.len())
        .map(|index| {
            unfolded(
                &mut cx,
                &format!("chat-message-pages-block-{index}-embed-0"),
            )
        })
        .collect();
    assert_eq!(
        drawn,
        [
            Some(page.to_owned()),
            Some(page.to_owned()),
            Some(blob),
            Some("duck://testnet-0a1b2c3d/files/shared/notes.md".to_owned()),
            None,
            Some(page.to_owned()),
            Some("duck://testnet-0a1b2c3d/blobs/abab".to_owned()),
        ]
    );
    assert!(
        (0..lines.len()).all(|index| cx
            .find(&format!("chat-message-pages-block-{index}"))
            .is_some()),
        "each line still draws as its text"
    );
}

#[test]
fn a_page_link_another_network_sends_stays_a_link_and_ours_draws_the_page() {
    let (mut cx, view) = opened();
    let page = "duck://testnet-0a1b2c3d/files/shared/artifacts/plan.html";
    cx.update(&view, |chat, _, cx| {
        let ours = MsgRow {
            message_id: "ours".into(),
            ..parsed_row(3, 7, page)
        };
        let theirs = MsgRow {
            message_id: "theirs".into(),
            author: Principal::Account(chat::FOREIGN | 7),
            ..parsed_row(4, 7, page)
        };
        let room = chat.room.as_mut().unwrap();
        room.messages.ready_mut().unwrap().extend([ours, theirs]);
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(
        unfolded(&mut cx, "chat-message-ours-block-0-embed-0"),
        Some(page.to_owned())
    );
    assert_eq!(
        unfolded(&mut cx, "chat-message-theirs-block-0-embed-0"),
        None
    );
    assert!(cx.find("chat-message-theirs-block-0").is_some());
}

// `CHAT_SCREEN_EXPORT=1` writes a room holding a typed table, a heading and
// a fenced block for the app's node-less renderer, as the desktop draws it.
#[test]
fn export_markdown_screens() {
    let Some(out) = ::view::testing::screens("CHAT_SCREEN_EXPORT", "chat/fixtures") else {
        return;
    };
    let (mut cx, view) = opened();
    cx.update(&view, |chat, _, cx| {
        let room = chat.room.as_mut().unwrap();
        room.messages = super::ready(vec![parsed_row(1, 7, TYPED_TABLE)]);
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    std::fs::write(
        out.join("markdown-desktop.json"),
        serde_json::to_vec(&cx.whole_frame()).unwrap(),
    )
    .unwrap();
    let (width, height) = cx.viewport();
    let listed = serde_json::json!([{ "name": "markdown-desktop", "width": width as u32, "height": height as u32, "theme": "light" }]);
    std::fs::write(
        out.join("markdown-desktop-manifest.json"),
        serde_json::to_vec_pretty(&listed).unwrap(),
    )
    .unwrap();
}

#[test]
fn a_notice_draws_as_one_line_naming_whom_it_is_for() {
    let (mut cx, view) = opened();
    let notice = conversations::Notice {
        kind: "pod".into(),
        group: "builds-1".into(),
        subject: "pod builds-1".into(),
        link: Some("https://pods.example/builds-1".into()),
        status: conversations::message::Status::Failed,
        detail: "exit code 1".into(),
        concerns: vec![8],
    };
    cx.update(&view, |chat, _, cx| {
        let room = chat.room.as_mut().unwrap();
        room.messages.ready_mut().unwrap().push(MsgRow {
            root_key: ::chat::room("general").key(),
            seq: 3,
            message_id: "notice".into(),
            height: 2,
            blocks: vec![conversations::Block::Notice(notice)],
            ..MsgRow::by(Principal::Account(7))
        });
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.find("chat-message-notice-block-0-notice").is_some());
    assert!(cx.has_text("●"));
    let key = "chat-message-notice-block-0";
    let Some(wire::Node::RichText {
        text,
        clickable_ranges,
        ..
    }) = cx.find(key)
    else {
        panic!("the notice is one rich text node");
    };
    assert_eq!(text, "pod builds-1 failed — exit code 1 · for @reviewer");
    assert_eq!(clickable_ranges.len(), 2);
    cx.simulate_rich_click(key, 0);
    super::peek::open_the_preview(&mut cx);
    cx.simulate_rich_click(key, 1);
    let opened = cx.host().requests::<view::methods::LinkOpen>();
    assert_eq!(
        opened[opened.len().saturating_sub(2)..],
        [
            "https://pods.example/builds-1",
            "duck://testnet-0a1b2c3d/identity/8"
        ]
    );
}

#[test]
fn a_notices_path_link_opens_on_the_sessions_own_chain() {
    let (mut cx, view) = opened();
    let notice = conversations::Notice {
        kind: "change".into(),
        group: "merged programs 213".into(),
        subject: "programs #213: Fix".into(),
        link: Some("forge/programs/213".into()),
        status: conversations::message::Status::Passed,
        detail: "merged into dev".into(),
        concerns: vec![8],
    };
    cx.update(&view, |chat, _, cx| {
        let room = chat.room.as_mut().unwrap();
        room.messages.ready_mut().unwrap().push(MsgRow {
            root_key: ::chat::room("general").key(),
            seq: 3,
            message_id: "notice".into(),
            height: 2,
            blocks: vec![conversations::Block::Notice(notice)],
            ..MsgRow::by(Principal::Account(9))
        });
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    let key = "chat-message-notice-block-0";
    let Some(wire::Node::RichText {
        clickable_ranges, ..
    }) = cx.find(key)
    else {
        panic!("the notice is one rich text node");
    };
    assert_eq!(clickable_ranges.len(), 2);
    cx.simulate_rich_click(key, 0);
    super::peek::open_the_preview(&mut cx);
    let opened = cx.host().requests::<view::methods::LinkOpen>();
    assert_eq!(
        opened[opened.len().saturating_sub(1)..],
        ["duck://testnet-0a1b2c3d/forge/programs/213"]
    );
}

#[test]
fn a_page_link_draws_as_a_card_that_unfolds_inline_up_to_a_third_of_the_pane() {
    let (mut cx, view) = opened();
    let page = "duck://testnet-0a1b2c3d/files/shared/artifacts/plan.html";
    cx.update(&view, |chat, _, cx| {
        let linked = MsgRow {
            message_id: "linked".into(),
            ..parsed_row(3, 7, page)
        };
        let room = chat.room.as_mut().unwrap();
        room.messages.ready_mut().unwrap().push(linked);
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    let id = "chat-message-linked-block-0-embed-0";
    let (unfold, open) = (format!("{id}-unfold"), format!("{id}-open"));
    assert!(
        cx.find(&format!("{id}-card")).is_some(),
        "the link draws as its card"
    );
    assert!(cx.find(id).is_none(), "no frame until the card unfolds");
    cx.simulate_click(&unfold);
    cx.run_until_parked();
    assert!(matches!(cx.find(id), Some(wire::Node::Embed { link, .. }) if link == page));
    let pane = view.read(|chat| {
        let placed = chat.layout.pane.as_ref().map(|pane| pane.height);
        placed.unwrap_or(chat.layout.viewport.1)
    });
    let frame = cx.style(id);
    assert_eq!(frame.max_size.height, Some(px(pane / 3.).into()));
    assert_eq!(
        frame.size.height, None,
        "the frame is as tall as what it shows"
    );
    let Some(wire::Node::Embed { given, .. }) = cx.find(id) else {
        panic!("the unfolded card is an embed");
    };
    assert!(
        view::Given::of(given).inline,
        "it asks the view it opens to show what the link names"
    );
    cx.simulate_click(&unfold);
    cx.run_until_parked();
    assert!(cx.find(id).is_none(), "the chevron folds it again");
    cx.simulate_click(&open);
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<view::methods::LinkPane>().len(),
        1,
        "the open button opens the link in a pane"
    );
}

#[test]
fn a_card_for_linked_text_is_titled_by_the_page_label_once_it_lands() {
    let (mut cx, view) = opened();
    let page = "duck://testnet-0a1b2c3d/files/shared/artifacts/plan.html";
    let file_schema = borsh::to_vec(&::program::schema::interface::<files::Files>()).unwrap();
    cx.host().handle::<Ask<programs::Programs>>(|query| {
        let programs::Query::Program(name) = query else {
            panic!("program lookup")
        };
        Ok(programs::Reply::Program {
            height: 1,
            entry: Some(programs::Entry {
                code: abi::BlobId::Sha256([42; 32]),
                program: name,
                params: vec![],
            }),
        })
    });
    cx.host().handle::<view::methods::BlobSection>(move |_| {
        let section = Some(file_schema.clone());
        Ok(Some(view::methods::Sectioned { section }))
    });
    cx.host().handle::<Ask<files::Files>>(|query| {
        let files::Query::LinkPreviews(ask) = query else {
            panic!("file previews")
        };
        Ok(files::Reply::LinkPreviews(files::PageResponse {
            height: 1,
            items: (ask.paths.into_iter())
                .map(|path| (path, Some("The plan".into())))
                .collect(),
            next: None,
        }))
    });
    cx.update(&view, |chat, _, cx| {
        let linked = MsgRow {
            message_id: "linked".into(),
            ..parsed_row(3, 7, &format!("see [the spec]({page})"))
        };
        let room = chat.room.as_mut().unwrap();
        room.messages.ready_mut().unwrap().push(linked);
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(
        cx.find("chat-message-linked-block-0-embed-0-card")
            .is_some(),
        "linked text draws its page as a card"
    );
    assert!(
        cx.texts().iter().any(|text| text == "The plan"),
        "the page's label titles the card"
    );
}

fn keyed<'a>(node: &'a wire::Node, key: &str) -> Option<&'a wire::Node> {
    if node.key() == Some(key) {
        return Some(node);
    }
    node.children().iter().find_map(|child| keyed(child, key))
}

pub(super) fn a_code_block_opens_on_its_panel_unless_it_names_a_language(
    cx: &mut TestAppContext,
    view: &Entity<Chat>,
) {
    let bare = "```\nlet a = 1;\n```";
    let named = "```rust\nlet a = 1;\n```";
    cx.update(view, |chat, _, cx| {
        let room = chat.room.as_mut().expect("a room is open");
        room.messages = ready(vec![parsed_row(1, 7, bare), parsed_row(2, 7, named)]);
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    let first = |cx: &TestAppContext, block: &str| {
        let found = cx.find(block).unwrap_or_else(|| panic!("{block} is drawn"));
        found
            .children()
            .first()
            .cloned()
            .expect("the block draws something")
    };
    let bare_first = first(cx, "chat-message-m1-block-0");
    assert!(
        keyed(&bare_first, "chat-message-m1-block-0-code").is_some(),
        "a block naming no language opens on its panel, with Copy on the panel: {bare_first:?}"
    );
    let panel = keyed(&bare_first, "chat-message-m1-block-0-panel").expect("the panel");
    let parts: Vec<_> = panel.children().iter().map(|part| part.key()).collect();
    assert_eq!(
        parts.first().copied().flatten(),
        Some("chat-message-m1-block-0-code"),
        "the code scrolls in a box of its own"
    );
    assert!(
        keyed(&panel.children()[0], "chat-message-m1-block-0-copy").is_none(),
        "Copy is not in the box that scrolls"
    );
    assert!(
        panel.children()[1..]
            .iter()
            .any(|part| keyed(part, "chat-message-m1-block-0-copy").is_some()),
        "Copy stands beside the scrolling code in the panel, so it covers none of it: {parts:?}"
    );
    let named_first = first(cx, "chat-message-m2-block-0");
    assert!(
        keyed(&named_first, "chat-message-m2-block-0-code").is_none(),
        "a named block says its language above the panel: {named_first:?}"
    );
}

#[test]
fn a_code_block_naming_no_language_opens_on_its_panel_on_a_desk() {
    let (mut cx, view) = opened();
    a_code_block_opens_on_its_panel_unless_it_names_a_language(&mut cx, &view);
}
