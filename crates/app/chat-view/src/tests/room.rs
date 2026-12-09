//! The open room: its rows, panes, lists and links.
use super::*;

#[test]
fn the_room_shows_its_rows_intro_and_actions() {
    let (mut cx, view) = opened();
    let texts = cx.texts();
    assert!(cx.has_text("hello"), "{texts:?}");
    assert!(cx.has_text("eddy") && cx.has_text("reviewer"));
    assert!(
        cx.has_text("Agent · managed by eddy"),
        "an agent wears its badge and its manager: {texts:?}"
    );
    assert!(
        texts
            .iter()
            .any(|t| t.starts_with("This is the very beginning of #General")),
        "{texts:?}"
    );
    for seq in [1, 2] {
        assert!(cx.find(&format!("chat-message-m{seq}-block-0")).is_some());
    }
    message::hover(&mut cx, &view, 1);
    cx.simulate_click("chat-message-m1-react");
    assert!(
        cx.find(&ui::menu::focus_key(Pane::Timeline, Mode::Reactions))
            .is_some(),
        "the host focus target must exist in the open menu"
    );
    assert!(
        cx.host()
            .requests::<view::methods::HostWidget>()
            .iter()
            .any(|command| {
                matches!(command, wire::WidgetCommand::Focus { target }
                if target.last() == Some(&wire::ElementIdWire::Name(
                    ui::menu::focus_key(Pane::Timeline, Mode::Reactions).into()
                )))
            })
    );
    view.read(|chat| {
        assert!(
            chat.menu
                .as_ref()
                .is_some_and(|m| m.mode == Mode::Reactions)
        )
    });
    cx.simulate_click("chat-reaction-recent-🔥");
    cx.run_until_parked();
    assert!(
        cx.host()
            .requests::<Submit<::conversations::Conversations>>()
            .iter()
            .any(
                |op| matches!(op, conversations::Op::React { emoji, on: true, .. } if emoji == "🔥")
            )
    );
    view.read(|chat| assert!(chat.menu.is_none()));
    cx.simulate_click("chat-message-m1-more");
    assert!(
        cx.find(&ui::menu::focus_key(Pane::Timeline, Mode::More))
            .is_some()
    );
    assert!(cx.has_text("Reply in thread") && cx.has_text("Copy link"));
    cx.simulate_click("chat-message-m1-thread");
    cx.run_until_parked();
    view.read(|chat| {
        assert_eq!(
            chat.room.as_ref().unwrap().threads.keys().next().copied(),
            Some(1)
        )
    });
    assert!(cx.has_text("Thread") && cx.has_text("Reply in thread"));
    cx.simulate_click("chat-thread-close");
    view.read(|chat| assert!(chat.room.as_ref().unwrap().threads.is_empty()));
    cx.simulate_click("chat-room-details");
    assert!(cx.has_text("Archive channel"));
    cx.simulate_input("chat-details-name-input", "Lobby");
    cx.simulate_click("chat-details-rename-button");
    cx.run_until_parked();
    assert!(
        cx.host()
            .requests::<Submit<::chat::Chat>>()
            .iter()
            .any(|op| matches!(op, Op::RenameChannel { name, .. } if name == "Lobby"))
    );
}

#[test]
fn the_panes_clamp_to_the_viewport_and_the_dividers_keep_their_behavior_routes() {
    let (mut cx, view) = opened();
    view.read(|chat| {
        assert_eq!(chat.layout.viewport, view::testing::VIEWPORT);
    });
    let full = StyleRefinement::default().size_full();
    let renders = cx.renders();
    cx.simulate_resize(640., 480.);
    assert_eq!(
        cx.renders(),
        renders + 1,
        "one frame, laid out to the new size"
    );
    view.read(|chat| assert_eq!(chat.layout.viewport, (640., 480.)));
    assert!(cx.find("chat-sidebar-resize").is_none());

    cx.simulate_resize(1280., 800.);
    cx.simulate_click("chat-room-details");
    assert!(matches!(
        cx.find("chat-details-resize"),
        Some(wire::Node::ResizeHandle {
            on_drag: Some(_),
            ..
        })
    ));
    assert!(cx.find("chat-side-over").is_none());

    cx.simulate_resize(560., 480.);
    assert!(cx.find("chat-details-resize").is_none());
    let Some(wire::Node::Container(view::wire::ContainerNode { style, .. })) =
        cx.find("chat-side-over")
    else {
        panic!("the side pane floats")
    };
    let style = &cx.styles()[*style];
    assert_eq!(style.inset, StyleRefinement::default().inset_0().inset);
    let Some(wire::Node::Container(view::wire::ContainerNode { style, .. })) =
        cx.find("chat-details-pane")
    else {
        panic!("the details pane")
    };
    let style = &cx.styles()[*style];
    assert_eq!(style.size, full.size, "the pane's own width gives way");
    cx.simulate_click("chat-details-close");
    assert!(cx.find("chat-side-over").is_none());
}

#[test]
fn timeline_retains_virtual_tail_anchoring_and_scroll_feedback() {
    let (cx, _) = opened();
    let Some(wire::Node::Container(view::wire::ContainerNode { children, .. })) =
        cx.find("chat-message-list")
    else {
        panic!("message list keeps its authored container identity")
    };
    assert!(matches!(children.as_slice(), [wire::Node::List {
        item_count: 3,
        alignment: wire::ListAlignment::Bottom,
        following_tail: true,
        scroll_handler: Some(_),
        children,
        ..
    }] if children.len() == 3));
}

#[test]
fn unread_rooms_carry_a_dot_and_the_open_room_a_divider() {
    let (mut cx, view) = opened();
    cx.update(&view, |chat, _, cx| {
        chat.open("other".into(), cx);
        chat.channels_arrived(
            vec![
                channel("general", "General", 9),
                channel("other", "Other", 0),
            ],
            cx,
        );
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    home(&mut cx, &view);
    assert!(cx.find("chat-sidebar-channel-general-unread").is_some());
    cx.update(&view, |chat, _, cx| {
        chat.reads.entering = true;
        chat.room = Some(Room {
            id: "general".into(),
            messages: super::ready(vec![row(3, 7, "old"), row(9, 8, "new")]),
            at_tail: true,
            ..Room::default()
        });
        chat.channels_arrived(vec![channel("general", "General", 9)], cx);
        assert_eq!(chat.reads.boundary, 3);
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.has_text("New messages"));
}

#[test]
fn a_full_room_renders_inside_the_frame_budget() {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    let rows: Vec<MsgRow> = (1..=ROOM_ROWS as u64).map(marked_row).collect();
    answer_both(
        &cx.host(),
        rooms_alone(move |query| {
            Ok(match query {
                Asked::Chat(Query::Channels { .. }) => {
                    Answer::Rooms(page(vec![channel("general", "General", ROOM_ROWS as u64)]))
                }
                Asked::Talk(conversations::Query::Roots { .. }) => {
                    Answer::Talk(conversations::Reply::Roots(page(rows.clone())))
                }
                Asked::Chat(Query::Members { .. }) => {
                    Answer::Chat(Reply::Members(page(Vec::new())))
                }
                Asked::Talk(conversations::Query::Reactors { seqs, .. }) => reactors(seqs),
                Asked::Chat(Query::Seated { channel_ids, .. }) => {
                    Answer::Chat(Reply::Seated(channel_ids))
                }
                Asked::Talk(conversations::Query::PostedIn { .. }) => {
                    Answer::Talk(conversations::Reply::PostedIn(page(Vec::new())))
                }
                Asked::Talk(conversations::Query::Listening { .. }) => {
                    Answer::Talk(conversations::Reply::Listening(page(Vec::new())))
                }
                Asked::Chat(Query::Peer { .. }) => Answer::Chat(Reply::Peer(None)),
                query => ambient(query),
            })
        }),
    );
    cx.open::<Chat>();
    seat(&mut cx);
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    assert!(
        cx.texts()
            .iter()
            .any(|text| text.contains(&format!("row {ROOM_ROWS}"))),
        "{:?}",
        cx.texts()
    );
    let bytes = cx.frame_bytes();
    const REGRESSION_GUARD: usize = 54_000;
    assert!(
        bytes < REGRESSION_GUARD,
        "a {ROOM_ROWS}-row room drew {bytes} bytes, over its guard {REGRESSION_GUARD}"
    );
}

#[test]
fn a_menu_opening_leaves_the_timeline_where_it_was() {
    fn list_path(node: &wire::Node) -> Option<Vec<wire::ElementIdWire>> {
        if let wire::Node::List { path, .. } = node {
            return Some(path.clone());
        }
        node.children().iter().find_map(list_path)
    }
    let (mut cx, view) = opened();
    let closed = list_path(cx.root()).expect("the timeline is a list");
    cx.update(&view, |chat, window, cx| {
        cx.notify();
        chat.open_menu(Pane::Timeline, 2, 0, Mode::More, window, cx);
    });
    cx.run_until_parked();
    assert!(cx.find("chat-menu-copy-link").is_some(), "the menu is open");
    assert_eq!(list_path(cx.root()), Some(closed));
}

#[test]
fn create_channel_leaves_the_home_where_it_was() {
    fn paths(
        node: &wire::Node,
        above: &mut Vec<wire::ElementIdWire>,
        out: &mut Vec<Vec<wire::ElementIdWire>>,
    ) {
        let id = node.identity().cloned();
        if let Some(id) = &id {
            above.push(id.clone());
            out.push(above.clone());
        }
        node.children()
            .iter()
            .for_each(|child| paths(child, above, out));
        if id.is_some() {
            above.pop();
        }
    }
    let room = |cx: &TestAppContext| {
        let mut out = Vec::new();
        paths(cx.root(), &mut Vec::new(), &mut out);
        let root = wire::ElementIdWire::Name("chat-root".into());
        out.retain(|path| path.contains(&root));
        out
    };
    let (mut cx, view) = opened();
    home(&mut cx, &view);
    let closed = room(&cx);
    assert!(
        closed
            .iter()
            .any(|path| path
                .ends_with(&[wire::ElementIdWire::Name("chat-sidebar-rooms-list".into())])),
        "the list is chat's home"
    );
    cx.simulate_click("chat-sidebar-new-channel");
    assert!(cx.find("chat-create-name").is_some(), "the dialog is open");
    assert_eq!(room(&cx), closed);
    cx.simulate_click("chat-create-cancel");
    assert!(
        cx.find("chat-create-name").is_none(),
        "the dialog is closed"
    );
    assert_eq!(room(&cx), closed);
}

#[test]
fn a_field_is_named_apart_from_its_hint() {
    let (mut cx, view) = opened();
    let named = |cx: &TestAppContext, key: &str| {
        let Some(wire::Node::Field {
            options,
            placeholder,
            multiline,
            ..
        }) = cx.find(key)
        else {
            panic!("no field {key}");
        };
        (options.label.clone(), placeholder.clone(), *multiline)
    };
    thread(&mut cx, &view, 1);
    for (key, name, hint) in [
        ("draft-general/editor", "New message", "Message #General"),
        ("draft-general/1/editor", "Reply", "Reply in thread"),
    ] {
        assert_eq!(named(&cx, key), (name.into(), hint.into(), true), "{key}");
    }
    message::hover(&mut cx, &view, 1);
    cx.simulate_click("chat-message-m1-react");
    let (name, hint, _) = named(&cx, &ui::menu::focus_key(Pane::Timeline, Mode::Reactions));
    assert_eq!(
        (name.as_str(), hint.as_str()),
        ("Find an emoji to react with", "Search emoji")
    );
    home(&mut cx, &view);
    cx.simulate_click("chat-sidebar-new-channel");
    let (name, hint, _) = named(&cx, "chat-create-name");
    assert_eq!(
        (name.as_str(), hint.as_str()),
        ("Name the new channel", "Channel name")
    );
}

#[test]
fn an_empty_thread_says_so_and_its_field_takes_focus() {
    let (mut cx, view) = opened();
    thread(&mut cx, &view, 1);
    assert!(cx.has_text("No replies yet"));
    let field = wire::ElementIdWire::Name("draft-general/1/editor".into());
    assert!(
        cx.host()
            .requests::<view::methods::HostWidget>()
            .iter()
            .any(|command| matches!(command, wire::WidgetCommand::Focus { target } if target.last() == Some(&field)))
    );
}

#[test]
fn a_link_to_a_forge_room_lands_in_it() {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    let routes = cx.host().stream::<view::methods::HostRoute>();
    let view = cx.open::<Chat>();
    seat(&mut cx);
    let link = crate::links::channel_link("testnet#0a1b2c3d", "forge:web:3", None).unwrap();
    assert!(link.ends_with("/chat/forge%3Aweb%3A3"), "{link}");
    routes.send(ducklink::Link::parse(&link).unwrap().tail.join("/"));
    cx.run_until_parked();
    view.read(|chat| assert_eq!(chat.room.as_ref().unwrap().id, "forge:web:3"));
    cx.update(&view, |chat, _, cx| {
        let line = conversations::MsgRow {
            root_key: ::chat::room("forge:web:3").key(),
            seq: 1,
            message_id: "forge-line".into(),
            height: 2,
            blocks: vec![conversations::Block::Code {
                lang: Some("forge".into()),
                text: "review 7".into(),
            }],
            ..conversations::MsgRow::by(Principal::Account(9))
        };
        let room = chat.room.as_mut().unwrap();
        room.messages = super::ready(vec![line]);
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.has_text("review 7"), "{:?}", cx.texts());
    assert!(cx.find("chat-message-forge-line-block-0-code").is_none());
    let cell = cx
        .find("chat-message-forge-line-program-open-cell")
        .expect("the link's cell");
    assert_eq!(
        cell.interactivity().and_then(|cell| cell.role),
        Some(view::Role::GridCell)
    );
    assert_eq!(
        cell.children()
            .iter()
            .map(wire::Node::key)
            .collect::<Vec<_>>(),
        [Some("chat-message-forge-line-program-open")]
    );
    cx.simulate_click("chat-message-forge-line-program-open");
    let opened = cx.host().requests::<view::methods::LinkOpen>();
    assert_eq!(
        opened.last().map(String::as_str),
        Some("duck://testnet-0a1b2c3d/forge/web/3")
    );
}

// forge's line about a change, in the job's room it talks in, names the change and opens it in
// forge, on its own line.
#[test]
fn a_forge_line_in_a_job_room_names_its_change_and_opens_it_in_forge() {
    let (mut cx, view) = opened();
    cx.update(&view, |chat, _, cx| {
        let room = chat.room.as_mut().unwrap();
        let line = conversations::MsgRow {
            root_key: ::chat::room(&room.id).key(),
            seq: 1,
            message_id: "forge-line".into(),
            height: 2,
            blocks: vec![conversations::Block::Code {
                lang: Some("forge".into()),
                text: "opened programs 213".into(),
            }], // forge's own account (9)
            ..conversations::MsgRow::by(Principal::Account(9))
        };
        room.messages = super::ready(vec![line]);
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.has_text("programs #213 opened"), "{:?}", cx.texts());
    assert!(cx.find("chat-message-forge-line-block-0-code").is_none());
    cx.simulate_click("chat-message-forge-line-program-open");
    let opened = cx.host().requests::<view::methods::LinkOpen>();
    assert_eq!(
        opened.last().map(String::as_str),
        Some("duck://testnet-0a1b2c3d/forge/programs/213")
    );
}

#[test]
fn a_code_blocks_copy_button_puts_its_text_on_the_clipboard() {
    let (mut cx, view) = opened();
    cx.update(&view, |chat, _, cx| {
        let room = chat.room.as_mut().unwrap();
        let line = conversations::MsgRow {
            root_key: ::chat::room(&room.id).key(),
            seq: 1,
            message_id: "snippet".into(),
            height: 2,
            blocks: vec![conversations::Block::Code {
                lang: Some("rust".into()),
                text: "fn main() {}\nlet x = 1;".into(),
            }],
            ..conversations::MsgRow::by(Principal::Account(7))
        };
        room.messages = super::ready(vec![line]);
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(
        cx.interactivity("chat-message-snippet-block-0-copy")
            .aria
            .label
            .as_deref(),
        Some("Copy code")
    );
    cx.simulate_click("chat-message-snippet-block-0-copy");
    cx.run_until_parked();
    let copied = cx.host().requests::<view::methods::ClipboardWrite>();
    assert_eq!(
        copied.last().map(String::as_str),
        Some("fn main() {}\nlet x = 1;")
    );
}

/// A dm's sidebar row is called by its peer, not the avatar's initial drawn
/// before the name; an agent's badge is its description.
#[test]
fn a_dm_row_is_named_by_its_peer_not_the_avatar() {
    let (mut cx, view) = opened();
    home(&mut cx, &view);
    let Some(wire::Node::Container(view::wire::ContainerNode {
        interactivity: Some(interactivity),
        ..
    })) = cx.find("chat-sidebar-dm-8")
    else {
        panic!("the dm row")
    };
    assert_eq!(interactivity.aria.label.as_deref(), Some("reviewer"));
    assert_eq!(interactivity.aria.description.as_deref(), Some("Agent"));
}

#[test]
fn a_dms_details_show_its_two_people_and_nothing_to_reshape() {
    let (mut cx, view) = opened();
    let seat = |number| chat::MemberRow {
        principal: Principal::Account(number),
        height: 1,
        time: 1,
    };
    let seat_both = |cx: &mut TestAppContext| {
        cx.update(&view, |chat, _, cx| {
            chat.room.as_mut().unwrap().members = Loadable::Ready(vec![seat(7), seat(8)]);
            chat.settle(crate::settle::Moved::ALL, cx);
            cx.notify();
        });
        cx.run_until_parked();
    };
    cx.simulate_click("chat-room-details");
    seat_both(&mut cx);
    assert!(cx.find("chat-details-add-member").is_some());
    assert!(cx.has_text("Remove"));
    home(&mut cx, &view);
    cx.simulate_click("chat-sidebar-dm-8");
    cx.run_until_parked();
    cx.simulate_click("chat-room-details");
    seat_both(&mut cx);
    assert!(cx.has_text("reviewer") && cx.has_text("eddy"));
    assert!(cx.has_text("Conversation details") && !cx.has_text("Channel details"));
    for id in [
        "chat-details-name-input",
        "chat-details-rename-button",
        "chat-details-archive",
    ] {
        assert!(cx.find(id).is_none(), "{id} offered in a dm");
    }
    assert!(cx.find("chat-details-add-member").is_none());
    assert!(cx.find("chat-details-member-input").is_none());
    assert!(!cx.has_text("Remove"));
}

#[test]
fn a_room_lists_every_member_past_the_first_page() {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    knowing(&cx, Vec::new());
    let member = |number| chat::MemberRow {
        principal: Principal::Account(number),
        height: 1,
        time: 1,
    };
    answer_both(
        &cx.host(),
        rooms_alone(move |query| {
            Ok(match query {
                Asked::Chat(Query::Channels { .. }) => {
                    Answer::Rooms(page(vec![channel("general", "General", 0)]))
                }
                Asked::Talk(conversations::Query::Roots { .. }) => {
                    Answer::Talk(conversations::Reply::Roots(page(Vec::new())))
                }
                Asked::Chat(Query::Members { page: asked, .. }) => {
                    Answer::Chat(Reply::Members(match asked.after.as_deref() {
                        None => ::chat::PageResponse {
                            next: Some(vec![1]),
                            ..page((1..=256).map(member).collect())
                        },
                        Some([1]) => page((257..=300).map(member).collect()),
                        Some(after) => panic!("a cursor no page named: {after:?}"),
                    }))
                }
                query @ (Asked::Talk(conversations::Query::Listening { .. })
                | Asked::Talk(conversations::Query::Notices { .. })
                | Asked::Talk(conversations::Query::PostedIn { .. })) => chat_reply(query),
                Asked::Chat(Query::Seated { channel_ids, .. }) => {
                    Answer::Chat(Reply::Seated(channel_ids))
                }
                Asked::Chat(Query::Peer { .. }) => Answer::Chat(Reply::Peer(None)),
                query => ambient(query),
            })
        }),
    );
    cx.open::<Chat>();
    seat(&mut cx);
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    cx.simulate_click("chat-room-details");
    let listed: Vec<String> = cx
        .texts()
        .into_iter()
        .filter(|text| text.starts_with("account "))
        .collect();
    let numbers: Vec<String> = (1..=300).map(|n| format!("account {n}")).collect();
    assert_eq!(listed, numbers);
}

#[test]
fn a_landed_room_rereads_its_window() {
    let (mut cx, view) = opened();
    answer_both(
        &cx.host(),
        rooms_alone(|query| {
            Ok(match query {
                Asked::Talk(conversations::Query::MessagesAroundAt {
                    at:
                        conversations::Address {
                            resource: conversations::Resource { id: channel_id, .. },
                            ..
                        },
                    seq,
                    page,
                    ..
                }) => {
                    assert_eq!((channel_id.as_str(), seq), ("general", 1), "its middle");
                    assert_eq!(page.limit, Some(2), "as wide as the window it holds");
                    Answer::Talk(conversations::Reply::Messages(vec![
                        row(1, 7, "hello"),
                        row(2, 8, "edited since"),
                    ]))
                }
                Asked::Chat(Query::Channels { .. }) => {
                    Answer::Rooms(page(vec![channel("general", "General", 3)]))
                }
                Asked::Chat(Query::Members { .. }) => {
                    Answer::Chat(Reply::Members(page(Vec::new())))
                }
                Asked::Chat(Query::Seated { channel_ids, .. }) => {
                    Answer::Chat(Reply::Seated(channel_ids))
                }
                Asked::Talk(conversations::Query::PostedIn { .. }) => {
                    Answer::Talk(conversations::Reply::PostedIn(page(Vec::new())))
                }
                Asked::Talk(conversations::Query::Listening { .. }) => {
                    Answer::Talk(conversations::Reply::Listening(page(Vec::new())))
                }
                Asked::Chat(Query::Peer { .. }) => Answer::Chat(Reply::Peer(None)),
                query => ambient(query),
            })
        }),
    );
    cx.update(&view, |chat, _, cx| {
        chat.room.as_mut().unwrap().landed = true;
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
        chat.refresh(cx);
    });
    cx.run_until_parked();
    assert!(cx.has_text("edited since"), "{:?}", cx.texts());
}

#[test]
fn jump_to_latest_floats_over_the_list() {
    let (mut cx, view) = opened();
    cx.update(&view, |chat, _, cx| {
        chat.room = Some(Room {
            id: "general".into(),
            messages: super::ready(vec![row(1, 7, "old"), row(2, 8, "older")]),
            at_tail: false,
            ..Room::default()
        });
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    let Some(wire::Node::Container(view::wire::ContainerNode {
        style,
        interactivity,
        ..
    })) = cx.find("chat-jump-latest")
    else {
        panic!("jump to latest")
    };
    let style = &cx.styles()[*style];
    assert_eq!(
        style.position,
        view::StyleRefinement::default().absolute().position
    );
    assert!(interactivity.as_ref().is_none_or(|i| !i.occlude));
    assert!(cx.find("chat-jump-latest-button").is_some());
}

#[test]
fn an_arrow_and_enter_on_the_rooms_opens_the_next_room() {
    let (mut cx, view) = opened();
    home(&mut cx, &view);
    let list = cx.interactivity("chat-sidebar-rooms-list");
    assert_eq!(list.role, Some(view::Role::ListBox));
    assert!(list.focusable && list.tab_stop == Some(true));
    let general = cx.interactivity("chat-sidebar-channel-general");
    assert!(!general.focusable && general.aria.active_descendant);
    assert!(
        cx.interactivity("chat-sidebar-new-channel").tab_stop == Some(true),
        "the header's button stays a stop of its own"
    );
    cx.simulate_focus("chat-sidebar-rooms-list");
    cx.simulate_key_down("chat-sidebar-rooms-list", "down");
    let review = cx.interactivity("chat-sidebar-channel-forge:web:3");
    assert!(
        review.aria.active_descendant,
        "the review room, as any room"
    );
    cx.simulate_key_down("chat-sidebar-rooms-list", "down");
    let dm = cx.interactivity("chat-sidebar-dm-8");
    assert_eq!(dm.role, Some(view::Role::ListBoxOption));
    assert!(dm.aria.active_descendant && dm.aria.selected == Some(false));
    cx.simulate_key_down("chat-sidebar-rooms-list", "enter");
    cx.run_until_parked();
    view.read(|chat| assert_eq!(chat.room.as_ref().unwrap().id, "dm-7-8"));
    assert_eq!(
        cx.host().requests::<view::methods::LinkOpen>(),
        Vec::<String>::new()
    );
}

pub(super) fn claims(cx: &TestAppContext, key: &str) -> bool {
    cx.find(key)
        .and_then(wire::Node::interactivity)
        .is_some_and(|node| node.aria.active_descendant)
}

#[test]
fn an_arrow_in_the_thread_moves_in_the_thread_not_the_room() {
    let (mut cx, view) = opened();
    cx.update(&view, |chat, _, cx| {
        let room = chat.room.as_mut().unwrap();
        room.messages.ready_mut().unwrap()[0].reply_count = 1;
        room.threads.insert(
            1,
            Thread {
                root: 1,
                replies: super::ready(vec![MsgRow {
                    thread: Some(1),
                    ..row(3, 8, "a reply")
                }]),
                ..Thread::default()
            },
        );
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    let thread = cx.interactivity("chat-thread-list");
    assert_eq!(thread.role, Some(view::Role::Grid));
    assert!(thread.focusable && thread.tab_stop == Some(true));
    assert!(cx.interactivity("chat-message-m3").aria.active_descendant);
    assert!(cx.interactivity("chat-message-m2").aria.active_descendant);
    cx.simulate_focus("chat-thread-list");
    cx.simulate_key_down("chat-thread-list", "up");
    view.read(|chat| {
        assert_eq!(chat.cursor(Pane::Thread(1)).id.as_deref(), Some("m1"));
        assert_eq!(chat.timeline_cursor.id, None);
    });
    assert!(!claims(&cx, "chat-message-m3"));
    assert!(cx.interactivity("chat-message-m2").aria.active_descendant);
    cx.simulate_key_down("chat-thread-list", "enter");
    view.read(|chat| {
        let menu = chat
            .menu
            .as_ref()
            .expect("the root is chosen in the thread");
        assert_eq!((menu.pane, menu.seq), (Pane::Thread(1), 1));
    });
}

#[test]
fn older_history_leaves_a_marked_rows_routes_alone() {
    let (mut cx, view) = opened();
    cx.update(&view, |chat, _, cx| {
        let messages = chat.room.as_mut().unwrap().messages.ready_mut().unwrap();
        let mut dated = row(3, 7, "dated");
        dated.time = 1_790_264_527_000;
        messages.push(dated);
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.find("chat-day-m3").is_some(), "m3 opens its day");
    let press = cx.interactivity("chat-message-m3").on_click;
    assert!(press.is_some());
    cx.update(&view, |chat, _, cx| {
        let messages = chat.room.as_mut().unwrap().messages.ready_mut().unwrap();
        messages.insert(0, row(10, 8, "older"));
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.find("chat-message-m10").is_some(), "the older row drew");
    assert!(cx.find("chat-day-m3").is_some(), "m3 still opens its day");
    assert_eq!(
        cx.interactivity("chat-message-m3").on_click,
        press,
        "the prepend renumbered m3"
    );
}

#[test]
fn every_message_row_says_its_place_in_its_set() {
    let (mut cx, view) = opened();
    cx.update(&view, |chat, _, cx| {
        let room = chat.room.as_mut().unwrap();
        let rows = room.messages.ready_mut().unwrap();
        rows[0].reply_count = 1;
        for (row, time) in rows
            .iter_mut()
            .zip([1_000_000_000_000_u64, 1_000_000_000_001])
        {
            row.time = time;
        }
        room.threads.insert(
            1,
            Thread {
                root: 1,
                replies: super::ready(vec![MsgRow {
                    thread: Some(1),
                    time: 1_000_000_000_002,
                    ..row(3, 8, "a reply")
                }]),
                ..Thread::default()
            },
        );
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.find("chat-day-m1").is_some(), "the day marker shows");
    fn rows<'a>(node: &'a wire::Node, key: &str, out: &mut Vec<&'a wire::Node>) {
        if node.key() == Some(key) {
            out.push(node);
        }
        for child in node.children() {
            rows(child, key, out);
        }
    }
    let places = |key: &str| -> Vec<(Option<usize>, Option<usize>)> {
        let mut found = Vec::new();
        rows(cx.root(), key, &mut found);
        found
            .iter()
            .map(|node| {
                let aria = &node.interactivity().expect("a row").aria;
                (aria.position_in_set, aria.size_of_set)
            })
            .collect()
    };
    assert_eq!(
        places("chat-message-m1-row"),
        vec![(Some(1), Some(2)), (Some(1), Some(2))]
    );
    assert_eq!(places("chat-message-m2-row"), vec![(Some(2), Some(2))]);
    assert_eq!(places("chat-message-m3-row"), vec![(Some(2), Some(2))]);
}

#[test]
fn a_jump_to_a_hit_in_the_open_room_shows_the_room_loading() {
    let (mut cx, view) = opened();
    assert!(cx.has_text("hello"), "{:?}", cx.texts());
    home(&mut cx, &view);
    cx.simulate_input("chat-sidebar-search", "hello");
    cx.simulate_submit("chat-sidebar-search");
    cx.run_until_parked();
    cx.host().never::<Ask<::chat::Chat>>();
    cx.host().never::<Ask<::conversations::Conversations>>();
    cx.simulate_click("chat-search-hit-general-1");
    view.read(|chat| {
        let room = chat.room.as_ref().expect("the room stays open");
        assert_eq!(room.id, "general");
        assert!(room.messages.is_loading(), "{:?}", room.messages);
        assert!(room.members.is_loading(), "{:?}", room.members);
    });
    assert!(cx.interactivity("chat-messages-loading").aria.busy);
    assert!(
        cx.find("chat-message-m2-block-0").is_none(),
        "the rows of the window before are gone"
    );
}

#[test]
fn a_reconnect_shows_the_rooms_loading() {
    let (mut cx, view) = opened();
    let props = cx.host().stream::<HostSession>();
    let session = view.read(|chat| chat.session.clone());
    props.send(Session {
        connected: false,
        ..session.clone()
    });
    cx.run_until_parked();
    cx.host().never::<Ask<::chat::Chat>>();
    cx.host().never::<Ask<::conversations::Conversations>>();
    props.send(session);
    cx.run_until_parked();
    view.read(|chat| assert!(chat.channels.is_loading(), "{:?}", chat.channels));
    home(&mut cx, &view);
    assert!(cx.interactivity("chat-sidebar-loading").aria.busy);
    assert!(
        cx.find("chat-sidebar-channel-general").is_none(),
        "the list from before the drop is not shown as the node's"
    );
}

#[test]
fn the_window_is_named_for_the_open_room() {
    use view::methods::HostTitle;
    let (mut cx, view) = opened();
    assert_eq!(cx.host().requests::<HostTitle>(), ["", "#General"]);
    cx.update(&view, |chat, _, cx| {
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
        chat.names = Loadable::Idle;
        chat.choose("dm-7-8".into(), cx);
    });
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<HostTitle>(), ["", "#General", ""]);
    cx.update(&view, |chat, _, cx| {
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
        chat.accounts = Default::default();
        chat.load_names(cx);
    });
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<HostTitle>(),
        ["", "#General", "", "reviewer"]
    );
}

#[test]
fn opening_the_timeline_does_not_read_an_unopened_threads_reply() {
    let (mut cx, view) = opened();
    cx.update(&view, |chat, _, cx| {
        chat.reads.cursors.insert("general".into(), 3);
        let mut root = row(3, 7, "a topic");
        root.reply_count = 1;
        root.last_reply_seq = Some(4);
        chat.room = Some(Room {
            id: "general".into(),
            messages: super::ready(vec![root]),
            at_tail: true,
            ..Room::default()
        });
        chat.channels_arrived(vec![channel("general", "General", 4)], cx);
        assert!(chat.unread(&channel("general", "General", 4)));
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
}

#[test]
fn a_loaded_timeline_compacts_only_a_contiguous_read_prefix() {
    let first = row(1, 8, "root");
    let mut reply = row(2, 8, "reply");
    reply.thread = Some(1);
    let last = row(3, 8, "next root");
    let mut position = conversations::ReadPosition::at(0);
    position.advance(None, 3);
    position.advance_through([&first, &last].into_iter());
    assert_eq!(position.since, 1);
    position.advance_through([&first, &reply, &last].into_iter());
    assert_eq!(position.since, 1);
    position.advance(Some(1), 2);
    position.advance_through([&first, &reply, &last].into_iter());
    assert_eq!(position.since, 3);
    assert_eq!(position.cursor(Some(1)), 3);
    assert!(position.threads.is_empty());
}

#[test]
fn pending_counts_do_not_clear_an_unopened_threads_unread() {
    let (mut cx, view) = opened();
    cx.host().never::<Ask<::chat::Chat>>();
    cx.host().never::<Ask<::conversations::Conversations>>();
    cx.update(&view, |chat, _, cx| {
        let mut root = row(1, 7, "a topic");
        root.reply_count = 1;
        root.last_reply_seq = Some(3);
        chat.reads.cursors.insert("general".into(), 1);
        chat.reads
            .places
            .positions
            .insert("general".into(), conversations::ReadPosition::at(1));
        chat.room = Some(Room {
            id: "general".into(),
            messages: super::ready(vec![root, row(4, 8, "new topic")]),
            at_tail: true,
            ..Room::default()
        });
        chat.channels_landed(vec![channel("general", "General", 4)], cx);
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    view.read(|chat| {
        let position = &chat.reads.places.positions["general"];
        assert_eq!((position.timeline, position.cursor(Some(1))), (4, 1));
        assert!(!chat.unread(&channel("general", "General", 4)));
    });
}

#[test]
fn thread_width_follows_the_drag_and_available_viewport_without_a_fixed_maximum() {
    let (mut cx, view) = opened();
    cx.simulate_resize(1920., 800.);
    message::hover(&mut cx, &view, 1);
    cx.simulate_click("chat-message-m1-thread");
    cx.run_until_parked();
    let width = |cx: &TestAppContext| {
        let Some(wire::Node::Container(node)) = cx.find("chat-thread-pane") else {
            panic!("the thread pane must be visible");
        };
        cx.styles()[node.style].size.width
    };
    let expected = |width| StyleRefinement::default().w(view::px(width)).size.width;
    assert_eq!(width(&cx), expected(330.));
    cx.simulate_drag("chat-thread-resize", -600., 0.);
    if let Some(out) = view::testing::screens("CHAT_SCREEN_EXPORT", "chat/fixtures") {
        std::fs::write(
            out.join("thread-wide.json"),
            serde_json::to_vec(&cx.whole_frame()).unwrap(),
        )
        .unwrap();
    }
    assert_eq!(width(&cx), expected(930.));
    view.read(|chat| assert_eq!(chat.layout.thread, 930.));
    cx.simulate_resize(1044., 800.);
    assert_eq!(width(&cx), expected(704.));
    view.read(|chat| assert_eq!(chat.layout.thread, 930.));
    cx.simulate_resize(1920., 800.);
    assert_eq!(width(&cx), expected(930.));
    cx.simulate_drag("chat-thread-resize", 1000., 0.);
    assert_eq!(width(&cx), expected(280.));
}

#[test]
fn a_thread_drag_starts_from_the_width_it_is_drawn_at_which_the_host_holds() {
    let (mut cx, view) = opened();
    cx.simulate_resize(1920., 800.);
    message::hover(&mut cx, &view, 1);
    cx.simulate_click("chat-message-m1-thread");
    cx.run_until_parked();
    cx.simulate_drag("chat-thread-resize", -600., 0.);
    cx.simulate_resize(1044., 800.);
    let Some(wire::Node::ResizeHandle {
        hold: Some(hold), ..
    }) = cx.find("chat-thread-resize")
    else {
        panic!("the thread divider holds its pane");
    };
    let hold = *hold;
    assert_eq!(
        hold,
        wire::ResizeHold {
            side: wire::HoldSide::After,
            axis: wire::HoldAxis::Width,
            size: 704.,
            min: 280.,
            max: 704.,
        }
    );
    cx.simulate_drag("chat-thread-resize", 100., 0.);
    view.read(|chat| assert_eq!(chat.layout.thread, hold.moved(100.)));
    view.read(|chat| assert_eq!(chat.layout.thread, 604.));
}

#[test]
fn the_readers_post_in_a_linked_room_says_whether_it_reached_the_other_network() {
    let (mut cx, view) = opened();
    answer_both(
        &cx.host(),
        rooms_alone(|query| {
            Ok(match query {
                Asked::Chat(Query::Peer { channel_id }) => {
                    Answer::Chat(Reply::Peer(Some(::chat::Peer {
                        link: 1,
                        channel_id,
                    })))
                }
                Asked::Chat(Query::Deliveries { message_ids, .. }) => {
                    Answer::Chat(Reply::Deliveries(
                        (message_ids.into_iter())
                            .map(|id| (id, ::chat::PeerDelivery::Delivered))
                            .collect(),
                    ))
                }
                query => chat_reply(query),
            })
        }),
    );
    cx.update(&view, |chat, _, cx| chat.refresh(cx));
    cx.run_until_parked();
    assert!(cx.has_text("delivered"), "{:?}", cx.texts());
}
