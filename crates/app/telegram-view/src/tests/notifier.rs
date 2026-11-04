use super::{
    chats::{listed, message, peer},
    server::{self, Boxed, Server},
};
use crate::Account;
use crate::auth::decode;
use crate::chats::{self, Peer};
use crate::notifier::{CHECKPOINT, TelegramNotices};
use crate::protocol::DcKey;
use crate::updates::Position;
use grammers_tl_types::{self as tl, Identifiable, Serializable};
use std::collections::BTreeMap;
use view::methods::*;
use view::testing::TestNotifier;

const AUTH_KEY: [u8; 256] = [5; 256];
const MUTED_FOR_GOOD: Option<i32> = Some(i32::MAX);

fn signed_in() -> (TestNotifier<TelegramNotices>, Server) {
    signed_in_with_private_chats_muted_until(None)
}

fn signed_in_with_private_chats_muted_until(
    users: Option<i32>,
) -> (TestNotifier<TelegramNotices>, Server) {
    let mut cx = TestNotifier::<TelegramNotices>::new();
    let host = cx.host();
    host.handle::<HostRandom>(|n| Ok(vec![19; n as usize]));
    host.handle::<ChainStatus>(|_| {
        Ok(NodeStatus {
            time: server::UNIX as u64 * 1000,
            ..Default::default()
        })
    });
    host.keep(
        "account",
        &Account {
            home: 2,
            user: Some(1),
        },
    );
    host.keep_secret(
        "keys",
        &BTreeMap::from([(
            2u8,
            DcKey {
                key: AUTH_KEY,
                salt: 3,
                offset: 0,
            },
        )]),
    );
    host.keep(
        "peers",
        &BTreeMap::from([
            (
                Peer::User(8),
                chats::merged(None, "Bob".into(), Some(88), false),
            ),
            (
                Peer::Channel(9),
                chats::merged(None, "Club".into(), Some(99), false),
            ),
        ]),
    );
    cx.start();
    host.stream::<HostSession>().send(Session {
        chain_id: "test#0102030a".into(),
        signer: "a key".into(),
        ..Default::default()
    });
    cx.run_until_parked();
    let mut server = Server::default();
    server.key = Some(AUTH_KEY);
    server.opened(&mut cx);
    let (id, _) = server.take::<tl::functions::updates::GetState>();
    server.reply(
        &mut cx,
        id,
        tl::types::updates::State {
            pts: 10,
            qts: 0,
            date: server::UNIX as i32,
            seq: 1,
            unread_count: 0,
        }
        .boxed(),
    );
    for _ in 0..3 {
        let (id, asked) = server.take::<tl::functions::account::GetNotifySettings>();
        let until = match asked.peer {
            tl::enums::InputNotifyPeer::InputNotifyUsers => users,
            tl::enums::InputNotifyPeer::InputNotifyChats
            | tl::enums::InputNotifyPeer::InputNotifyBroadcasts => None,
            other => panic!("asked a chat's settings before any message: {other:?}"),
        };
        server.reply(&mut cx, id, settings(until));
    }
    (cx, server)
}

fn new_message(id: i32, pts: i32, out: bool, text: &str) -> Vec<u8> {
    let mut message = message(id, peer(8), peer(8), server::UNIX as i32, text);
    if let tl::enums::Message::Message(message) = &mut message {
        message.out = out;
    }
    short(tl::enums::Update::NewMessage(tl::types::UpdateNewMessage {
        message,
        pts,
        pts_count: 1,
    }))
}

fn club() -> tl::enums::Peer {
    tl::enums::Peer::Channel(tl::types::PeerChannel { channel_id: 9 })
}

fn club_message(id: i32, text: &str) -> tl::enums::Message {
    message(id, club(), peer(8), server::UNIX as i32, text)
}

fn new_club_message(id: i32, pts: i32, text: &str) -> Vec<u8> {
    short(tl::enums::Update::NewChannelMessage(
        tl::types::UpdateNewChannelMessage {
            message: club_message(id, text),
            pts,
            pts_count: 1,
        },
    ))
}

fn short(update: tl::enums::Update) -> Vec<u8> {
    tl::types::UpdateShort {
        update,
        date: server::UNIX as i32,
    }
    .boxed()
}

fn bob_read_up_to(max_id: i32, pts: i32) -> tl::enums::Update {
    tl::enums::Update::ReadHistoryInbox(tl::types::UpdateReadHistoryInbox {
        folder_id: None,
        peer: peer(8),
        top_msg_id: None,
        max_id,
        still_unread_count: 0,
        pts,
        pts_count: 1,
    })
}

fn settings(mute_until: Option<i32>) -> Vec<u8> {
    let mut bytes = tl::types::PeerNotifySettings::CONSTRUCTOR_ID
        .to_le_bytes()
        .to_vec();
    match mute_until {
        Some(until) => {
            (1u32 << 2).serialize(&mut bytes);
            until.serialize(&mut bytes);
        }
        None => 0u32.serialize(&mut bytes),
    }
    bytes
}

fn deliver(server: &mut Server, cx: &mut TestNotifier<TelegramNotices>, body: Vec<u8>) {
    server.send(cx, body);
    server.pump(cx);
}

fn posted(cx: &TestNotifier<TelegramNotices>) -> Vec<String> {
    cx.host()
        .requests::<NotifyPost>()
        .into_iter()
        .map(|notice| notice.body)
        .collect()
}

#[test]
fn a_message_from_someone_else_is_one_notice_until_it_is_read() {
    let (mut cx, mut server) = signed_in();
    assert_eq!(cx.host().kept::<Position>(CHECKPOINT).unwrap().pts, 10);
    deliver(&mut server, &mut cx, new_message(11, 11, false, "Lunch?"));
    let (id, asked) = server.take::<tl::functions::account::GetNotifySettings>();
    assert_eq!(
        asked.peer,
        tl::enums::InputNotifyPeer::Peer(tl::types::InputNotifyPeer {
            peer: tl::enums::InputPeer::User(tl::types::InputPeerUser {
                user_id: 8,
                access_hash: 88,
            }),
        })
    );
    server.reply(&mut cx, id, settings(None));
    let notices = cx.host().requests::<NotifyPost>();
    assert_eq!(notices.len(), 1);
    assert_eq!(
        (
            notices[0].title.as_str(),
            notices[0].body.as_str(),
            notices[0].tag.as_str()
        ),
        ("Bob", "Lunch?", "u8")
    );
    assert_eq!(notices[0].link, "duck://test-0102030a/telegram/u8/11");
    deliver(&mut server, &mut cx, new_message(11, 11, false, "Lunch?"));
    deliver(&mut server, &mut cx, new_message(12, 12, true, "Sure"));
    assert_eq!(posted(&cx), ["Lunch?"]);
    assert!(
        server
            .find::<tl::functions::account::GetNotifySettings>()
            .is_none()
    );
    deliver(&mut server, &mut cx, short(bob_read_up_to(11, 13)));
    assert_eq!(cx.host().requests::<NotifySeen>(), ["u8"]);
    assert_eq!(cx.host().kept::<Position>(CHECKPOINT).unwrap().pts, 13);
    assert!(cx.host().kept::<Position>("updates").is_none());
    assert!(cx.host().kept::<Account>("account").is_some());
}

#[test]
fn a_chats_notices_share_its_tag_and_go_down_once_every_one_is_read() {
    let (mut cx, mut server) = signed_in();
    deliver(&mut server, &mut cx, new_message(11, 11, false, "Lunch?"));
    let (id, _) = server.take::<tl::functions::account::GetNotifySettings>();
    server.reply(&mut cx, id, settings(None));
    deliver(&mut server, &mut cx, new_message(12, 12, false, "Noon?"));
    let notices = cx.host().requests::<NotifyPost>();
    let tags_and_links: Vec<(&str, &str)> = notices
        .iter()
        .map(|notice| (notice.tag.as_str(), notice.link.as_str()))
        .collect();
    assert_eq!(
        tags_and_links,
        [
            ("u8", "duck://test-0102030a/telegram/u8/11"),
            ("u8", "duck://test-0102030a/telegram/u8/12")
        ]
    );
    deliver(&mut server, &mut cx, short(bob_read_up_to(11, 13)));
    assert!(cx.host().requests::<NotifySeen>().is_empty());
    deliver(&mut server, &mut cx, short(bob_read_up_to(12, 14)));
    assert_eq!(cx.host().requests::<NotifySeen>(), ["u8"]);
}

#[test]
fn a_muted_chat_posts_nothing() {
    let (mut cx, mut server) = signed_in();
    deliver(&mut server, &mut cx, new_message(11, 11, false, "Quiet"));
    let (id, _) = server.take::<tl::functions::account::GetNotifySettings>();
    server.reply(&mut cx, id, settings(MUTED_FOR_GOOD));
    deliver(
        &mut server,
        &mut cx,
        new_message(12, 12, false, "Still quiet"),
    );
    assert!(posted(&cx).is_empty());
    assert!(
        server
            .find::<tl::functions::account::GetNotifySettings>()
            .is_none()
    );
}

#[test]
fn a_chat_with_no_setting_of_its_own_follows_its_kinds_until_it_is_unmuted() {
    let (mut cx, mut server) = signed_in_with_private_chats_muted_until(MUTED_FOR_GOOD);
    deliver(&mut server, &mut cx, new_message(11, 11, false, "Quiet"));
    let (id, _) = server.take::<tl::functions::account::GetNotifySettings>();
    server.reply(&mut cx, id, settings(None));
    assert!(posted(&cx).is_empty());
    let unmuted = tl::enums::Update::NotifySettings(tl::types::UpdateNotifySettings {
        peer: tl::enums::NotifyPeer::Peer(tl::types::NotifyPeer { peer: peer(8) }),
        notify_settings: decode(&settings(Some(0))).unwrap(),
    });
    deliver(&mut server, &mut cx, short(unmuted));
    deliver(&mut server, &mut cx, new_message(12, 12, false, "Heard"));
    assert_eq!(posted(&cx), ["Heard"]);
}

#[test]
fn a_chat_it_cannot_ask_about_follows_its_kind_at_once() {
    let (mut cx, mut server) = signed_in();
    let stranger = message(11, peer(7), peer(7), server::UNIX as i32, "Hi there");
    let update = tl::enums::Update::NewMessage(tl::types::UpdateNewMessage {
        message: stranger,
        pts: 11,
        pts_count: 1,
    });
    deliver(&mut server, &mut cx, short(update));
    assert_eq!(posted(&cx), ["Hi there"]);
    assert!(
        server
            .find::<tl::functions::account::GetNotifySettings>()
            .is_none()
    );
}

#[test]
fn a_gap_is_caught_up_from_the_notifiers_own_checkpoint_without_what_was_read() {
    let (mut cx, mut server) = signed_in();
    deliver(
        &mut server,
        &mut cx,
        new_message(14, 14, false, "After a gap"),
    );
    let (id, asked) = server.take::<tl::functions::updates::GetDifference>();
    assert_eq!(asked.pts, 10);
    server.reply(
        &mut cx,
        id,
        tl::types::updates::Difference {
            new_messages: vec![
                message(11, peer(8), peer(8), server::UNIX as i32, "Read elsewhere"),
                message(12, peer(8), peer(8), server::UNIX as i32, "Missed"),
            ],
            new_encrypted_messages: vec![],
            other_updates: vec![bob_read_up_to(11, 13)],
            chats: vec![],
            users: vec![],
            state: tl::enums::updates::State::State(tl::types::updates::State {
                pts: 14,
                qts: 0,
                date: server::UNIX as i32,
                seq: 2,
                unread_count: 1,
            }),
        }
        .boxed(),
    );
    let (id, _) = server.take::<tl::functions::account::GetNotifySettings>();
    server.reply(&mut cx, id, settings(None));
    assert_eq!(posted(&cx), ["Missed"]);
    assert!(cx.host().requests::<NotifySeen>().is_empty());
    assert_eq!(cx.host().kept::<Position>(CHECKPOINT).unwrap().pts, 14);
}

#[test]
fn a_reconnect_asks_again_for_the_settings_a_held_message_waits_on() {
    let (mut cx, mut server) = signed_in();
    deliver(&mut server, &mut cx, new_message(11, 11, false, "Held"));
    server.take::<tl::functions::account::GetNotifySettings>();
    cx.host()
        .stream::<SocketConnect>()
        .send(SocketItem::Closed {
            code: 1006,
            reason: String::new(),
        });
    cx.run_until_parked();
    for _ in 0..5 {
        cx.host().stream::<ClockTicks>().send(());
        cx.run_until_parked();
    }
    server.opened(&mut cx);
    let (id, asked) = server.take::<tl::functions::account::GetNotifySettings>();
    assert!(
        matches!(asked.peer, tl::enums::InputNotifyPeer::Peer(_)),
        "{:?}",
        asked.peer
    );
    server.reply(&mut cx, id, settings(None));
    assert_eq!(posted(&cx), ["Held"]);
}

#[test]
fn a_channel_gap_is_caught_up_from_the_channels_own_counter() {
    let (mut cx, mut server) = signed_in();
    deliver(&mut server, &mut cx, new_club_message(5, 5, "First"));
    let (id, _) = server.take::<tl::functions::account::GetNotifySettings>();
    server.reply(&mut cx, id, settings(None));
    deliver(&mut server, &mut cx, new_club_message(8, 8, "Live"));
    let (id, asked) = server.take::<tl::functions::updates::GetChannelDifference>();
    assert_eq!(asked.pts, 5);
    assert_eq!(
        asked.channel,
        tl::enums::InputChannel::Channel(tl::types::InputChannel {
            channel_id: 9,
            access_hash: 99,
        })
    );
    server.reply(
        &mut cx,
        id,
        tl::types::updates::ChannelDifference {
            r#final: true,
            pts: 8,
            timeout: None,
            new_messages: vec![club_message(6, "Missed"), club_message(8, "Live")],
            other_updates: vec![],
            chats: vec![],
            users: vec![],
        }
        .boxed(),
    );
    let bodies = posted(&cx);
    assert_eq!(bodies.len(), 3, "{bodies:?}");
    for (body, words) in bodies.iter().zip(["First", "Missed", "Live"]) {
        assert!(body.ends_with(words), "{body}");
    }
    assert_eq!(
        cx.host().kept::<Position>(CHECKPOINT).unwrap().channels[&9],
        8
    );
}

#[test]
fn signing_out_in_the_view_closes_the_notifiers_session() {
    let (mut cx, _server) = signed_in();
    assert!(cx.host().stream::<SocketConnect>().subscribed());
    cx.host().keep(
        "account",
        &Account {
            home: 2,
            user: None,
        },
    );
    cx.host()
        .stream::<StoreChanges>()
        .send("account".to_owned());
    cx.run_until_parked();
    assert!(!cx.host().stream::<SocketConnect>().subscribed());
}

#[test]
fn a_notice_link_opens_its_chat() {
    let (mut cx, mut server) = listed();
    cx.host().stream::<HostRoute>().send("u8/11".to_owned());
    server.pump(&mut cx);
    let (_, request) = server.take::<tl::functions::messages::GetHistory>();
    assert_eq!(
        request.peer,
        tl::enums::InputPeer::User(tl::types::InputPeerUser {
            user_id: 8,
            access_hash: 88,
        })
    );
}
