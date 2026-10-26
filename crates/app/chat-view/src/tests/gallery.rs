//! Grouped images through message rendering and viewer input.
use super::*;
use crate::attach::{Enlarged, Picture, Shown};

fn file(index: usize, image: bool) -> chat::message::Attachment {
    chat::message::Attachment {
        path: format!("/chat/general/m3/{index}.png"),
        snapshot: [5; 32],
        name: format!("{index}.png"),
        size: 3,
        content_type: if image { "image/png" } else { "text/plain" }.into(),
    }
}

fn gallery_room(touch: bool, count: usize) -> (TestAppContext, Entity<Chat>) {
    let (mut cx, view) = opened();
    if touch {
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
    }
    let files: Vec<_> = (0..count).map(|index| file(index, true)).collect();
    cx.update(&view, |chat, _, cx| {
        for file in &files {
            chat.shown_files.insert((file.path.clone(), file.snapshot), Shown {
                chunks: Some(vec![[9; 32]]),
                picture: Some(Picture { blobs: vec!["sha256:0909090909090909090909090909090909090909090909090909090909090909".into()], size: (1206, 2622) }),
                site: false,
            });
        }
        cx.notify();
    });
    cx.host()
        .handle::<Ask<::chat::Chat>>(rooms_alone(move |query| {
            Ok(match query {
                Query::Roots { .. } => Reply::Roots(page(vec![MsgRow {
                    blocks: files.iter().cloned().map(chat::Block::Attachment).collect(),
                    ..row(3, 8, "")
                }])),
                query => chat_reply(query),
            })
        }));
    cx.host()
        .stream::<Changes<::chat::Chat>>()
        .send(block(4, posted("general")));
    cx.run_until_parked();
    (cx, view)
}

fn selected(view: &Entity<Chat>) -> usize {
    view.read(|chat| match chat.enlarged.as_ref().unwrap() {
        Enlarged::Gallery(gallery) => gallery.selected,
        _ => panic!("a message gallery"),
    })
}

#[test]
fn gallery_opens_selected_image_steps_and_closes_without_leaving_message() {
    for touch in [false, true] {
        let (mut cx, view) = gallery_room(touch, 3);
        for index in 0..3 {
            assert!(
                cx.find(&format!("chat-message-m3-gallery/{index}"))
                    .is_some()
            );
        }
        assert!(cx.find("chat-message-m3-block-0").is_none());
        let picture = cx.style("chat-message-m3-gallery/0/picture");
        assert_eq!(picture.size.height, Some(px(180.).into()));
        assert_eq!(picture.size.width, Some(px(180. * 1206. / 2622.).into()));
        cx.simulate_click("chat-message-m3-gallery/1");
        assert_eq!(selected(&view), 1);
        assert!(cx.has_text("2 / 3"));
        cx.simulate_click("chat-gallery/next");
        assert_eq!(selected(&view), 2);
        cx.simulate_click("chat-gallery/previous");
        assert_eq!(selected(&view), 1);
        cx.simulate_focus("chat-gallery/next");
        cx.simulate_key_down("chat-gallery/next", "left");
        assert_eq!(selected(&view), 0);
        cx.simulate_key_down("chat-gallery/next", "left");
        assert_eq!(selected(&view), 0);
        if touch {
            cx.simulate_back();
        } else {
            cx.simulate_click("chat-gallery/close");
        }
        assert!(cx.find("chat-gallery").is_none());
        assert!(cx.find("chat-message-m3-gallery/1").is_some());
        view.read(|chat| assert_eq!(chat.room.as_ref().unwrap().id, "general"));
    }
}

#[test]
fn gallery_grouping_keeps_non_images_and_text_and_single_image() {
    let a = file(0, true);
    let b = file(1, true);
    let document = file(2, false);
    let blocks = vec![
        chat::Block::Attachment(a.clone()),
        chat::Block::Paragraph(vec![]),
        chat::Block::Attachment(document.clone()),
        chat::Block::Attachment(b.clone()),
    ];
    let pieces = crate::markup::pieces(
        &blocks,
        &chat::view::Names::empty(),
        "testnet-0a1b2c3d",
        None,
        &|_| false,
    );
    let crate::markup::Piece::Gallery(images) = &pieces[0].1 else {
        panic!("one gallery")
    };
    assert_eq!(*images, vec![&a, &b]);
    assert!(matches!(
        pieces[1].1,
        crate::markup::Piece::Chat(chat::Block::Paragraph(_))
    ));
    assert!(matches!(
        pieces[2].1,
        crate::markup::Piece::Chat(chat::Block::Attachment(_))
    ));
    let (cx, _) = gallery_room(false, 1);
    assert!(cx.find("chat-message-m3-block-0").is_some());
    assert!(cx.find("chat-message-m3-gallery").is_none());
}

fn pan(cx: &mut TestAppContext, phase: wire::interactivity::TouchPhase, x: f32, y: f32) {
    cx.simulate_scroll_wheel(
        "chat-gallery",
        wire::interactivity::ScrollWheel {
            position: Default::default(),
            delta: wire::mouse::ScrollDelta::Pixels { x, y },
            modifiers: Default::default(),
            touch_phase: phase,
        }
        .into_gpui(),
    );
}

#[test]
fn gallery_swipes_once_per_horizontal_gesture_and_ignores_vertical_or_cancelled() {
    use wire::interactivity::TouchPhase::*;
    let (mut cx, view) = gallery_room(true, 3);
    cx.simulate_click("chat-message-m3-gallery/0");
    pan(&mut cx, Started, -5., 0.);
    pan(&mut cx, Moved, -60., 2.);
    assert_eq!(selected(&view), 0);
    pan(&mut cx, Ended, -5., 0.);
    assert_eq!(selected(&view), 1);
    pan(&mut cx, Ended, -5., 0.);
    assert_eq!(selected(&view), 1);
    pan(&mut cx, Started, 0., -10.);
    pan(&mut cx, Ended, 1., -50.);
    assert_eq!(selected(&view), 1);
    pan(&mut cx, Started, 50., 0.);
    pan(&mut cx, Cancelled, 0., 0.);
    pan(&mut cx, Ended, 10., 0.);
    assert_eq!(selected(&view), 1);
    pan(&mut cx, Started, 30., 0.);
    pan(&mut cx, Ended, 30., 0.);
    assert_eq!(selected(&view), 0);
}

#[test]
fn gallery_keeps_unavailable_images_named_and_dismisses_to_same_gallery() {
    let (mut cx, view) = gallery_room(false, 2);
    cx.update(&view, |chat, _, cx| {
        let file = file(1, true);
        chat.shown_files.remove(&(file.path.clone(), file.snapshot));
        chat.unread_files.insert(
            (file.path.clone(), file.snapshot),
            (file, crate::attach::Unread::Absent),
        );
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.has_text(words::FILE_MISSING));
    assert!(cx.find("chat-message-m3-gallery/1").is_some());
    cx.simulate_click("chat-message-m3-gallery/1");
    assert_eq!(selected(&view), 1);
    assert!(cx.has_text("1.png"));
    cx.simulate_dismiss("chat-picture-overlay");
    assert!(cx.find("chat-gallery").is_none());
    assert!(cx.find("chat-message-m3-gallery/1").is_some());
}

#[test]
fn gallery_exports_message_and_selected_image_frames() {
    let Some(out) = ::view::testing::screens("CHAT_SCREEN_EXPORT", "chat/fixtures") else {
        return;
    };
    for touch in [false, true] {
        let (mut cx, _view) = gallery_room(touch, 2);
        if !touch {
            cx.simulate_resize(1280., 800.);
            cx.run_until_parked();
        }
        let device = if touch { "phone" } else { "desktop" };
        for opened in [false, true] {
            if opened {
                cx.simulate_click("chat-message-m3-gallery/1");
                cx.run_until_parked();
            }
            let stage = if opened { "viewer" } else { "message" };
            std::fs::write(
                out.join(format!("gallery-{device}-{stage}.json")),
                serde_json::to_vec(&cx.whole_frame()).unwrap(),
            )
            .unwrap();
        }
    }
}
