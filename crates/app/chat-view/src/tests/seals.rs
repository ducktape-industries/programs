//! What a room's header says of its seal: that this device has not joined it, why this device could
//! not enter its account, that an agent's room is never sealed, and nothing over a person's room read
//! or unsealed; what chat says once its settings started again; and who reads a room.
use conversations_sealed::Client as _;

use super::dms::{desk, dm_id, hand, three_dms};
use super::*;
use crate::sealing::{Entering, Read, RoomSeal};
use crate::words;

fn stands(cx: &mut TestAppContext, view: &Entity<Chat>, device: Entering, joined: bool) {
    cx.update(view, |chat, _, cx| {
        chat.seals.device = device;
        let seal = RoomSeal {
            slot: chat.seals.slot.clone(),
            channel: "general".into(),
            me: 7,
            group: Some(conversations::Group {
                group_id: vec![1],
                epoch: 0,
                leaves: Vec::new(),
                behind: false,
                seated: Vec::new(),
            }),
            standing: conversations_sealed::Standing {
                joined,
                ..Default::default()
            },
            keys: Default::default(),
        };
        let seal = std::rc::Rc::new(std::cell::RefCell::new(seal));
        chat.seals.rooms.insert("general".into(), seal);
        cx.notify();
    });
    cx.run_until_parked();
}

#[test]
fn a_room_this_device_has_not_joined_says_a_message_joins_it_on_a_desktop_and_a_phone() {
    for (mut cx, view) in [opened(), super::phone::in_general()] {
        for device in [Entering::Within, Entering::Waiting] {
            stands(&mut cx, &view, device, false);
            assert!(cx.has_text(words::SEAL_WAITS), "{:?}", cx.texts());
        }
    }
}

#[test]
fn a_sealed_room_this_device_reads_has_no_line_of_its_seal_on_a_desktop_and_a_phone() {
    for (mut cx, view) in [opened(), super::phone::in_general()] {
        stands(&mut cx, &view, Entering::Within, false);
        assert!(cx.find("chat-room-seal").is_some(), "{:?}", cx.texts());
        stands(&mut cx, &view, Entering::Within, true);
        assert!(cx.find("chat-room-seal").is_none(), "{:?}", cx.texts());
    }
}

#[test]
fn a_device_refused_its_account_says_why_over_the_room_with_nothing_pressed() {
    let (mut cx, view) = opened_with(|cx| {
        cx.host()
            .refuse::<view::methods::KeyMls>("wrong_state", "the key store is locked");
    });
    let device = view.read(|chat| chat.seals.device.clone());
    let Entering::Refused(why) = &device else {
        panic!("the key store refused, yet this device is {device:?}");
    };
    assert!(why.to_lowercase().contains("key store is locked"), "{why}");
    let said = words::not_in_the_account(why);
    stands(&mut cx, &view, device, false);
    assert!(cx.has_text(&said), "{:?}", cx.texts());
}

fn in_the_direct_room_of(peer: u64, device: Entering) -> [(TestAppContext, Entity<Chat>); 2] {
    let on_a_desktop = (desk(three_dms(), Vec::new()), "chat-sidebar");
    let on_a_phone = (hand(three_dms(), Vec::new()), "chat-rooms");
    [on_a_desktop, on_a_phone].map(|((mut cx, view), list)| {
        cx.host().never::<view::methods::KeyMls>();
        cx.update(&view, |chat, _, _| chat.seals.device = device.clone());
        cx.simulate_click(&format!("{list}-dm-{peer}"));
        cx.run_until_parked();
        view.read(|chat| assert_eq!(chat.room_id(), dm_id(peer)));
        (cx, view)
    })
}

#[test]
fn a_persons_direct_room_has_no_line_of_its_seal_while_it_is_read_nor_once_it_reads_unsealed() {
    for device in [Entering::Unread, Entering::Within] {
        for (mut cx, view) in in_the_direct_room_of(10, device.clone()) {
            assert!(cx.find("chat-room-seal").is_none(), "{:?}", cx.texts());
            cx.update(&view, |chat, _, cx| {
                let unsealed = Read::Open {
                    sealable: false,
                    peer_live: false,
                    offered: Vec::new(),
                };
                chat.seal_read(dm_id(10), Ok(unsealed), cx);
            });
            cx.run_until_parked();
            assert!(cx.find("chat-room-seal").is_none(), "{:?}", cx.texts());
        }
    }
}

#[test]
fn a_persons_direct_room_says_why_this_device_is_refused_its_account() {
    let why = "the key store is locked".to_owned();
    let said = words::not_in_the_account(&why);
    for (cx, _view) in in_the_direct_room_of(10, Entering::Refused(why)) {
        assert!(cx.has_text(&said), "{:?}", cx.texts());
    }
}

#[test]
fn an_agents_direct_room_says_it_is_not_encrypted_before_its_seal_is_read() {
    let said = words::not_sealed("reviewer");
    for (cx, _view) in in_the_direct_room_of(8, Entering::Within) {
        assert!(cx.has_text(&said), "{:?}", cx.texts());
    }
}

#[test]
fn chat_settings_that_started_again_say_so_until_put_away_on_a_desktop_and_a_phone() {
    const NOTE: &str = "files-settings/started-again";
    for (mut cx, view) in [opened(), super::phone::in_general()] {
        cx.host().keep(NOTE, &true);
        cx.update(&view, |chat, _, cx| chat.load_kept(cx));
        cx.run_until_parked();
        let said = words::SETTINGS_STARTED_AGAIN;
        assert!(cx.has_text(said), "{:?}", cx.texts());
        cx.simulate_click("chat-settings-started-again-dismiss");
        cx.run_until_parked();
        assert!(!cx.has_text(said), "{:?}", cx.texts());
        assert_eq!(cx.host().kept::<bool>(NOTE), None);
    }
}

#[test]
fn a_members_only_room_is_read_by_those_seated_in_it_and_not_by_an_owner_who_left() {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    knowing(&cx, Vec::new());
    let seat = |principal| chat::MemberRow {
        principal,
        height: 1,
        time: 1,
    };
    answer_both(&cx.host(), move |query| {
        Ok(match query {
            Asked::Chat(Query::Rooms { .. }) => {
                let mut room = channel("general", "General", 0);
                room.channel.post_policy = PostPolicy::MembersOnly;
                room.channel.owner = Principal::Account(9);
                Answer::Rooms(page(vec![room]))
            }
            Asked::Chat(Query::Members { .. }) => Answer::Chat(Reply::Members(page(
                [7, 8].map(Principal::Account).map(seat).to_vec(),
            ))),
            query => chat_reply(query),
        })
    });
    let view = cx.open::<Chat>();
    super::seat(&mut cx);
    let read = Rc::new(RefCell::new(None));
    let kept = read.clone();
    cx.update(&view, |_, _, cx| {
        cx.spawn(async move |_, cx| {
            let readers = crate::member::Rooms::readers(&cx.host(), "general").await;
            *kept.borrow_mut() = Some(readers.unwrap().accounts);
        })
        .detach();
    });
    cx.run_until_parked();
    assert_eq!(*read.borrow(), Some(Some(vec![7, 8])));
}
