//! Archived channels leave the room lists as they are archived and come
//! back unarchived; a link or the open room still reaches one.
use super::room::claims;
use super::*;

fn archived(mut info: ChannelInfo) -> ChannelInfo {
    info.channel.archived = true;
    info
}

fn answer(cx: &TestAppContext, rooms: Vec<ChannelInfo>) {
    cx.host()
        .handle::<Ask<::chat::Chat>>(rooms_alone(move |query| {
            Ok(match query {
                Query::Channels { .. } => Reply::Channels(page(rooms.clone())),
                query => chat_reply(query),
            })
        }));
}

fn desk(rooms: Vec<ChannelInfo>) -> (TestAppContext, Entity<Chat>) {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    answer(&cx, rooms);
    let view = cx.open::<Chat>();
    seat(&mut cx);
    cx.run_until_parked();
    (cx, view)
}

fn archiving(id: &str) -> Vec<Vec<u8>> {
    vec![chat::tables::CHANNELS.key(&id.to_owned())]
}

fn listed(view: &Entity<Chat>) -> Vec<String> {
    view.read(|chat| chat.room_list().ids())
}

#[test]
fn an_archived_channel_is_listed_in_neither_tree() {
    let rooms = vec![
        channel("general", "General", 3),
        archived(channel("old", "Old", 0)),
        channel("dm-7-8", "dm", 1),
    ];
    let (mut cx, view) = desk(rooms);
    assert_eq!(listed(&view), ["general", "dm-7-8"]);
    assert!(cx.find("chat-sidebar-channel-general").is_some());
    assert!(cx.find("chat-sidebar-channel-old").is_none());
    cx.simulate_touch(true);
    assert!(cx.find("chat-rooms-channel-general").is_some());
    assert!(cx.find("chat-rooms-channel-old").is_none());
    view.read(|chat| {
        let ids = chat.room_list().ids();
        assert!(!ids.contains(&"old".to_owned()), "{ids:?}");
    });
}

#[test]
fn archiving_hides_a_room_as_its_block_lands_and_unarchiving_brings_it_back() {
    let general = channel("general", "General", 3);
    let other = channel("other", "Other", 0);
    let (mut cx, view) = desk(vec![general.clone(), other.clone()]);
    let changes = cx.host().stream::<Changes<::chat::Chat>>();
    assert!(cx.find("chat-sidebar-channel-other").is_some());
    answer(&cx, vec![general.clone(), archived(other.clone())]);
    changes.send(block(4, archiving("other")));
    cx.run_until_parked();
    assert!(cx.find("chat-sidebar-channel-other").is_none());
    assert_eq!(listed(&view), ["general"]);
    answer(&cx, vec![general, other]);
    changes.send(block(5, archiving("other")));
    cx.run_until_parked();
    assert!(cx.find("chat-sidebar-channel-other").is_some());
    assert_eq!(listed(&view), ["general", "other"]);
}

#[test]
fn the_open_room_archived_stays_open_and_the_arrows_take_the_next_room() {
    let rooms = vec![
        channel("alpha", "Alpha", 0),
        channel("general", "General", 3),
        channel("zed", "Zed", 0),
        channel("dm-7-8", "dm", 1),
    ];
    let (mut cx, view) = desk(rooms.clone());
    let changes = cx.host().stream::<Changes<::chat::Chat>>();
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    assert!(cx.find("draft-general/editor").is_some());
    let mut gone = rooms;
    gone[1].channel.archived = true;
    answer(&cx, gone);
    changes.send(block(4, archiving("general")));
    cx.run_until_parked();
    view.read(|chat| assert_eq!(chat.room.as_ref().unwrap().id, "general"));
    assert!(cx.find("chat-room-archived").is_some());
    assert!(cx.find("draft-general/editor").is_none(), "read-only");
    assert!(cx.find("chat-sidebar-channel-general").is_none());
    assert!(claims(&cx, "chat-sidebar-channel-zed"));
    cx.simulate_focus("chat-sidebar-rooms-list");
    cx.simulate_key_down("chat-sidebar-rooms-list", "down");
    assert!(claims(&cx, "chat-sidebar-dm-8"));
    cx.simulate_key_down("chat-sidebar-rooms-list", "enter");
    cx.run_until_parked();
    view.read(|chat| assert_eq!(chat.room.as_ref().unwrap().id, "dm-7-8"));
}

#[test]
fn the_last_channel_hidden_hands_its_row_to_the_one_before() {
    let rooms = vec![
        channel("alpha", "Alpha", 0),
        channel("general", "General", 3),
        archived(channel("zed", "Zed", 0)),
        channel("dm-7-8", "dm", 1),
    ];
    let (mut cx, view) = desk(rooms);
    cx.update(&view, |chat, _, cx| {
        chat.rooms_cursor = Some(crate::room_list::Spot::Room("zed".into()));
        cx.notify();
    });
    cx.run_until_parked();
    assert!(claims(&cx, "chat-sidebar-channel-general"));
}

#[test]
fn a_link_still_opens_an_archived_channel_read_only() {
    let rooms = vec![
        channel("general", "General", 3),
        archived(channel("old", "Old", 0)),
    ];
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    answer(&cx, rooms);
    let routes = cx.host().stream::<view::methods::HostRoute>();
    let view = cx.open::<Chat>();
    seat(&mut cx);
    let link = crate::links::channel_link("testnet#0a1b2c3d", "old", None).unwrap();
    routes.send(ducklink::Link::parse(&link).unwrap().tail.join("/"));
    cx.run_until_parked();
    view.read(|chat| assert_eq!(chat.room.as_ref().unwrap().id, "old"));
    assert!(cx.find("chat-room-archived").is_some());
    assert!(cx.find("draft-old/editor").is_none(), "read-only");
    assert!(cx.find("chat-sidebar-channel-old").is_none());
}

#[test]
fn an_archived_rooms_thread_draws_the_rooms_strip_with_its_unarchive_and_margin() {
    let (mut cx, view) = opened();
    message::hover(&mut cx, &view, 1);
    cx.simulate_click("chat-message-m1-thread");
    cx.run_until_parked();
    assert!(cx.find("draft-general/1/editor").is_some());
    cx.update(&view, |chat, _, cx| {
        let rooms = chat.channels.ready_mut().expect("the rooms are read");
        let general = rooms
            .iter_mut()
            .find(|info| info.channel.id == "general")
            .expect("general is listed");
        general.channel.archived = true;
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.find("chat-thread-pane").is_some());
    assert!(cx.find("draft-general/1/editor").is_none(), "read-only");
    let margin = |cx: &TestAppContext, id: &str| {
        let Some(wire::Node::Container(node)) = cx.find(id) else {
            panic!("{id} must be drawn");
        };
        cx.styles()[node.style].margin.clone()
    };
    assert_eq!(
        margin(&cx, "chat-thread-write-refusal"),
        margin(&cx, "chat-room-write-refusal")
    );
    cx.simulate_click("chat-thread-unarchive");
    assert!(matches!(
        cx.host().requests::<Submit<::chat::Chat>>().pop(),
        Some(Op::SetChannelArchived {
            archived: false,
            ..
        })
    ));
}

#[test]
fn the_desks_notice_bars_wrap_their_words_in_the_pane() {
    let (mut cx, view) = opened();
    message::hover(&mut cx, &view, 1);
    cx.simulate_click("chat-message-m1-thread");
    cx.run_until_parked();
    cx.update(&view, |chat, _, cx| {
        let rooms = chat.channels.ready_mut().expect("the rooms are read");
        let general = rooms
            .iter_mut()
            .find(|info| info.channel.id == "general")
            .expect("general is listed");
        general.channel.archived = true;
        chat.notice = "This channel is archived — reactions are closed.".into();
        cx.notify();
    });
    cx.run_until_parked();
    for id in [
        "chat-room-notice",
        "chat-room-write-refusal",
        "chat-thread-write-refusal",
    ] {
        let Some(wire::Node::Container(bar)) = cx.find(id) else {
            panic!("{id} must be drawn");
        };
        let Some(wire::Node::Container(words)) = bar.children.first() else {
            panic!("{id} leads with its words");
        };
        assert_eq!(
            cx.styles()[words.style].min_size.width,
            Some(px(0.).into()),
            "{id} lets its words shrink to the pane and wrap"
        );
    }
}
