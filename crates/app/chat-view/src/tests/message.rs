use super::*;
use std::cell::RefCell;
use std::rc::Rc;
use view::{StyleRefinement, Styled};

#[test]
fn the_action_strip_hangs_over_the_rows_top_and_the_host_shows_it_under_the_pointer() {
    let (mut cx, _view) = opened();
    let visible = StyleRefinement::default().visible().visibility;
    let strip = cx.interactivity("chat-message-m1-actions").clone();
    assert!(
        strip.block_mouse_except_scroll && !strip.occlude,
        "the strip blocks the row above its overhang and lets the wheel through"
    );
    assert!(
        strip.on_hover.is_some(),
        "the strip says when the pointer is on it"
    );
    let shown = strip.group_hover.expect("the row's hover shows the strip");
    assert_eq!(shown.group.to_string(), "chat-message-m1-row");
    assert_eq!(cx.styles()[shown.style].visibility, visible);
    assert_eq!(
        cx.styles()[shown.style].display,
        None,
        "the pointer changes how it looks, never its layout"
    );
    let kept = strip.hover.expect("the strip's own hover keeps it");
    assert_eq!(
        cx.styles()[kept].visibility,
        visible,
        "the strip stays under the pointer"
    );
    assert_eq!(cx.styles()[kept].display, None);
    let group = cx.interactivity("chat-message-m1-row").group.clone();
    assert_eq!(
        group.map(|group| group.to_string()),
        Some("chat-message-m1-row".to_owned())
    );
    let body = cx.style("chat-message-m1-body");
    assert_eq!(
        body.padding.top,
        Some(design::rem(8.).into()),
        "the run's gap"
    );
    let card = cx.style("chat-message-m1-card");
    assert_eq!(
        card.padding.top,
        Some(design::rem(4.).into()),
        "the card hugs"
    );
    let style = cx.style("chat-message-m1-actions");
    assert_eq!(
        view::testing::drawn_px(style.inset.top),
        Some(8. - 13.),
        "half of its 26 over the card"
    );
    assert_eq!(
        style.display,
        StyleRefinement::default().flex().display,
        "laid out whether or not the pointer is on the row"
    );
    assert_eq!(
        style.visibility,
        StyleRefinement::default().invisible().visibility,
        "painted only while the pointer is on the row"
    );
    let raised = view::Theme::default().surface_raised;
    let ground = |cx: &TestAppContext| {
        cx.style("chat-message-m1-card")
            .background
            .as_ref()
            .and_then(|fill| fill.color())
            .and_then(|background| background.as_solid())
    };
    assert_ne!(ground(&cx), Some(raised), "at rest");
    let lit = (cx.interactivity("chat-message-m1-card").group_hover.clone())
        .expect("the card lights under the pointer");
    assert_eq!(lit.group.to_string(), "chat-message-m1-row");
    let lit = cx.styles()[lit.style].background.as_ref();
    assert_eq!(
        lit.and_then(|fill| fill.color())
            .and_then(|background| background.as_solid()),
        Some(raised)
    );
    cx.simulate_hover("chat-message-m1-row", true);
    assert!(!cx.reports().is_empty(), "the view hears the pointer");
    assert!(
        cx.reports().iter().all(|tick| !tick.rendered),
        "and draws nothing for it"
    );
    assert!(
        cx.find("chat-message-m1").unwrap().children().is_empty(),
        "native action clicks must not bubble through selection"
    );
    assert!(cx.find("chat-message-m1-thumbs-up").is_some());
}

fn fire(cx: &mut TestAppContext, view: &Entity<Chat>, mine: bool) {
    cx.update(view, |chat, _, cx| {
        chat.room.as_mut().unwrap().messages.ready_mut().unwrap()[0]
            .reactions
            .push(conversations::Reaction {
                emoji: "🔥".into(),
                count: 2,
                reacted_by_me: mine,
            });
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
}

pub(super) fn strip_hidden(cx: &TestAppContext, m: &str) -> bool {
    cx.style(&format!("chat-message-{m}-actions")).visibility
        == StyleRefinement::default().invisible().visibility
}

pub(super) fn hover(cx: &mut TestAppContext, view: &Entity<Chat>, seq: u64) {
    cx.update(view, |chat, _, cx| {
        chat.hovered = Some(crate::Hovered {
            key: (Pane::Timeline, seq),
            strip: false,
        });
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
}

#[test]
fn copy_range_keeps_its_distinct_message_plate() {
    let (mut cx, view) = opened();
    cx.update(&view, |chat, _, cx| {
        chat.copy = Some(CopyRange {
            pane: Pane::Timeline,
            anchor: 1,
            head: 2,
        });
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    let Some(wire::Node::Container(view::wire::ContainerNode { style, .. })) =
        cx.find("chat-message-m1-card")
    else {
        panic!("message card")
    };
    let style = &cx.styles()[*style];
    assert_eq!(
        style
            .background
            .as_ref()
            .and_then(|fill| fill.color())
            .and_then(|color| color.as_solid()),
        Some(view::Theme::light().surface_raised)
    );
}

#[test]
fn reaction_rows_keep_add_action_and_selected_accessibility() {
    let (mut cx, view) = opened();
    fire(&mut cx, &view, true);
    let Some(wire::Node::Container(view::wire::ContainerNode {
        interactivity: Some(interactivity),
        ..
    })) = cx.find("chat-message-m1-reaction-🔥")
    else {
        panic!("reaction pill")
    };
    assert_eq!(interactivity.aria.description.as_deref(), Some("2"));
    assert!(interactivity.aria.toggled.is_some());
    assert!(cx.find("chat-message-m1-reaction-add").is_some());
    cx.simulate_click("chat-message-m1-reaction-add");
    view.read(|chat| {
        assert!(
            chat.menu
                .as_ref()
                .is_some_and(|menu| menu.mode == Mode::Reactions && menu.seq == 1)
        )
    });
}

#[test]
fn a_reaction_chip_is_named_by_its_emoji_whether_toggled_or_not() {
    let (mut cx, view) = opened();
    cx.update(&view, |chat, _, cx| {
        let rows = chat.room.as_mut().unwrap().messages.ready_mut().unwrap();
        for (row, mine) in rows.iter_mut().zip([true, false]) {
            row.reactions.push(conversations::Reaction {
                emoji: "👍".into(),
                count: 1,
                reacted_by_me: mine,
            });
        }
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    hover(&mut cx, &view, 1);
    let aria = |key: &str| match cx.find(key) {
        Some(wire::Node::Container(view::wire::ContainerNode {
            interactivity: Some(interactivity),
            ..
        })) => interactivity.aria.clone(),
        _ => panic!("{key} is a container"),
    };
    let (on, off) = (
        aria("chat-message-m1-reaction-👍"),
        aria("chat-message-m2-reaction-👍"),
    );
    assert_eq!(off.label, on.label, "one name, toggled or not");
    assert_eq!(on.label.as_deref(), Some("👍 reaction"));
    assert_eq!(on.toggled, Some(true.into()));
    assert_eq!(off.toggled, Some(false.into()));
    assert_eq!(
        aria("chat-message-m1-reaction-add").label.as_deref(),
        Some("Add reaction")
    );
    assert_eq!(
        aria("chat-message-m1-thumbs-up").label.as_deref(),
        Some("React with 👍")
    );
}

#[test]
fn a_reaction_chip_names_who_chose_it() {
    let (mut cx, view) = opened();
    cx.update(&view, |chat, _, cx| {
        let room = chat.room.as_mut().unwrap();
        room.messages.ready_mut().unwrap()[0]
            .reactions
            .push(conversations::Reaction {
                emoji: "👍".into(),
                count: 2,
                reacted_by_me: true,
            });
        room.read_marks(cx);
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    let Some(wire::Node::Container(view::wire::ContainerNode {
        interactivity: Some(chip),
        ..
    })) = cx.find("chat-message-m1-reaction-👍")
    else {
        panic!("the chip is a container");
    };
    assert_eq!(chip.aria.description.as_deref(), Some("2: eddy, ada"));
    assert!(chip.tooltip.is_some(), "the names show on hover");
}

#[test]
fn landed_rows_read_who_reacted_and_a_block_reads_them_again() {
    let who = Rc::new(RefCell::new(vec![Principal::Account(7)]));
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    let by = who.clone();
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
                    let mut row = row(1, 7, "hello");
                    row.reactions = vec![conversations::Reaction {
                        emoji: "👍".into(),
                        count: 1,
                        reacted_by_me: false,
                    }];
                    Answer::Talk(conversations::Reply::Roots(page(vec![row])))
                }
                Asked::Talk(conversations::Query::MessagesAroundAt {
                    at:
                        conversations::Address {
                            resource: conversations::Resource { id: channel_id, .. },
                            ..
                        },
                    ..
                }) if channel_id == "general" => {
                    let mut row = row(1, 7, "hello");
                    row.reactions = vec![conversations::Reaction {
                        emoji: "👍".into(),
                        count: 1,
                        reacted_by_me: false,
                    }];
                    Answer::Talk(conversations::Reply::Messages(vec![row]))
                }
                Asked::Talk(conversations::Query::Reactors { seqs, .. }) => {
                    Answer::Talk(conversations::Reply::Reactors(
                        seqs.into_iter()
                            .map(|seq| conversations::ReactedBy {
                                seq,
                                emoji: "👍".into(),
                                by: by.borrow().clone(),
                            })
                            .collect(),
                    ))
                }
                query => chat_reply(query),
            })
        }),
    );
    cx.open::<Chat>();
    seat(&mut cx);
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    let names = |cx: &TestAppContext| match cx.find("chat-message-m1-reaction-👍") {
        Some(wire::Node::Container(view::wire::ContainerNode {
            interactivity: Some(chip),
            ..
        })) => chip.aria.description.clone(),
        _ => panic!("the chip is a container"),
    };
    assert_eq!(names(&cx).as_deref(), Some("1: eddy"));
    *who.borrow_mut() = vec![Principal::Account(10)];
    let general = ::chat::room("general").key();
    cx.host()
        .stream::<Changes<::conversations::Conversations>>()
        .send(block(
            4,
            vec![
                conversations::tables::MESSAGES.key(&(general.clone(), 1u64)),
                conversations::tables::REACTIONS.key(&(
                    general,
                    1u64,
                    "👍".to_owned(),
                    Principal::Account(10),
                )),
            ],
        ));
    cx.run_until_parked();
    assert_eq!(names(&cx).as_deref(), Some("1: ada"));
}

#[test]
fn the_small_press_targets_are_at_least_24_px_each_way() {
    use view::px;
    let (mut cx, view) = opened();
    fire(&mut cx, &view, true);
    let style = |key: &str| cx.style(key).clone();
    let floor = |key: &str| {
        let style = style(key);
        (style.min_size.width, style.min_size.height)
    };
    assert_eq!(
        floor("chat-message-m1-height"),
        (Some(design::rem(24.).into()), Some(design::rem(24.).into()))
    );
    for key in [
        "chat-message-m1-reaction-🔥",
        "chat-message-m1-reaction-add",
    ] {
        let style = style(key);
        assert_eq!(
            (style.min_size.width, style.size.height),
            (Some(px(24.).into()), Some(px(24.).into())),
            "{key}"
        );
    }
    home(&mut cx, &view);
    let floor = cx.style("chat-sidebar-new-channel").min_size.clone();
    assert_eq!(
        (floor.width, floor.height),
        (Some(px(24.).into()), Some(px(24.).into()))
    );
}

#[test]
fn the_strip_and_the_glyph_buttons_are_at_least_24_px_each_way() {
    use view::{design, px};
    let (mut cx, view) = opened();
    cx.update(&view, |chat, _, cx| {
        chat.search.draft.reset("hello");
        chat.confirmation = "Saved".into();
        chat.hovered = Some(crate::Hovered {
            key: (Pane::Timeline, 1),
            strip: false,
        });
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    let style = |key: &str| cx.style(key).clone();
    assert!(design::size::ROW.to_pixels(cx.rem_size()) >= px(24.));
    for key in ["thread", "thumbs-up", "react", "more"] {
        let style = style(&format!("chat-message-m1-{key}"));
        assert_eq!(
            (style.size.width, style.size.height),
            (Some(design::size::ROW.into()), Some(px(24.).into())),
            "{key}"
        );
    }
    let dismiss = style("chat-room-confirmation-dismiss");
    assert_eq!(
        (dismiss.min_size.width, dismiss.min_size.height),
        (Some(design::rem(24.).into()), Some(design::rem(24.).into()))
    );
    home(&mut cx, &view);
    let clear = cx.style("chat-sidebar-clear-search").min_size.clone();
    assert_eq!(
        (clear.width, clear.height),
        (Some(design::rem(24.).into()), Some(design::rem(24.).into()))
    );
}

#[test]
fn thread_root_uses_reply_count_as_a_separator() {
    let (mut cx, view) = opened();
    cx.update(&view, |chat, _, cx| {
        let room = chat.room.as_mut().unwrap();
        room.messages.ready_mut().unwrap()[0].reply_count = 2;
        room.threads.insert(
            1,
            Thread {
                root: 1,
                replies: Loadable::Ready(Default::default()),
                ..Thread::default()
            },
        );
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.find("chat-message-m1-reply-separator").is_some());
    assert!(cx.has_text("2 replies"));
}

#[test]
fn replies_read_as_a_button() {
    let (mut cx, view) = opened();
    cx.update(&view, |chat, _, cx| {
        if let Some(Loadable::Ready(rows) | Loadable::Reloading(rows, _)) =
            chat.room.as_mut().map(|room| &mut room.messages)
        {
            rows[0].reply_count = 3;
        }
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    let Some(wire::Node::Container(view::wire::ContainerNode {
        style,
        interactivity: Some(interactivity),
        ..
    })) = cx.find("chat-message-m1-replies")
    else {
        panic!("replies button")
    };
    let style = &cx.styles()[*style];
    assert_eq!(interactivity.role, Some(view::Role::Button));
    assert!(!interactivity.focusable && interactivity.hover.is_some());
    assert_eq!(style.mouse_cursor, Some(view::CursorStyle::PointingHand));
    assert!(cx.has_text("Open thread →"));
    cx.simulate_click("chat-message-m1-replies");
    view.read(|chat| {
        assert_eq!(
            chat.room.as_ref().unwrap().threads.keys().next().copied(),
            Some(1)
        );
    });
}

#[test]
fn an_arrow_on_the_rail_jumps_the_list_to_the_next_section() {
    let (mut cx, view) = opened();
    hover(&mut cx, &view, 1);
    cx.simulate_click("chat-message-m1-react");
    let tabs = cx.interactivity("chat-reaction-tabs");
    assert_eq!(tabs.role, Some(view::Role::TabList));
    assert!(tabs.focusable && tabs.tab_stop == Some(true));
    let recent = cx.interactivity("chat-reaction-tab-Recent");
    assert!(!recent.focusable);
    assert!(recent.aria.active_descendant);
    cx.simulate_focus("chat-reaction-tabs");
    for _ in 0..3 {
        cx.simulate_key_down("chat-reaction-tabs", "down");
    }
    let waving = emoji::SECTIONS[1].emoji[0].as_str();
    assert!(
        cx.find(&format!("chat-reaction-People-{waving}")).is_some(),
        "the list is at People"
    );
    let people = cx.interactivity("chat-reaction-tab-People");
    assert_eq!(people.aria.selected, Some(true));
    assert!(people.aria.active_descendant);
    cx.simulate_click("chat-reaction-tab-Flags");
    assert!(
        cx.find("chat-reaction-Flags-🏁").is_some(),
        "the last section is a press away"
    );
}

#[test]
fn the_picker_searches_and_enter_picks_the_first_match() {
    let (mut cx, view) = opened();
    hover(&mut cx, &view, 1);
    cx.simulate_click("chat-message-m1-react");
    assert!(
        cx.find("chat-reaction-recent-🔥").is_some(),
        "the recent row"
    );
    assert!(
        cx.find("chat-reaction-Smileys-😀").is_some(),
        "the first section"
    );
    let food = emoji::SECTIONS[3].emoji[0].as_str();
    cx.simulate_click("chat-reaction-tab-Food");
    assert!(cx.find(&format!("chat-reaction-Food-{food}")).is_some());
    let focus = ui::menu::focus_key(Pane::Timeline, Mode::Reactions);
    cx.simulate_input(&focus, "duck");
    assert!(cx.has_text("1 match for “duck”"), "{:?}", cx.texts());
    assert!(cx.find("chat-reaction-results-🦆").is_some());
    assert!(
        cx.has_text(":duck:") && cx.has_text("Nature"),
        "the footer names it"
    );
    cx.simulate_submit(&focus);
    cx.run_until_parked();
    assert!(
        cx.host()
            .requests::<Submit<::conversations::Conversations>>()
            .iter()
            .any(
                |op| matches!(op, conversations::Op::React { emoji, on: true, .. } if emoji == "🦆")
            )
    );
    view.read(|chat| {
        assert!(chat.menu.is_none());
        assert_eq!(chat.recent_emoji.first().map(String::as_str), Some("🦆"));
    });
}

#[test]
fn the_timeline_is_a_grid_whose_arrows_walk_messages_and_their_controls() {
    let (mut cx, view) = opened();
    fire(&mut cx, &view, false);
    let grid = cx.interactivity("chat-message-list");
    assert_eq!(grid.role, Some(view::Role::Grid));
    assert!(grid.focusable && grid.tab_stop == Some(true));
    let newest = cx.interactivity("chat-message-m2");
    assert_eq!(newest.role, Some(view::Role::GridCell));
    assert!(newest.aria.active_descendant, "the newest message on entry");
    assert!(!newest.focusable && newest.on_click.is_some());
    let row = cx.interactivity("chat-message-m2-row");
    assert_eq!(row.role, Some(view::Role::Row));
    assert!(!row.focusable && !row.aria.active_descendant && row.on_click.is_none());
    assert!(
        row.aria
            .label
            .as_deref()
            .is_some_and(|label| label.starts_with("Select message, shows its actions:"))
    );

    cx.simulate_focus("chat-message-list");
    cx.simulate_key_down("chat-message-list", "up");
    assert!(cx.interactivity("chat-message-m1").aria.active_descendant);
    assert!(!super::room::claims(&cx, "chat-message-m2"));
    let Some(wire::Node::List { commands, .. }) = cx
        .find("chat-message-list")
        .and_then(|grid| grid.children().first())
    else {
        panic!("the grid holds the list");
    };
    assert!(
        commands
            .iter()
            .any(|command| matches!(command, wire::ListCommand::ScrollToRevealItem(1))),
        "the list reveals the message (after the intro row) before it claims: {commands:?}"
    );

    cx.simulate_key_down("chat-message-list", "right");
    let avatar = cx.interactivity("chat-message-m1-avatar");
    assert_eq!(avatar.role, Some(view::Role::Button));
    assert!(avatar.aria.active_descendant && !avatar.focusable);
    cx.simulate_key_down("chat-message-list", "right");
    let link = cx.interactivity("chat-message-m1-height");
    assert_eq!(link.role, Some(view::Role::Link));
    assert!(link.aria.active_descendant && !link.focusable);
    let cell = cx.interactivity("chat-message-m1-height-cell");
    assert_eq!(cell.role, Some(view::Role::GridCell));
    assert!(
        !cell.aria.active_descendant,
        "the control claims, not its cell"
    );
    cx.simulate_key_down("chat-message-list", "right");
    let chip = cx.interactivity("chat-message-m1-reaction-🔥");
    assert_eq!(chip.role, Some(view::Role::Button));
    assert!(chip.aria.active_descendant && !chip.focusable);
    assert!(!cx.interactivity("chat-message-m1").aria.active_descendant);
    cx.simulate_key_down("chat-message-list", "enter");
    cx.run_until_parked();
    assert!(
        cx.host()
            .requests::<Submit<::conversations::Conversations>>()
            .iter()
            .any(|op| matches!(op, conversations::Op::React { emoji, seq: 1, on: true, .. } if emoji == "🔥"))
    );
    cx.simulate_key_down("chat-message-list", "home");
    assert!(cx.interactivity("chat-message-m1").aria.active_descendant);
    assert!(strip_hidden(&cx, "m1"));
    cx.simulate_key_down("chat-message-list", "enter");
    view.read(|chat| {
        let menu = chat.menu.as_ref().expect("the message is chosen");
        assert_eq!((menu.seq, menu.mode), (1, Mode::Toolbar));
    });
    assert!(!strip_hidden(&cx, "m1"));
    cx.simulate_key_down("chat-message-list", "end");
    assert!(
        cx.interactivity("chat-message-m1-more")
            .aria
            .active_descendant
    );
    let strip = cx.find("chat-message-m1-actions").expect("the strip");
    assert!(strip.children().iter().all(|cell| {
        cell.interactivity()
            .is_some_and(|cell| cell.role == Some(view::Role::GridCell))
            && cell.children().len() == 1
    }));
    assert!(
        cx.find("chat-message-m1-body")
            .expect("the row's body")
            .children()
            .iter()
            .any(|child| child.key() == Some("chat-message-m1-actions")),
        "the strip sits beside the card, not in it"
    );
    cx.simulate_key_down("chat-message-list", "enter");
    view.read(|chat| {
        let menu = chat.menu.as_ref().expect("the menu opened");
        assert_eq!(menu.mode, Mode::More);
        assert_eq!(
            menu.at,
            chat.key_spot(Pane::Timeline),
            "a key opens it at the list's spot"
        );
    });
}

#[test]
fn a_reaction_chip_is_its_own_cell_of_the_row() {
    let (mut cx, view) = opened();
    let fire = || conversations::Reaction {
        emoji: "🔥".into(),
        count: 2,
        reacted_by_me: false,
    };
    cx.update(&view, |chat, _, cx| {
        let room = chat.room.as_mut().unwrap();
        let rows = room.messages.ready_mut().unwrap();
        rows[0].reactions.push(fire());
        rows[0].reply_count = 1;
        room.threads.insert(
            1,
            Thread {
                root: 1,
                replies: super::ready(vec![MsgRow {
                    thread: Some(1),
                    reactions: vec![fire()],
                    ..row(3, 8, "a reply")
                }]),
                ..Thread::default()
            },
        );
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    fn is_cell(node: &wire::Node) -> bool {
        node.interactivity()
            .is_some_and(|node| node.role == Some(view::Role::GridCell))
    }
    fn holds(node: &wire::Node, key: &str) -> bool {
        node.children()
            .iter()
            .any(|child| child.key() == Some(key) || holds(child, key))
    }
    fn cells(node: &wire::Node, inside: bool, found: &mut Vec<String>) -> bool {
        let cell = is_cell(node);
        if cell {
            found.push(node.key().unwrap_or_default().to_owned());
        }
        let nested = cell && inside;
        node.children().iter().fold(nested, |nested, child| {
            cells(child, inside || cell, found) || nested
        })
    }
    for (m, pane) in [("m1", "timeline"), ("m3", "thread")] {
        let chip = format!("chat-message-{m}-reaction-🔥");
        let cell = cx.find(&format!("{chip}-cell")).expect("the chip's cell");
        assert!(is_cell(cell), "{pane}");
        assert_eq!(
            cell.children()
                .iter()
                .map(wire::Node::key)
                .collect::<Vec<_>>(),
            [Some(chip.as_str())],
            "{pane}: the chip, alone in its cell"
        );
        let message = cx.find(&format!("chat-message-{m}")).unwrap();
        assert!(is_cell(message) && message.children().is_empty(), "{pane}");
        let wire::Node::Container(view::wire::ContainerNode { style, .. }) = message else {
            panic!("{pane}: the message's cell")
        };
        let style = &cx.styles()[*style];
        assert_eq!(
            style.position,
            StyleRefinement::default().absolute().position,
            "{pane}"
        );
        assert_eq!(
            style.inset,
            StyleRefinement::default().inset_0().inset,
            "{pane}"
        );
        let row = cx.find(&format!("chat-message-{m}-row")).unwrap();
        let mut found = Vec::new();
        assert!(!cells(row, false, &mut found), "{pane}: a cell in a cell");
        assert!(found.contains(&format!("{chip}-cell")), "{pane}: {found:?}");
        assert!(holds(row, &chip), "{pane}");
    }
    let mut found = Vec::new();
    cells(cx.find("chat-message-m1-row").unwrap(), false, &mut found);
    assert_eq!(
        found,
        [
            "chat-message-m1",
            "chat-message-m1-avatar-cell",
            "chat-message-m1-height-cell",
            "chat-message-m1-reaction-🔥-cell",
            "chat-message-m1-reaction-add-cell",
            "chat-message-m1-replies-cell",
        ]
    );
    cx.simulate_click("chat-message-m1");
    view.read(|chat| {
        let menu = chat.menu.as_ref().expect("the message is chosen");
        assert_eq!(
            (menu.pane, menu.seq, menu.mode),
            (Pane::Timeline, 1, Mode::Toolbar)
        );
    });
    fn clickable(node: &wire::Node, found: &mut Vec<(String, bool)>) {
        if let Some(interactivity) = node.interactivity()
            && interactivity.on_click.is_some()
        {
            let key = node.key().unwrap_or_default().to_owned();
            found.push((key, interactivity.consumes_click));
        }
        node.children()
            .iter()
            .for_each(|child| clickable(child, found));
    }
    let mut found = Vec::new();
    clickable(cx.find("chat-message-m1-row").unwrap(), &mut found);
    let (card, controls): (Vec<_>, Vec<_>) = found
        .into_iter()
        .partition(|(key, _)| key == "chat-message-m1");
    assert_eq!(card, [("chat-message-m1".to_owned(), false)]);
    assert!(controls.len() >= 6, "{controls:?}");
    assert!(
        controls.iter().all(|(_, consumes)| *consumes),
        "{controls:?}"
    );
    cx.update(&view, |chat, _, cx| {
        let channels = chat.channels.ready_mut().unwrap();
        let general = channels
            .iter_mut()
            .find(|info| info.channel.id == "general");
        general.unwrap().channel.archived = true;
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    view.read(|chat| assert!(!chat.may_write()));
    let disabled = |id: &str| {
        let node = cx.find(id).and_then(wire::Node::interactivity);
        node.unwrap_or_else(|| panic!("{id}")).aria.disabled
    };
    for id in [
        "chat-message-m1-reaction-🔥-cell",
        "chat-message-m1-reaction-add-cell",
        "chat-message-m1-thumbs-up-cell",
        "chat-message-m1-react-cell",
        "chat-message-m3-reaction-🔥-cell",
        "chat-message-m3-reaction-add-cell",
    ] {
        assert_eq!(disabled(id), Some(true), "{id}");
    }
    for id in [
        "chat-message-m1",
        "chat-message-m1-height-cell",
        "chat-message-m1-replies-cell",
        "chat-message-m1-more-cell",
    ] {
        assert_eq!(disabled(id), None, "{id}");
    }
}

#[test]
fn enter_presses_no_control_of_a_row_not_drawn_since_the_cursor_moved() {
    let (mut cx, view) = opened();
    fire(&mut cx, &view, false);
    cx.simulate_focus("chat-message-list");
    cx.simulate_key_down("chat-message-list", "up");
    for _ in 0..3 {
        cx.simulate_key_down("chat-message-list", "right");
    }
    assert!(super::room::claims(&cx, "chat-message-m1-reaction-🔥"));
    cx.update(&view, |chat, _, _| {
        chat.timeline_cursor.controls_of = Some("m2".into());
    });
    cx.simulate_key_down("chat-message-list", "enter");
    cx.run_until_parked();
    let reacted = |cx: &TestAppContext| {
        cx.host()
            .requests::<Submit<::conversations::Conversations>>()
            .iter()
            .any(|op| matches!(op, conversations::Op::React { emoji, seq: 1, on: true, .. } if emoji == "🔥"))
    };
    assert!(!reacted(&cx), "a stale row's control is not pressed");
    cx.update(&view, |_, _, cx| cx.notify());
    cx.run_until_parked();
    cx.simulate_key_down("chat-message-list", "enter");
    cx.run_until_parked();
    assert!(reacted(&cx));
}

#[test]
fn arrows_walk_the_emoji_lines_past_the_heads_and_enter_adds_one() {
    let (mut cx, view) = opened();
    hover(&mut cx, &view, 1);
    cx.simulate_click("chat-message-m1-react");
    let grid = cx.interactivity("chat-reaction-grid");
    assert_eq!(grid.role, Some(view::Role::Grid));
    assert!(grid.focusable && grid.tab_stop == Some(true));
    let recent = view.read(|chat| chat.frequent_reactions());
    let smileys = &emoji::SECTIONS[0].emoji;
    let key = |section: &str, emoji: &str| format!("chat-reaction-{section}-{emoji}");
    let row = cx.find("chat-reaction-recent-row-0").unwrap().children();
    assert_eq!(row.len(), recent.len().min(10), "a line of ten");
    assert!(
        cx.interactivity(&key("recent", &recent[0]))
            .aria
            .active_descendant
    );
    let third = recent[2].clone();
    assert!(!cx.interactivity(&key("recent", &third)).focusable);
    cx.simulate_focus("chat-reaction-grid");
    cx.simulate_key_down("chat-reaction-grid", "right");
    cx.simulate_key_down("chat-reaction-grid", "right");
    assert!(
        cx.interactivity(&key("recent", &third))
            .aria
            .active_descendant
    );
    cx.simulate_key_down("chat-reaction-grid", "down");
    assert!(
        cx.interactivity(&key("Smileys", smileys[2].as_str()))
            .aria
            .active_descendant,
        "past the custom head and its note"
    );
    cx.simulate_key_down("chat-reaction-grid", "down");
    assert!(
        cx.interactivity(&key("Smileys", smileys[12].as_str()))
            .aria
            .active_descendant
    );
    cx.simulate_key_down("chat-reaction-grid", "up");
    cx.simulate_key_down("chat-reaction-grid", "up");
    cx.simulate_key_down("chat-reaction-grid", "enter");
    cx.run_until_parked();
    assert!(
        cx.host()
            .requests::<Submit<::conversations::Conversations>>()
            .iter()
            .any(|op| matches!(op, conversations::Op::React { emoji, seq: 1, on: true, .. } if *emoji == third))
    );
    view.read(|chat| assert!(chat.menu.is_none(), "a reaction closes the picker"));
}

#[test]
fn enter_acts_on_the_cell_the_redrawn_card_highlights() {
    let (mut cx, view) = opened();
    let reaction = |emoji: &str| conversations::Reaction {
        emoji: emoji.into(),
        count: 1,
        reacted_by_me: false,
    };
    let both = vec![reaction("👍"), reaction("🔥")];
    cx.update(&view, |chat, _, cx| {
        let room = chat.room.as_mut().unwrap();
        room.messages.ready_mut().unwrap()[0].reactions = both;
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    let fire = "chat-message-m1-reaction-🔥";
    cx.simulate_focus("chat-message-list");
    cx.simulate_key_down("chat-message-list", "up");
    let controls = 8;
    for _ in 0..controls {
        if cx.interactivity(fire).aria.active_descendant {
            break;
        }
        cx.simulate_key_down("chat-message-list", "right");
    }
    assert!(cx.interactivity(fire).aria.active_descendant);
    cx.update(&view, |chat, _, cx| {
        let room = chat.room.as_mut().unwrap();
        room.messages.ready_mut().unwrap()[0].reactions.remove(0);
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(!cx.interactivity(fire).aria.active_descendant);
    cx.simulate_key_down("chat-message-list", "enter");
    cx.run_until_parked();
    assert!(
        !cx.host()
            .requests::<Submit<::conversations::Conversations>>()
            .iter()
            .any(
                |op| matches!(op, conversations::Op::React { emoji, on: true, .. } if emoji == "🔥")
            ),
        "Enter takes the cell the card highlights now, not the old list's"
    );
}

#[test]
fn a_message_with_replies_still_offers_open_thread_on_its_strip() {
    let (mut cx, view) = opened();
    cx.update(&view, |chat, _, cx| {
        if let Some(Loadable::Ready(rows) | Loadable::Reloading(rows, _)) =
            chat.room.as_mut().map(|room| &mut room.messages)
        {
            rows[0].reply_count = 3;
        }
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.find("chat-message-m1-replies").is_some());
    cx.simulate_click("chat-message-m1-thread");
    cx.run_until_parked();
    view.read(|chat| {
        assert_eq!(
            chat.room.as_ref().unwrap().threads.keys().next().copied(),
            Some(1)
        )
    });
}
