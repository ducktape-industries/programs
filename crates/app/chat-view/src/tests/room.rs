//! The open room: its rows, panes, lists and links.
use super::*;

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

// forge's line about a change, in the job's room it talks in, names the change and opens it in
// forge, on its own line.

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
        chat.roster = Default::default();
        chat.load_names(cx);
    });
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<HostTitle>(),
        ["", "#General", "", "reviewer"]
    );
}

#[test]
fn names_shown_stay_and_no_banner_shows_when_reading_them_again_is_refused() {
    let (mut cx, view) = opened();
    view.read(|chat| assert!(chat.names.ready().is_some()));
    cx.host()
        .refuse::<Ask<Identity>>("unreachable", "error sending request");
    cx.update(&view, |chat, _, cx| chat.load_names(cx));
    cx.run_until_parked();
    view.read(|chat| {
        assert!(chat.names.ready().is_some(), "{:?}", chat.names);
        assert!(chat.roster.refused().is_some());
    });
    assert!(cx.find("chat-names-unread").is_none());
    knowing(&cx, roster());
    cx.update(&view, |chat, _, cx| chat.refresh(cx));
    cx.run_until_parked();
    view.read(|chat| assert!(chat.roster.refused().is_none()));
    assert!(cx.find("chat-names-unread").is_none());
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
fn thread_width_follows_the_drag_and_available_viewport_without_a_fixed_maximum() {
    let (mut cx, view) = opened();
    cx.simulate_resize(1920., 800.);
    super::frame::thread_beside(&mut cx, 1);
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
    super::frame::thread_beside(&mut cx, 1);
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
fn a_message_in_another_room_draws_nothing_and_a_renamed_room_is_named_again() {
    let (mut cx, view) = opened();
    let mut review = review_room();
    let id = review.channel.id.clone();
    let lists = |cx: &TestAppContext, general: &'static str, review: ChannelInfo| {
        answer_both(
            &cx.host(),
            rooms_alone(move |query| {
                Ok(match query {
                    Asked::Chat(Query::Channels { .. }) => Answer::Rooms(page(vec![
                        channel("general", general, 3),
                        channel("dm-7-8", "dm", 1),
                        review.clone(),
                    ])),
                    query => chat_reply(query),
                })
            }),
        );
    };
    let talk = cx
        .host()
        .stream::<Changes<::conversations::Conversations>>();
    let named = frame::given(&cx).rooms;
    let renders = cx.renders();
    for height in 5..8 {
        review.head_seq = review.head_seq.map(|head| head + 1);
        lists(&cx, "General", review.clone());
        talk.send(block(height, posted(&id)));
        cx.run_until_parked();
        assert_eq!(cx.renders(), renders, "nothing shown moved");
        let head = view.read(|chat| chat.info(&id).and_then(|info| info.head_seq));
        assert_eq!(head, review.head_seq, "the list holds the new head");
    }
    assert_eq!(frame::given(&cx).rooms, named);
    lists(&cx, "Everyone", review);
    cx.host().stream::<Changes<::chat::Chat>>().send(None);
    cx.run_until_parked();
    assert!(cx.has_text("#Everyone"), "{:?}", cx.texts());
    assert!(
        frame::given(&cx).rooms > named,
        "the room asks its names again"
    );
}
