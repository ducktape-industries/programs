//! Message menus, the reaction picker and the edit field.
use super::*;

#[test]
fn menus_and_dialogs_are_modal_overlays_with_dismiss_routes() {
    let (mut cx, view) = opened();
    message::hover(&mut cx, &view, 1);
    cx.simulate_click("chat-message-m1-more");
    assert!(matches!(
        cx.find("chat-menu-overlay"),
        Some(wire::Node::Overlay {
            label: Some(label),
            on_dismiss: Some(_),
            ..
        }) if label == "Message menu"
    ));

    cx.simulate_dismiss("chat-menu-overlay");
    view.read(|chat| assert!(chat.menu.is_none()));
    home(&mut cx, &view);
    cx.simulate_click("chat-sidebar-new-channel");
    assert!(matches!(
        cx.find("chat-create-overlay"),
        Some(wire::Node::Overlay {
            label: Some(label),
            on_dismiss: Some(_),
            ..
        }) if label == "Create channel"
    ));
    cx.simulate_dismiss("chat-create-overlay");
    view.read(|chat| assert!(chat.create.is_none()));
}

#[test]
fn a_clicked_message_is_let_go_by_a_press_anywhere_but_on_itself() {
    let (mut cx, view) = opened();
    let chosen = |view: &Entity<Chat>| {
        view.read(|chat| chat.menu.as_ref().map(|menu| (menu.seq, menu.mode)))
    };
    let down = || view::MouseDownEvent {
        button: view::MouseButton::Left,
        position: Default::default(),
        modifiers: Default::default(),
        click_count: 1,
        first_mouse: false,
    };
    message::hover(&mut cx, &view, 1);
    cx.simulate_click("chat-message-m1");
    cx.simulate_mouse_down("chat-message-m1", down());
    assert_eq!(
        chosen(&view),
        Some((1, Mode::Toolbar)),
        "a press on the clicked message is its own"
    );
    cx.simulate_click("chat-message-m1");
    assert_eq!(chosen(&view), None, "its second click lets it go");
    cx.simulate_click("chat-message-m1");
    cx.update(&view, |chat, _, cx| {
        chat.hovered = None;
        cx.notify();
    });
    cx.run_until_parked();
    cx.simulate_mouse_down("chat-root", down());
    assert_eq!(
        chosen(&view),
        None,
        "a press away from it lets it go whether or not its row is drawn"
    );
}

#[test]
fn a_chosen_message_lets_go_on_escape_a_press_elsewhere_or_an_arrow() {
    let (mut cx, view) = opened();
    let chosen = |view: &Entity<Chat>| {
        view.read(|chat| chat.menu.as_ref().map(|menu| (menu.seq, menu.mode)))
    };
    cx.simulate_click("chat-message-m1");
    assert_eq!(chosen(&view), Some((1, Mode::Toolbar)));
    assert!(cx.find("chat-message-m1-actions").is_some());
    assert!(
        !matches!(
            cx.find("chat-menu-overlay"),
            Some(wire::Node::Overlay { .. })
        ),
        "a chosen message opens no dialog"
    );
    let root = cx.interactivity("chat-root");
    assert!(root.on_key_down.is_some() && root.consumes_keys.contains(&"escape".into()));
    cx.simulate_key_down("chat-root", "escape");
    assert_eq!(chosen(&view), None);
    assert!(cx.find("chat-message-m1-actions").is_none());
    assert!(
        cx.interactivity("chat-root").consumes_keys.is_empty(),
        "with nothing to let go, Escape is the host's"
    );
    cx.simulate_click("chat-message-m1");
    assert_eq!(chosen(&view), Some((1, Mode::Toolbar)));
    let down = |shift| view::MouseDownEvent {
        button: view::MouseButton::Left,
        position: Default::default(),
        modifiers: view::Modifiers {
            shift,
            ..Default::default()
        },
        click_count: 1,
        first_mouse: false,
    };
    cx.simulate_mouse_down("chat-room-header", down(false));
    assert_eq!(chosen(&view), None);
    cx.simulate_click("chat-message-m1");
    cx.simulate_mouse_down("chat-message-m2", down(false));
    cx.simulate_click("chat-message-m2");
    assert_eq!(chosen(&view), Some((2, Mode::Toolbar)));
    cx.simulate_focus("chat-message-list");
    cx.simulate_key_down("chat-message-list", "up");
    assert_eq!(chosen(&view), None);
    cx.simulate_click("chat-message-m1");
    cx.simulate_mouse_down("chat-message-m2", down(true));
    assert_eq!(
        chosen(&view),
        Some((1, Mode::Toolbar)),
        "a shift press keeps it for the range"
    );
    let handler = cx.interactivity("chat-message-m2").on_click.unwrap();
    let button = |shift| wire::click::ButtonEvent {
        button: wire::click::MouseButton::Left,
        position: Default::default(),
        modifiers: view::Modifiers {
            shift,
            ..Default::default()
        },
        click_count: 1,
    };
    cx.simulate_event(wire::Event::Click {
        handler,
        event: wire::click::Click::Mouse {
            down: button(true),
            up: button(true),
            first_mouse: false,
        },
    });
    cx.run_until_parked();
    assert_eq!(chosen(&view), None);
    view.read(|chat| {
        let range = chat.copy.expect("the copy range");
        assert_eq!((range.anchor, range.head), (1, 2));
    });
    assert!(cx.has_text("2 messages selected"));
    cx.simulate_key_down("chat-message-list", "escape");
    view.read(|chat| assert!(chat.copy.is_none()));
    assert!(!cx.has_text("2 messages selected"));
}

#[test]
fn the_copy_range_copies_from_its_bar() {
    let (mut cx, view) = opened();
    let copied = std::rc::Rc::new(std::cell::RefCell::new(String::new()));
    let seen = copied.clone();
    cx.host()
        .handle::<view::methods::ClipboardWrite>(move |text| {
            *seen.borrow_mut() = text;
            Ok(())
        });
    cx.simulate_click("chat-message-m1");
    let shift = view::Modifiers {
        shift: true,
        ..Default::default()
    };
    let handler = cx.interactivity("chat-message-m2").on_click.unwrap();
    let button = wire::click::ButtonEvent {
        button: wire::click::MouseButton::Left,
        position: Default::default(),
        modifiers: shift,
        click_count: 1,
    };
    cx.simulate_event(wire::Event::Click {
        handler,
        event: wire::click::Click::Mouse {
            down: button.clone(),
            up: button,
            first_mouse: false,
        },
    });
    cx.run_until_parked();
    assert!(cx.has_text("2 messages selected"));
    cx.simulate_mouse_down(
        "chat-selection-copy",
        view::MouseDownEvent {
            button: view::MouseButton::Left,
            position: Default::default(),
            modifiers: Default::default(),
            click_count: 1,
            first_mouse: false,
        },
    );
    view.read(|chat| assert!(chat.copy.is_some(), "the press on Copy keeps the range"));
    cx.simulate_click("chat-selection-copy");
    cx.run_until_parked();
    assert_eq!(copied.borrow().lines().count(), 2, "{:?}", copied.borrow());
}

#[test]
fn message_menu_offers_only_what_the_reader_may_do_and_executes_it() {
    let (mut cx, view) = opened();
    let menu_on = |seq| Menu {
        pane: Pane::Timeline,
        seq,
        rev: 0,
        mode: Mode::More,
        at: (611., 455.),
    };
    cx.update(&view, |chat, _, cx| {
        chat.menu = Some(menu_on(1));
        chat.session.account = None;
        cx.notify();
    });
    cx.run_until_parked();
    for id in [
        "chat-menu-add-reaction",
        "chat-menu-edit",
        "chat-menu-delete",
    ] {
        assert!(cx.find(id).is_none(), "{id} offered to a reader");
    }
    assert!(cx.find("chat-menu-copy-link").is_some());

    cx.update(&view, |chat, _, cx| {
        chat.menu = Some(menu_on(2));
        chat.session.account = Some(7);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.find("chat-menu-edit").is_none(), "only the author edits");
    assert!(cx.find("chat-menu-delete").is_some(), "the owner deletes");

    cx.update(&view, |chat, _, cx| {
        chat.menu = Some(menu_on(1));
        cx.notify();
    });
    cx.run_until_parked();
    for label in ["Add reaction", "Edit message", "Delete message"] {
        assert!(cx.has_text(label));
    }
    cx.update(&view, |chat, _, cx| {
        chat.session.account = Some(7);
        cx.notify();
    });
    cx.run_until_parked();
    cx.simulate_click("chat-menu-delete");
    assert!(cx.has_text("Delete this message?"));
    let Some(wire::Node::Container(view::wire::ContainerNode {
        interactivity: Some(interactivity),
        ..
    })) = cx.find("chat-room-message-delete-frame")
    else {
        panic!("delete confirmation frame")
    };
    assert!(
        interactivity.occlude,
        "delete confirmation popup must occlude so its clicks don't also fire the row beneath"
    );
    cx.simulate_click("chat-menu-confirm-delete");
    cx.run_until_parked();
    assert!(
        cx.host()
            .requests::<Submit<::conversations::Conversations>>()
            .iter()
            .any(|op| {
                matches!(op, conversations::Op::Delete { resource: conversations::Resource { id: channel_id, .. }, seq: 1, .. } if channel_id == "general")
            })
    );
}

#[test]
fn delete_confirmation_opens_with_the_keys_on_its_first_button() {
    let (mut cx, view) = opened();
    cx.update(&view, |chat, _, cx| {
        chat.menu = Some(Menu {
            pane: Pane::Timeline,
            seq: 1,
            rev: 0,
            mode: Mode::More,
            at: (611., 455.),
        });
        chat.session.account = Some(7);
        cx.notify();
    });
    cx.run_until_parked();
    cx.simulate_click("chat-menu-delete");
    assert!(
        cx.host()
            .requests::<view::methods::HostWidget>()
            .iter()
            .any(|command| matches!(
                command,
                wire::WidgetCommand::Focus { target }
                    if target.last() == Some(&wire::ElementIdWire::Name("chat-menu-cancel-delete".into()))
            )),
        "Cancel takes the keys on open"
    );
    let cancel = cx.interactivity("chat-menu-cancel-delete");
    assert!(
        cancel.focusable && cancel.tab_stop != Some(false),
        "Cancel is a stop"
    );
    let dialog = cx.interactivity("chat-room-message-delete-frame");
    assert_eq!(dialog.role, Some(view::Role::AlertDialog));
    assert_eq!(dialog.aria.label.as_deref(), Some("Delete this message?"));
    assert!(!dialog.focusable, "the frame offers no focus");
}

#[test]
fn reaction_picker_keeps_labels_and_its_stable_action_id() {
    let (mut cx, view) = opened();
    cx.update(&view, |chat, _, cx| {
        chat.menu = Some(Menu {
            pane: Pane::Timeline,
            seq: 1,
            rev: 0,
            mode: Mode::Reactions,
            at: (333., 222.),
        });
        cx.notify();
    });
    cx.run_until_parked();
    let Some(wire::Node::Container(view::wire::ContainerNode {
        interactivity: Some(interactivity),
        ..
    })) = cx.find("chat-reaction-recent-🔥")
    else {
        panic!("reaction is a native cell");
    };
    assert_eq!(interactivity.aria.label.as_deref(), Some("React with 🔥"));
    assert_eq!(interactivity.aria.description, None);
    assert_eq!(
        cx.interactivity("chat-reaction-Smileys-😀")
            .aria
            .label
            .as_deref(),
        Some("React with 😀")
    );
    cx.simulate_click("chat-reaction-recent-🔥");
    cx.run_until_parked();
    assert!(
        cx.host()
            .requests::<Submit<::conversations::Conversations>>()
            .iter()
            .any(|op| {
                matches!(op, conversations::Op::React { emoji, on: true, .. } if emoji == "🔥")
            })
    );
}

#[test]
fn an_archived_room_offers_the_author_delete_and_neither_a_reaction_nor_an_edit() {
    let (mut cx, view) = opened();
    cx.update(&view, |chat, _, cx| {
        let rooms = chat.channels.ready_mut().expect("the rooms are read");
        let general = rooms
            .iter_mut()
            .find(|info| info.channel.id == "general")
            .expect("general is listed");
        general.channel.archived = true;
        chat.menu = Some(Menu {
            pane: Pane::Timeline,
            seq: 1,
            rev: 0,
            mode: Mode::More,
            at: (611., 455.),
        });
        cx.notify();
    });
    cx.run_until_parked();
    assert!(
        cx.find("chat-menu-delete").is_some(),
        "chat lets the author delete in an archived room"
    );
    for id in ["chat-menu-add-reaction", "chat-menu-edit"] {
        assert!(cx.find(id).is_none(), "{id} offered where chat refuses it");
    }
}

#[test]
fn an_archived_room_draws_the_strip_and_the_chips_with_no_live_reaction() {
    let (mut cx, view) = opened();
    cx.update(&view, |chat, _, cx| {
        let rooms = chat.channels.ready_mut().expect("the rooms are read");
        let general = rooms
            .iter_mut()
            .find(|info| info.channel.id == "general")
            .expect("general is listed");
        general.channel.archived = true;
        let room = chat.room.as_mut().expect("a room is open");
        let rows = room.messages.ready_mut().expect("its rows are read");
        let first = rows.iter_mut().find(|row| row.seq == 1).expect("row 1");
        first.reactions = vec![conversations::Reaction {
            emoji: "👍".into(),
            count: 1,
            reacted_by_me: false,
        }];
        cx.notify();
    });
    cx.run_until_parked();
    message::hover(&mut cx, &view, 1);
    for key in ["thumbs-up", "react", "reaction-👍", "reaction-add"] {
        let id = format!("chat-message-m1-{key}");
        assert_eq!(cx.interactivity(&id).aria.disabled, Some(true), "{id}");
    }
}

#[test]
fn the_picker_sends_a_screenful_of_every_emoji_and_a_tone_tones_them() {
    let (mut cx, view) = opened();
    cx.update(&view, |chat, _, cx| {
        chat.menu = Some(Menu {
            pane: Pane::Timeline,
            seq: 1,
            rev: 0,
            mode: Mode::Reactions,
            at: (333., 222.),
        });
        cx.notify();
    });
    cx.run_until_parked();
    let flag = crate::emoji::SECTIONS[8].emoji[0].as_str();
    assert!(
        cx.find(&format!("chat-reaction-Flags-{flag}")).is_none(),
        "the last section waits for its scroll"
    );
    cx.simulate_click("chat-reaction-tone");
    cx.simulate_click("chat-reaction-tone-3");
    view.read(|chat| {
        assert_eq!(chat.skin_tone, 3);
        assert!(!chat.picker.toning, "a pick closes the tones");
    });
    assert_eq!(cx.host().kept::<usize>("tone"), Some(3));
    cx.simulate_click("chat-reaction-tab-People");
    assert!(cx.find("chat-reaction-People-👋🏽").is_some(), "toned");
}

#[test]
fn after_a_rail_jump_the_list_top_lights_its_section_and_a_search_starts_at_its_first_match() {
    let (mut cx, view) = opened();
    cx.update(&view, |chat, _, cx| {
        chat.menu = Some(Menu {
            pane: Pane::Timeline,
            seq: 1,
            rev: 0,
            mode: Mode::Reactions,
            at: (333., 222.),
        });
        cx.notify();
    });
    cx.run_until_parked();
    let selected = |cx: &TestAppContext, tab: &str| {
        cx.interactivity(&format!("chat-reaction-tab-{tab}"))
            .aria
            .selected
    };
    cx.simulate_click("chat-reaction-tab-Flags");
    assert_eq!(selected(&cx, "Flags"), Some(true));
    cx.simulate_range("chat-reaction-list", 0..12);
    assert_eq!(selected(&cx, "Recent"), Some(true), "back at the top");
    assert_eq!(selected(&cx, "Flags"), Some(false));
    cx.simulate_click("chat-reaction-tab-Flags");
    let focus = crate::ui::menu::focus_key(Pane::Timeline, Mode::Reactions);
    cx.simulate_input(&focus, "face");
    let first = crate::emoji::search("face", 0)[0];
    assert!(
        cx.interactivity(&format!("chat-reaction-results-{first}"))
            .aria
            .active_descendant,
        "the first match"
    );
    view.read(|chat| {
        assert_eq!(chat.picker.cursor, (0, 0));
        assert!(chat.picker.jump.is_none(), "a search forgets the rail");
    });
}

#[test]
fn an_emoji_search_lists_its_matches_a_screenful_at_a_time() {
    let (mut cx, view) = opened();
    let found = crate::emoji::search("c", 0);
    assert!(found.len() > 200, "a query of many lines");
    cx.update(&view, |chat, _, cx| {
        chat.menu = Some(Menu {
            pane: Pane::Timeline,
            seq: 1,
            rev: 0,
            mode: Mode::Reactions,
            at: (333., 222.),
        });
        chat.picker.query.reset("c");
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.has_text(&format!("{} matches for “c”", found.len())));
    let sent = found
        .iter()
        .filter(|emoji| cx.find(&format!("chat-reaction-results-{emoji}")).is_some())
        .count();
    assert!(sent > 0 && sent < found.len(), "{sent} of {}", found.len());
    let lines = found.len().div_ceil(10) + 1;
    cx.simulate_range("chat-reaction-list", lines - 3..lines);
    let last = found.last().unwrap();
    assert!(
        cx.find(&format!("chat-reaction-results-{last}")).is_some(),
        "the last line once it shows"
    );
}

#[test]
fn the_edit_field_saves() {
    let (mut cx, view) = opened();
    assert!(cx.has_text("Send") && !cx.has_text("Save"));
    edit(&mut cx, &view, 1);
    assert!(cx.find("chat-message-editing").is_some());
    assert!(cx.has_text("Save"));
    let key = crate::composer::Target::Edit {
        channel: view.read(|chat| chat.room_id()),
        seq: 1,
        base_rev: 0,
    }
    .key();
    let editor = format!("{key}/editor");
    assert!(
        cx.host()
            .requests::<view::methods::HostWidget>()
            .iter()
            .any(|command| matches!(
                command,
                wire::WidgetCommand::Focus { target }
                    if target.last() == Some(&wire::ElementIdWire::Name(editor.clone().into()))
            )),
        "the edit field takes the keys on open"
    );
    cx.simulate_click(&format!("{key}/cancel"));
    assert!(cx.find("chat-message-editing").is_none());
}

#[test]
fn the_message_menu_walks_its_items_and_enter_runs_one() {
    let (mut cx, view) = opened();
    message::hover(&mut cx, &view, 1);
    cx.simulate_click("chat-message-m1-more");
    let menu = cx.interactivity("chat-room-message-action-focus");
    assert_eq!(menu.role, Some(view::Role::Menu));
    assert!(menu.focusable && menu.tab_stop == Some(true));
    assert!(
        cx.host()
            .requests::<view::methods::HostWidget>()
            .iter()
            .any(|command| matches!(
                command,
                wire::WidgetCommand::Focus { target }
                    if target.last() == Some(&wire::ElementIdWire::Name("chat-room-message-action-focus".into()))
            )),
        "the menu takes the keys on open"
    );
    let quote = cx.interactivity("chat-menu-quote");
    assert_eq!(quote.role, Some(view::Role::MenuItem));
    assert!(!quote.focusable && quote.aria.active_descendant);
    cx.simulate_key_down("chat-room-message-action-focus", "down");
    assert!(
        cx.interactivity("chat-menu-copy-quote")
            .aria
            .active_descendant
    );
    assert!(!cx.interactivity("chat-menu-quote").aria.active_descendant);
    cx.simulate_key_down("chat-room-message-action-focus", "down");
    let reply = cx.interactivity("chat-menu-reply");
    assert_eq!(reply.role, Some(view::Role::MenuItem));
    assert!(!reply.focusable && reply.aria.active_descendant);
    cx.simulate_key_down("chat-room-message-action-focus", "down");
    assert!(
        cx.interactivity("chat-menu-add-reaction")
            .aria
            .active_descendant
    );
    assert!(!cx.interactivity("chat-menu-reply").aria.active_descendant);
    cx.simulate_key_down("chat-room-message-action-focus", "enter");
    view.read(|chat| {
        assert_eq!(
            chat.menu.as_ref().map(|menu| menu.mode),
            Some(Mode::Reactions)
        );
    });
    assert!(
        cx.host()
            .requests::<view::methods::HostWidget>()
            .iter()
            .any(|command| matches!(
                command,
                wire::WidgetCommand::Focus { target }
                    if target.last() == Some(&wire::ElementIdWire::Name("chat-room-message-reaction-focus".into()))
            )),
        "the search field takes the keys on open"
    );
    let frame = cx.interactivity("chat-room-message-reaction-frame");
    assert!(!frame.focusable, "the frame offers no focus");
    assert_eq!(frame.role, None, "the frame is no dialog of its own");
    assert!(matches!(
        cx.find("chat-menu-overlay"),
        Some(wire::Node::Overlay { label: Some(label), .. }) if label == "Add reaction"
    ));
}

#[test]
fn message_menu_icons_use_the_catalog_and_current_theme() {
    for dark in [false, true] {
        let (mut cx, view) = opened();
        cx.simulate_theme(dark);
        context_menus::right_press(&mut cx, "chat-message-m1-row");
        if let Some(out) = view::testing::screens("CHAT_SCREEN_EXPORT", "chat/fixtures") {
            let name = if dark {
                "menu-dark.json"
            } else {
                "menu-light.json"
            };
            std::fs::write(
                out.join(name),
                serde_json::to_vec(&cx.whole_frame()).unwrap(),
            )
            .unwrap();
        }
        let theme = if dark {
            view::Theme::dark()
        } else {
            view::Theme::light()
        };
        for (id, icon) in [
            ("quote", "quote"),
            ("copy-quote", "clipboard-copy"),
            ("reply", "message-square-reply"),
            ("add-reaction", "face-slightly-smiling-plus"),
            ("copy-text", "copy"),
            ("copy-link", "link"),
            ("who-can-edit", "lock-keyhole"),
            ("edit", "pencil"),
            ("delete", "trash"),
        ] {
            let Some(wire::Node::Container(row)) = cx.find(&format!("chat-menu-{id}")) else {
                panic!("menu action {id} must remain visible");
            };
            let wire::Node::Container(slot) = &row.children[0] else {
                panic!("the icon must retain its menu slot");
            };
            let wire::Node::Svg { source, style, .. } = &slot.children[0] else {
                panic!("menu action {id} must use a catalog icon, not an emoji");
            };
            assert!(
                matches!(source, wire::SvgSource::Asset(path) if path == &format!("icons/{icon}.svg"))
            );
            let color = if id == "delete" {
                theme.danger
            } else {
                theme.foreground
            };
            assert_eq!(cx.styles()[*style].text.color, Some(color));
        }
        drop(view);
    }
}

#[test]
fn a_message_is_hovered_or_clicked_and_a_second_click_lets_it_go() {
    use crate::state::{Pane, Pointed};
    let (mut cx, view) = opened();
    let state = |view: &Entity<Chat>, seq| view.read(|chat| chat.pointed((Pane::Timeline, seq)));
    let down = || view::MouseDownEvent {
        button: view::MouseButton::Left,
        position: Default::default(),
        modifiers: Default::default(),
        click_count: 1,
        first_mouse: false,
    };
    cx.simulate_hover("chat-message-m1-row", true);
    assert_eq!(state(&view, 1), Pointed::Hover);
    assert!(cx.find("chat-message-m1-actions").is_some());
    cx.simulate_mouse_down("chat-message-m1", down());
    cx.simulate_click("chat-message-m1");
    assert_eq!(state(&view, 1), Pointed::Clicked);
    cx.simulate_hover("chat-message-m1-row", false);
    cx.simulate_hover("chat-message-m2-row", true);
    assert_eq!(
        state(&view, 1),
        Pointed::Clicked,
        "a click holds past the pointer"
    );
    assert_eq!(state(&view, 2), Pointed::Hover);
    cx.simulate_hover("chat-message-m2-row", false);
    cx.simulate_hover("chat-message-m1-row", true);
    cx.simulate_mouse_down("chat-message-m1", down());
    cx.simulate_click("chat-message-m1");
    assert_eq!(state(&view, 1), Pointed::Hover, "a second click lets it go");
    assert_eq!(state(&view, 2), Pointed::Rest);
}
