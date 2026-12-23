//! A sealed room this device has not joined: what its header says of it, and why this device could
//! not enter its account; and what chat says once its settings started again.
use super::*;
use crate::sealing::{Entering, RoomSeal};
use crate::words;

fn waits(cx: &mut TestAppContext, view: &Entity<Chat>, device: Entering) {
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
            standing: Default::default(),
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
            waits(&mut cx, &view, device);
            assert!(cx.has_text(words::SEAL_WAITS), "{:?}", cx.texts());
        }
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
    waits(&mut cx, &view, device);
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
