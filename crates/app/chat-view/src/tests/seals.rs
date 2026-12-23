//! A sealed room this device waits to be let in: what its header says, and the press that starts the
//! room again; and what chat says once its settings started again.
use view::methods::KeyMlsTurn;

use super::*;
use crate::sealing::RoomSeal;
use crate::words;

fn waits(cx: &mut TestAppContext, view: &Entity<Chat>, within: bool, may_commit: bool) {
    cx.update(view, |chat, _, cx| {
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
                may_commit,
                within,
                ..Default::default()
            },
            starting: false,
            keys: Default::default(),
        };
        let seal = std::rc::Rc::new(std::cell::RefCell::new(seal));
        chat.seals.rooms.insert("general".into(), seal);
        cx.notify();
    });
    cx.run_until_parked();
}

#[test]
fn a_room_this_device_waits_for_starts_again_at_a_press_on_a_desktop_and_a_phone() {
    for (mut cx, view) in [opened(), super::phone::in_general()] {
        waits(&mut cx, &view, true, true);
        let waited = words::SEAL_WAITS_FOR_A_MEMBER;
        assert!(cx.has_text(waited), "{:?}", cx.texts());
        assert!(cx.has_text(words::SEAL_NOBODY), "{:?}", cx.texts());
        view.read(|chat| assert!(chat.notice.is_empty(), "{}", chat.notice));
        cx.host()
            .refuse::<KeyMlsTurn>("unknown_request", "unknown request `key.mls_turn`");
        cx.simulate_click("chat-room-start-again");
        cx.run_until_parked();
        view.read(|chat| {
            assert!(
                !chat.notice.is_empty(),
                "a start this app refuses says why at the press"
            );
        });
    }
}

#[test]
fn a_device_that_may_not_write_the_room_or_is_not_in_its_account_yet_waits_with_no_start() {
    let member = (true, false, words::SEAL_WAITS_FOR_A_MEMBER);
    let send = (false, true, words::SEAL_WAITS_FOR_A_SEND);
    for (within, may_commit, waited) in [member, send] {
        let (mut cx, view) = opened();
        waits(&mut cx, &view, within, may_commit);
        assert!(cx.has_text(waited), "{:?}", cx.texts());
        assert!(!cx.has_text(words::SEAL_NOBODY), "{:?}", cx.texts());
        assert!(cx.find("chat-room-start-again").is_none());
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
