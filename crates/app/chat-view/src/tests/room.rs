//! The open room: its rows, panes, lists and links.
use super::*;

#[test]
fn the_panes_clamp_to_the_viewport_and_the_dividers_keep_their_behavior_routes() {
    let (mut cx, _view) = opened();
    let full = StyleRefinement::default().size_full();
    let renders = cx.renders();
    cx.simulate_resize(640., 480.);
    assert_eq!(
        cx.renders(),
        renders,
        "a room alone takes nothing from the size"
    );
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
    let is_over = |cx: &TestAppContext| {
        let over = cx.find("chat-side-over");
        matches!(over, Some(wire::Node::Overlay { label: Some(label), .. }) if label == words::CHANNEL_DETAILS.said())
    };
    assert!(!is_over(&cx));

    let renders = cx.renders();
    for width in [1200., 1100., 900., 700., 640.] {
        cx.simulate_resize(width, 800.);
    }
    assert_eq!(cx.renders(), renders, "the pane stays beside the room");
    cx.simulate_resize(560., 480.);
    assert_eq!(cx.renders(), renders + 1, "the pane goes over the room");
    assert!(cx.find("chat-details-resize").is_none());
    assert!(is_over(&cx), "the side pane is a dialog over the room");
    let Some(wire::Node::Container(view::wire::ContainerNode { style, .. })) =
        cx.find("chat-details-pane")
    else {
        panic!("the details pane")
    };
    let style = &cx.styles()[*style];
    assert_eq!(style.size, full.size, "the pane's own width gives way");
    cx.simulate_click("chat-details-close");
    assert!(!is_over(&cx));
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
        let sheet = wire::ElementIdWire::Name("chat-create-sheet".into());
        out.retain(|path| path.contains(&root) && !path.contains(&sheet));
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
    seating(&cx, &[7, 8]);
    cx.simulate_click("chat-room-details");
    cx.run_until_parked();
    assert!(cx.find("chat-details-add-member").is_some());
    assert!(cx.has_text("Remove"));
    home(&mut cx, &view);
    cx.simulate_click("chat-sidebar-dm-8");
    cx.run_until_parked();
    cx.simulate_click("chat-room-details");
    cx.run_until_parked();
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
fn a_members_name_opens_their_profile_and_a_reader_is_offered_only_what_the_room_lets_them() {
    let shaping = [
        "chat-details-name-input",
        "chat-details-rename-button",
        "chat-details-archive",
    ];
    for owner in [7, 9] {
        let (mut cx, view) = opened();
        seating(&cx, &[7, 8]);
        let close = a_policy(4, owner, "Close", ownership::Writers::Owner);
        let general = chat::owned_key("general");
        owned(&cx, general, owner, close.clone(), vec![close]);
        cx.simulate_click("chat-room-details");
        cx.run_until_parked();
        for id in shaping {
            assert_eq!(cx.find(id).is_some(), owner == 7, "{id} for {owner}'s room");
        }
        assert_eq!(cx.has_text("Remove"), owner == 7);
        assert!(cx.find("chat-details-add-member").is_some(), "it is open");
        cx.simulate_click("chat-details-member-name-<@8>");
        cx.run_until_parked();
        let chain = view.read(|chat| chat.session.chain_id.clone());
        let profile = ducklink::mint(&chain, identity_contract::PROGRAM, &["8"]).unwrap();
        let opened = cx.host().visited(view::methods::LinkPlace::Here);
        assert_eq!(opened, [profile]);
    }
}

#[test]
fn rename_and_add_say_they_are_on_their_way_until_the_network_answers() {
    let (mut cx, view) = opened();
    seating(&cx, &[7]);
    cx.simulate_click("chat-room-details");
    cx.run_until_parked();
    cx.host().never::<Submit<::chat::Chat>>();
    cx.simulate_input("chat-details-name-input", "Lobby");
    cx.simulate_click("chat-details-rename-button");
    cx.simulate_input("chat-details-member-input", "10");
    cx.simulate_click("chat-details-add-member");
    cx.run_until_parked();
    let is_busy = |cx: &TestAppContext, id: &str| cx.interactivity(id).aria.busy;
    let pressed = ["chat-details-rename-button", "chat-details-add-member"];
    for id in pressed {
        assert!(is_busy(&cx, id), "{id}");
    }
    assert!(!is_busy(&cx, "chat-details-archive"), "nobody pressed it");
    cx.host()
        .handle::<Submit<::chat::Chat>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.host().answer_held::<Submit<::chat::Chat>>();
    cx.run_until_parked();
    view.read(|chat| assert!(chat.pressed.is_empty()));
}

#[test]
fn whom_to_add_is_found_by_name_and_picked() {
    let (mut cx, _) = opened();
    seating(&cx, &[7]);
    cx.simulate_click("chat-room-details");
    cx.run_until_parked();
    assert!(cx.find("chat-details-people").is_none(), "nothing typed");
    cx.simulate_input("chat-details-member-input", "ada");
    cx.run_until_parked();
    let add = cx.interactivity("chat-details-add-member");
    assert_eq!(add.aria.disabled, Some(true), "a name is picked, not sent");
    cx.simulate_click("chat-details-person-10");
    cx.run_until_parked();
    assert!(matches!(
        cx.host().requests::<Submit<::chat::Chat>>().pop(),
        Some(Op::SetMembership {
            principal: Principal::Account(10),
            member: true,
            ..
        })
    ));
    let typed = cx.field_text("chat-details-member-input");
    assert_eq!(typed.as_deref(), Some(""));
    cx.simulate_input("chat-details-member-input", "zed");
    cx.run_until_parked();
    assert!(cx.has_text(&words::NO_ONE_MATCHES), "{:?}", cx.texts());
}

const MEMBERS_A_PAGE: u64 = 20;

fn a_room_of(seats: u64) -> TestAppContext {
    let (cx, _) = opened();
    seat_as_many(&cx, seats);
    cx
}

fn seat_as_many(cx: &TestAppContext, seats: u64) {
    answer_both(&cx.host(), move |query| {
        Ok(match query {
            Asked::Chat(Query::Members { page: asked, .. }) => {
                let before = asked.after.map_or(0, |after| u64::from(after[0]));
                let last = seats.min((before + 1) * MEMBERS_A_PAGE);
                let rows = before * MEMBERS_A_PAGE + 1..=last;
                let next = (last < seats).then(|| vec![u8::try_from(before + 1).unwrap()]);
                Answer::Chat(Reply::Members(::chat::PageResponse {
                    next,
                    ..page(rows.map(|row| seated(100 + row)).collect())
                }))
            }
            query => chat_reply(query),
        })
    });
}

fn members_asked(cx: &TestAppContext) -> usize {
    let asked = cx.host().requests::<Ask<::chat::Chat>>();
    let members = asked.iter();
    let members = members.filter(|query| matches!(query, Query::Members { .. }));
    members.count()
}

/// The host says which lines it shows between one answer and the next, as it does on a device.
fn asked_until_the_lines_in_sight_are_read(cx: &mut TestAppContext, seats: u64) -> usize {
    let mut answered = 0;
    loop {
        let asked = members_asked(cx);
        if asked == answered {
            return asked;
        }
        answered = asked;
        seat_as_many(cx, seats);
        cx.host().answer_held::<Ask<::chat::Chat>>();
        cx.host().never::<Ask<::chat::Chat>>();
        cx.run_until_parked();
        cx.simulate_viewport(MEMBERS_A_PAGE as usize);
        cx.run_until_parked();
    }
}

#[test]
fn details_open_on_as_many_members_however_many_sit_in_the_room() {
    let opened_on = |seats| {
        let mut cx = a_room_of(seats);
        assert_eq!(members_asked(&cx), 0, "an open room lists nobody");
        cx.host().never::<Ask<::chat::Chat>>();
        cx.simulate_click("chat-room-details");
        cx.run_until_parked();
        asked_until_the_lines_in_sight_are_read(&mut cx, seats)
    };
    let (few, many) = (opened_on(200), opened_on(2_000));
    assert!((1..200 / MEMBERS_A_PAGE as usize).contains(&few), "{few}");
    assert_eq!(few, many);
}

#[test]
fn a_room_lists_every_member_as_its_details_are_scrolled() {
    let mut cx = a_room_of(100);
    cx.simulate_click("chat-room-details");
    cx.run_until_parked();
    for page in 1..=5 {
        let read = page * MEMBERS_A_PAGE as usize;
        cx.simulate_range("chat-details-lines", read - 10..read + 2);
        cx.run_until_parked();
        assert!(cx.has_text(&format!("account {}", 100 + read)));
    }
    assert_eq!(members_asked(&cx), 5);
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
        cx.host().visited(view::methods::LinkPlace::Here),
        Vec::<String>::new()
    );
}

pub(super) fn claims(cx: &TestAppContext, key: &str) -> bool {
    cx.find(key)
        .and_then(wire::Node::interactivity)
        .is_some_and(|node| node.aria.active_descendant)
}

#[test]
fn the_window_is_named_for_the_open_room() {
    use view::methods::HostTitle;
    let (mut cx, view) = opened();
    assert_eq!(cx.host().requests::<HostTitle>(), ["", "#General"]);
    cx.update(&view, |chat, _, cx| {
        cx.notify();
        chat.choose("dm-7-10".into(), cx);
    });
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<HostTitle>(),
        ["", "#General", "", "ada"],
        "empty while the name is on its way"
    );
}

#[test]
fn names_shown_stay_when_reading_them_again_is_refused() {
    let (mut cx, view) = opened();
    let named = |view: &Entity<Chat>| {
        view.read(|chat| {
            let name = chat.names().name(&Principal::Account(8));
            assert_eq!(name, Some("reviewer"));
        })
    };
    named(&view);
    cx.host()
        .refuse::<Ask<Identity>>("unreachable", "error sending request");
    cx.host().stand::<Identity>().moved();
    cx.run_until_parked();
    named(&view);
    knowing(&cx, roster());
    cx.host().stand::<Identity>().moved();
    cx.run_until_parked();
    named(&view);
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
        let hold = cx.hold("chat-thread-resize");
        hold.expect("the thread divider holds its pane").size
    };
    assert_eq!(width(&cx), 330.);
    cx.simulate_drag("chat-thread-resize", -600., 0.);
    if let Some(out) = view::testing::screens("CHAT_SCREEN_EXPORT", "chat/fixtures") {
        std::fs::write(
            out.join("thread-wide.json"),
            serde_json::to_vec(&cx.whole_frame()).unwrap(),
        )
        .unwrap();
    }
    assert_eq!(width(&cx), 930.);
    view.read(|chat| assert_eq!(chat.layout.thread, 930.));
    cx.simulate_resize(1044., 800.);
    assert_eq!(width(&cx), 704.);
    view.read(|chat| assert_eq!(chat.layout.thread, 930.));
    cx.simulate_resize(1920., 800.);
    assert_eq!(width(&cx), 930.);
    cx.simulate_drag("chat-thread-resize", 1000., 0.);
    assert_eq!(width(&cx), 280.);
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
    let (mut cx, _view) = opened();
    let named = frame::given(&cx).rooms;
    let renders = cx.renders();
    for _ in 0..3 {
        (cx.host().stand::<::conversations::Conversations>()).moved();
        cx.run_until_parked();
        assert_eq!(cx.renders(), renders, "nothing shown moved");
    }
    assert_eq!(frame::given(&cx).rooms, named);
    answer_both(&cx.host(), move |query| {
        Ok(match query {
            Asked::Chat(Query::Rooms { .. }) => Answer::Rooms(page(vec![
                channel("general", "Everyone", 3),
                channel("dm-7-8", "dm", 1),
                review_room(),
            ])),
            query => chat_reply(query),
        })
    });
    cx.host().stand::<::chat::Chat>().moved();
    cx.run_until_parked();
    assert!(cx.has_text("#Everyone"), "{:?}", cx.texts());
    assert!(
        frame::given(&cx).rooms > named,
        "the room asks its names again"
    );
}

#[test]
fn names_that_could_not_be_read_are_said_by_the_conversation_alone() {
    for touch in [false, true] {
        let mut cx = TestAppContext::new();
        configure(&mut cx);
        cx.host()
            .refuse::<Ask<Identity>>("unavailable", "no node answered");
        cx.simulate_touch(touch);
        let view = cx.open::<Chat>();
        seat(&mut cx);
        let row = match touch {
            false => "chat-sidebar-channel-general",
            true => "chat-rooms-channel-general",
        };
        cx.simulate_click(row);
        view.read(|chat| assert_eq!(chat.names().name(&Principal::Account(8)), None));
        cx.run_until_parked();
        view.read(|chat| {
            assert!(chat.room.is_some());
            assert!(chat.accounts.refused().is_some(), "touch: {touch}");
        });
        let is_said = (cx.texts().iter()).any(|text| text.contains("no node answered"));
        assert!(!is_said, "touch: {touch}, {:?}", cx.texts());
    }
}
