use super::{
    chats::{listed, peer},
    history::opened,
    server::{self, Boxed},
};
use crate::words;
use grammers_tl_types as tl;
use std::time::Duration;
use view::wire::Pans;
use view::wire::interactivity::{ScrollWheel, TouchPhase};
use view::wire::mouse::ScrollDelta;

fn drag(cx: &mut view::testing::TestAppContext, id: &str, across: f32) {
    for (phase, x) in [
        (TouchPhase::Started, 0.),
        (TouchPhase::Moved, across),
        (TouchPhase::Ended, 0.),
    ] {
        let mut wheel = ScrollWheel::from(&view::ScrollWheelEvent::default());
        wheel.delta = ScrollDelta::Pixels { x, y: 0. };
        wheel.touch_phase = phase;
        cx.simulate_scroll_wheel(id, wheel.into_gpui());
    }
}

fn bob() -> tl::enums::InputPeer {
    tl::enums::InputPeer::User(tl::types::InputPeerUser {
        user_id: 8,
        access_hash: 88,
    })
}

#[test]
fn a_chat_swiped_past_half_its_actions_archives_into_the_archived_section() {
    let (mut cx, mut server) = listed();
    drag(&mut cx, "chat-u8-swipe", -1000.);
    cx.simulate_click("chat-u8-archive");
    server.pump(&mut cx);
    let (id, request) = server.take::<tl::functions::folders::EditPeerFolders>();
    assert_eq!(
        request.folder_peers,
        vec![
            tl::types::InputFolderPeer {
                peer: bob(),
                folder_id: 1,
            }
            .into()
        ]
    );
    assert!(cx.find(words::ARCHIVED).is_none());
    server.reply(
        &mut cx,
        id,
        tl::types::Updates {
            updates: vec![tl::enums::Update::FolderPeers(
                tl::types::UpdateFolderPeers {
                    folder_peers: vec![
                        tl::types::FolderPeer {
                            peer: peer(8),
                            folder_id: 1,
                        }
                        .into(),
                    ],
                    pts: 11,
                    pts_count: 1,
                },
            )],
            users: vec![],
            chats: vec![],
            date: server::UNIX as i32,
            seq: 0,
        }
        .boxed(),
    );
    assert!(cx.find(words::ARCHIVED).is_some());
    drag(&mut cx, "chat-u8-swipe", -1000.);
    assert!(cx.has_text(words::UNARCHIVE));
}

#[test]
fn a_message_and_a_shut_chat_row_drag_only_left_so_a_swipe_right_over_them_is_back() {
    let (cx, _server) = opened();
    assert_eq!(cx.interactivity("swipe-10").pans, Some(Pans::Left));
    let (mut cx, _server) = listed();
    assert_eq!(cx.interactivity("chat-u8-swipe").pans, Some(Pans::Left));
    drag(&mut cx, "chat-u8-swipe", -1000.);
    assert_eq!(
        cx.interactivity("chat-u8-swipe").pans,
        None,
        "an open row closes with a rightward drag"
    );
}

#[test]
fn a_chat_let_go_short_of_half_springs_back_and_stops_asking_for_frames() {
    let (mut cx, _server) = listed();
    drag(&mut cx, "chat-u8-swipe", -10.);
    assert!(cx.find("chat-u8-archive").is_some());
    assert!(cx.wants_animation_frame());
    cx.simulate_animation_frame(Duration::from_millis(250));
    assert!(cx.wants_animation_frame());
    cx.simulate_animation_frame(Duration::from_millis(250));
    assert!(!cx.wants_animation_frame());
    assert!(cx.find("chat-u8-archive").is_none());
}

#[test]
fn deleting_a_chat_asks_first_then_clears_its_history_and_drops_the_row() {
    let (mut cx, mut server) = listed();
    drag(&mut cx, "chat-u8-swipe", -1000.);
    cx.simulate_click("chat-u8-delete");
    assert!(cx.has_text(&words::delete_chat_question("Bob", false)));
    cx.simulate_click("delete-chat-cancel");
    server.pump(&mut cx);
    assert!(
        server
            .find::<tl::functions::messages::DeleteHistory>()
            .is_none()
    );
    assert!(cx.find("chat-u8").is_some());
    drag(&mut cx, "chat-u8-swipe", -1000.);
    cx.simulate_click("chat-u8-delete");
    cx.simulate_click("delete-chat-confirm");
    server.pump(&mut cx);
    let (id, request) = server.take::<tl::functions::messages::DeleteHistory>();
    assert_eq!(
        (
            request.peer,
            request.max_id,
            request.revoke,
            request.just_clear
        ),
        (bob(), 0, false, false)
    );
    server.reply(
        &mut cx,
        id,
        tl::types::messages::AffectedHistory {
            pts: 11,
            pts_count: 1,
            offset: 0,
        }
        .boxed(),
    );
    assert!(cx.find("chat-u8").is_none());
}

#[test]
fn a_message_swiped_left_is_answered_by_the_next_send() {
    let (mut cx, mut server) = opened();
    drag(&mut cx, "swipe-10", -1000.);
    assert!(cx.has_text(&words::replying_to("Bob")));
    cx.simulate_click("cancel-reply");
    assert!(cx.find("replying").is_none());
    drag(&mut cx, "swipe-10", -1000.);
    cx.simulate_input("compose", "Answer");
    cx.simulate_click("send");
    server.pump(&mut cx);
    let (_, request) = server.take::<tl::functions::messages::SendMessage>();
    let Some(tl::enums::InputReplyTo::Message(reply)) = request.reply_to else {
        panic!("the send carries no reply");
    };
    assert_eq!((reply.reply_to_msg_id, reply.top_msg_id), (10, None));
    assert!(cx.find("replying").is_none());
}

#[test]
fn the_phone_marks_the_open_chat_as_a_page_over_the_list() {
    let (mut cx, mut server) = opened();
    cx.simulate_touch(true);
    cx.simulate_resize(360., 780.);
    server.pump(&mut cx);
    assert_eq!(cx.interactivity("telegram-pages").page, Some(1));
    cx.simulate_click("back");
    assert_eq!(cx.interactivity("telegram-pages").page, Some(0));
}
