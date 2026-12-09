//! The author card from a phone message header.
use super::*;

#[test]
fn both_header_targets_open_the_senders_card_on_touch() {
    for (message, account, name) in [(1, 7, "eddy"), (2, 8, "reviewer")] {
        for target in ["avatar", "author"] {
            let (mut cx, view) = in_general();
            let id = format!("chat-message-m{message}-{target}");
            let control = cx.interactivity(&id);
            assert_eq!(control.role, Some(view::Role::Button));
            assert_eq!(
                control.aria.label.as_deref(),
                Some(format!("Open {name}’s card").as_str())
            );
            assert!(control.focusable);
            assert!(control.consumes_click);
            tap(&mut cx, &id);
            cx.run_until_parked();
            assert!(cx.host().requests::<view::methods::LinkOpen>().is_empty());
            view.read(|chat| {
                let menu = chat.menu.as_ref().expect("the card");
                assert_eq!((menu.seq, menu.mode), (message, crate::Mode::Profile));
            });
            assert!(cx.find("chat-card-sheet").is_some());
            assert!(cx.find("chat-actions-sheet").is_none());
            let offers_message = cx.find("chat-card-send-message").is_some();
            assert_eq!(
                offers_message,
                account != 7,
                "{name}: not on the reader's own"
            );
            tap(&mut cx, "chat-card-open-profile");
            cx.run_until_parked();
            assert_eq!(
                cx.host().requests::<view::methods::LinkOpen>(),
                vec![format!("duck://testnet-0a1b2c3d/identity/{account}")]
            );
            view.read(|chat| assert!(chat.menu.is_none()));
        }
    }
}

#[test]
fn a_body_tap_stays_in_the_room_and_a_long_press_opens_actions() {
    let (mut cx, _) = in_general();
    tap(&mut cx, "chat-message-m1-row");
    cx.run_until_parked();
    assert!(cx.host().requests::<view::methods::LinkOpen>().is_empty());
    assert!(cx.find("chat-actions-sheet").is_none());
    long_press(&mut cx, "chat-message-m1-row");
    cx.run_until_parked();
    assert!(cx.find("chat-actions-sheet").is_some());
    assert!(cx.host().requests::<view::methods::LinkOpen>().is_empty());
}

#[test]
fn a_thread_header_opens_its_senders_card() {
    let (mut cx, view) = in_general();
    let mut root = row(1, 7, "hello");
    root.reply_count = 1;
    rows_are(&mut cx, &view, vec![root]);
    cx.simulate_click("chat-message-m1-replies");
    cx.run_until_parked();
    assert!(cx.find("chat-thread-page").is_some());
    tap(&mut cx, "chat-message-m1-author");
    cx.run_until_parked();
    assert!(cx.find("chat-card-sheet").is_some());
    tap(&mut cx, "chat-card-open-profile");
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<view::methods::LinkOpen>(),
        vec!["duck://testnet-0a1b2c3d/identity/7".to_string()]
    );
}

#[test]
fn mentioning_someone_in_text_keeps_the_existing_profile_route() {
    let (mut cx, view) = in_general();
    let mut message = row(1, 7, "@reviewer");
    message.blocks = vec![conversations::Block::Paragraph(vec![conversations::Span {
        text: "@reviewer".into(),
        marks: vec![conversations::Mark::Mention(Principal::Account(8))],
    }])];
    rows_are(&mut cx, &view, vec![message]);
    cx.simulate_rich_click("chat-message-m1-block-0", 0);
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<view::methods::LinkOpen>(),
        vec!["duck://testnet-0a1b2c3d/identity/8".to_string()]
    );
}

#[test]
fn header_controls_accept_keyboard_activation() {
    for target in ["avatar", "author"] {
        for button in [
            wire::click::KeyboardButton::Enter,
            wire::click::KeyboardButton::Space,
        ] {
            let (mut cx, view) = in_general();
            let id = format!("chat-message-m1-{target}");
            cx.simulate_focus(&id);
            let handler = cx.interactivity(&id).on_click.unwrap();
            cx.tick(vec![wire::Event::Click {
                handler,
                event: wire::click::Click::Keyboard {
                    button,
                    bounds: Default::default(),
                },
            }]);
            cx.run_until_parked();
            assert!(cx.host().requests::<view::methods::LinkOpen>().is_empty());
            view.read(|chat| {
                let mode = chat.menu.as_ref().map(|menu| menu.mode);
                assert_eq!(mode, Some(crate::Mode::Profile));
            });
        }
    }
}

#[test]
fn a_non_account_sender_does_not_acquire_a_local_profile_control() {
    let (mut cx, view) = in_general();
    let mut message = row(1, 7, "system");
    message.author = Principal::Root;
    rows_are(&mut cx, &view, vec![message]);
    for target in ["avatar", "author"] {
        let control = cx.interactivity(&format!("chat-message-m1-{target}"));
        assert!(control.on_click.is_none());
        assert_ne!(control.role, Some(view::Role::Button));
    }
    assert!(cx.host().requests::<view::methods::LinkOpen>().is_empty());
}

#[test]
fn the_sender_name_keeps_its_text_line_height_beside_the_avatar_target() {
    let (cx, _) = in_general();
    let author = cx.style("chat-message-m1-author");
    assert!(author.size.height.is_none());
    assert!(author.min_size.height.is_none());
    let avatar = cx.style("chat-message-m1-avatar");
    assert!(avatar.size.height.is_some());
    assert!(
        cx.interactivity("chat-message-m1-author")
            .on_click
            .is_some()
    );
    assert!(
        cx.interactivity("chat-message-m1-avatar")
            .on_click
            .is_some()
    );
}
