//! Copy image: the picture a message carries goes onto the clipboard from its menu, on the
//! desktop and the phone; with several, the one pressed.
use super::context_menus::right_press;
use super::gallery::gallery_room;
use super::*;
use crate::attach::{Picture, Shown};
use view::methods::{ClipboardImage, SaveFile};

fn picture(index: usize) -> SaveFile {
    SaveFile {
        name: format!("{index}.png"),
        blobs: vec![[9; 32]],
    }
}

fn answering(cx: &mut TestAppContext) {
    cx.host().handle::<ClipboardImage>(|_| Ok(()));
}

#[test]
fn copy_image_puts_a_messages_one_picture_on_the_clipboard() {
    let (mut cx, view) = gallery_room(false, 1);
    answering(&mut cx);
    right_press(&mut cx, "chat-message-m3-row");
    assert!(cx.has_text("Copy image"));
    cx.simulate_click("chat-menu-copy-image");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<ClipboardImage>(), vec![picture(0)]);
    view.read(|chat| {
        assert!(chat.menu.is_none());
        assert_eq!(chat.confirmation, "Copied image");
    });
}

#[test]
fn a_right_press_on_the_picture_itself_opens_the_menu_that_copies_it() {
    let (mut cx, _view) = gallery_room(false, 1);
    answering(&mut cx);
    right_press(&mut cx, "chat-message-m3-block-0");
    cx.simulate_click("chat-menu-copy-image");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<ClipboardImage>(), vec![picture(0)]);
}

#[test]
fn with_several_pictures_each_ones_own_menu_copies_it() {
    let (mut cx, view) = gallery_room(false, 3);
    answering(&mut cx);
    right_press(&mut cx, "chat-message-m3-row");
    assert!(view.read(|chat| chat.menu.is_some()));
    assert!(
        cx.find("chat-menu-copy-image").is_none(),
        "the message's own menu names no one picture"
    );
    cx.simulate_key_down("chat-room-message-action-focus", "escape");
    right_press(&mut cx, "chat-message-m3-gallery/1");
    right_press(&mut cx, "chat-message-m3-row");
    cx.simulate_click("chat-menu-copy-image");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<ClipboardImage>(), vec![picture(1)]);
}

#[test]
fn a_host_that_copies_no_picture_is_offered_no_copy_image() {
    let (mut cx, view) = gallery_room(false, 1);
    cx.update(&view, |chat, _, cx| {
        chat.host_copies_pictures = false;
        cx.notify();
    });
    right_press(&mut cx, "chat-message-m3-row");
    assert!(cx.find("chat-menu-copy-link").is_some());
    assert!(cx.find("chat-menu-copy-image").is_none());
}

#[test]
fn a_refused_copy_says_why() {
    let (mut cx, view) = gallery_room(false, 1);
    cx.host().handle::<ClipboardImage>(|_| {
        Err(view::host::Error::new(
            view::methods::refusal::HOST_FAULT,
            "not a picture",
        ))
    });
    right_press(&mut cx, "chat-message-m3-row");
    cx.simulate_click("chat-menu-copy-image");
    cx.run_until_parked();
    view.read(|chat| assert!(chat.notice.contains("not a picture"), "{}", chat.notice));
}

#[test]
fn on_the_phone_a_long_press_on_a_picture_offers_copy_image_for_it() {
    let (mut cx, view) = gallery_room(true, 2);
    answering(&mut cx);
    cx.simulate_aux_click("chat-message-m3-gallery/1");
    cx.run_until_parked();
    assert!(view.read(|chat| {
        chat.menu
            .as_ref()
            .is_some_and(|menu| menu.mode == Mode::More)
    }));
    cx.simulate_click("chat-actions-copy-image");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<ClipboardImage>(), vec![picture(1)]);
}

#[test]
fn copy_image_exports_its_menus_on_the_desktop_and_the_phone() {
    let Some(out) = ::view::testing::screens("CHAT_SCREEN_EXPORT", "chat/fixtures") else {
        return;
    };
    for touch in [false, true] {
        for dark in [false, true] {
            let (mut cx, _view) = gallery_room(touch, 2);
            if dark {
                cx.set_global(view::Theme::dark());
                cx.run_until_parked();
            }
            match touch {
                true => cx.simulate_aux_click("chat-message-m3-gallery/1"),
                false => right_press(&mut cx, "chat-message-m3-gallery/1"),
            }
            cx.run_until_parked();
            let device = if touch { "phone" } else { "desktop" };
            let theme = if dark { "dark" } else { "light" };
            std::fs::write(
                out.join(format!("copy-image-{device}-{theme}.json")),
                serde_json::to_vec(&cx.whole_frame()).unwrap(),
            )
            .unwrap();
        }
    }
}

fn one_picture_in_two_messages(touch: bool) -> (TestAppContext, Entity<Chat>) {
    let (mut cx, view) = opened();
    if touch {
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
    }
    let file = conversations::message::Attachment {
        path: "/chat/general/shared/0.png".into(),
        snapshot: [5; 32],
        name: "0.png".into(),
        size: 3,
        content_type: "image/png".into(),
    };
    let key = (file.path.clone(), file.snapshot);
    answer_both(
        &cx.host(),
        rooms_alone(move |query| {
            Ok(match query {
                Asked::Talk(conversations::Query::Roots { .. }) => {
                    Answer::Talk(conversations::Reply::Roots(page(vec![
                        MsgRow {
                            blocks: vec![conversations::Block::Attachment(file.clone())],
                            ..row(4, 8, "")
                        },
                        MsgRow {
                            blocks: vec![conversations::Block::Attachment(file.clone())],
                            ..row(3, 8, "")
                        },
                    ])))
                }
                query => chat_reply(query),
            })
        }),
    );
    cx.host()
        .stream::<Changes<::conversations::Conversations>>()
        .send(block(4, posted("general")));
    cx.run_until_parked();
    cx.update(&view, |chat, _, cx| {
        let shown = Shown {
            chunks: Some(vec![[9; 32]]),
            picture: Some(Picture {
                blobs: vec![
                    "sha256:0909090909090909090909090909090909090909090909090909090909090909"
                        .into(),
                ],
                size: (1206, 2622),
            }),
            site: false,
            text: None,
        };
        chat.shown_files.insert(key, shown);
        cx.notify();
    });
    cx.run_until_parked();
    (cx, view)
}

#[test]
fn a_picture_two_messages_carry_opens_the_menu_of_the_one_pressed() {
    for touch in [false, true] {
        for (picture, seq) in [
            ("chat-message-m3-block-0", 3),
            ("chat-message-m4-block-0", 4),
        ] {
            let (mut cx, view) = one_picture_in_two_messages(touch);
            match touch {
                true => {
                    cx.simulate_aux_click(picture);
                    cx.run_until_parked();
                }
                false => right_press(&mut cx, picture),
            }
            let opened = view.read(|chat| chat.menu.as_ref().map(|menu| menu.seq));
            assert_eq!(opened, Some(seq), "touch {touch}, {picture}");
        }
    }
}
