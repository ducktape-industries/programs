//! What a sealed room's header says: that this device has not joined it, why this device could not
//! enter its account, and nothing once it reads the room; what chat says once its settings started
//! again; and who reads a room.
use conversations_sealed::Client as _;

use super::*;
use crate::sealing::{Entering, RoomSeal};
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
