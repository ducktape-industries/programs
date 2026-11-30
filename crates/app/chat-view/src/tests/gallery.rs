//! Grouped images through message rendering and viewer input.
use super::*;
use crate::attach::{Enlarged, Picture, Shown};

fn file(index: usize, image: bool) -> conversations::message::Attachment {
    conversations::message::Attachment {
        path: format!("/chat/general/m3/{index}.png"),
        snapshot: [5; 32],
        name: format!("{index}.png"),
        size: 3,
        content_type: if image { "image/png" } else { "text/plain" }.into(),
    }
}

pub(super) fn gallery_room(touch: bool, count: usize) -> (TestAppContext, Entity<Chat>) {
    let (mut cx, view) = opened();
    if touch {
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
    }
    let files: Vec<_> = (0..count).map(|index| file(index, true)).collect();
    let shown = files.clone();
    answer_both(
        &cx.host(),
        rooms_alone(move |query| {
            Ok(match query {
                Asked::Talk(conversations::Query::Roots { .. }) => {
                    Answer::Talk(conversations::Reply::Roots(page(vec![MsgRow {
                        blocks: files
                            .iter()
                            .cloned()
                            .map(conversations::Block::Attachment)
                            .collect(),
                        ..row(3, 8, "")
                    }])))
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
        for file in &shown {
            chat.shown_files.insert((file.path.clone(), file.snapshot), Shown {
                chunks: Some(vec![[9; 32]]),
                picture: Some(Picture { blobs: vec!["sha256:0909090909090909090909090909090909090909090909090909090909090909".into()], size: (1206, 2622) }),
                site: false,
                text: None,
            });
        }
        cx.notify();
    });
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
    let (mut cx, view) = gallery_room(false, 3);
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
    cx.simulate_click("chat-gallery/close");
    assert!(cx.find("chat-gallery").is_none());
    assert!(cx.find("chat-message-m3-gallery/1").is_some());
    view.read(|chat| assert_eq!(chat.room.as_ref().unwrap().id, "general"));
}

#[test]
fn gallery_grouping_keeps_non_images_and_text_and_single_image() {
    let a = file(0, true);
    let b = file(1, true);
    let document = file(2, false);
    let blocks = vec![
        conversations::Block::Attachment(a.clone()),
        conversations::Block::Paragraph(vec![]),
        conversations::Block::Attachment(document.clone()),
        conversations::Block::Attachment(b.clone()),
    ];
    let pieces = crate::markup::pieces(
        &blocks,
        &conversations::view::Names::empty(),
        "testnet-0a1b2c3d",
        None,
        &|_| false,
        true,
    );
    let crate::markup::Piece::Gallery(images) = &pieces[0].1 else {
        panic!("one gallery")
    };
    assert_eq!(*images, vec![&a, &b]);
    assert!(matches!(
        pieces[1].1,
        crate::markup::Piece::Chat(conversations::Block::Paragraph(_))
    ));
    assert!(matches!(
        pieces[2].1,
        crate::markup::Piece::Chat(conversations::Block::Attachment(_))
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
    let (mut cx, view) = gallery_room(false, 3);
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
        for opened in [false, true].into_iter().filter(|opened| !touch || !opened) {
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

#[test]
fn mobile_gallery_opens_native_at_selected_image_with_order_and_returns_to_message() {
    let (mut cx, view) = gallery_room(true, 3);
    cx.host().handle::<FilePreview>(|_| Ok(true));
    cx.update(&view, |chat, _, cx| {
        for index in 0..3 {
            let file = file(index, true);
            let shown = chat
                .shown_files
                .get_mut(&(file.path, file.snapshot))
                .unwrap();
            shown.chunks = Some(vec![[index as u8 + 9; 32]]);
            shown.picture = None;
        }
        cx.notify();
    });
    cx.run_until_parked();
    cx.simulate_click("chat-message-m3-gallery/1");
    let requests = cx.host().requests::<FilePreview>();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].selected, 1);
    assert_eq!(
        requests[0]
            .files
            .iter()
            .map(|file| file.name.as_str())
            .collect::<Vec<_>>(),
        ["0.png", "1.png", "2.png"]
    );
    assert_eq!(
        requests[0]
            .files
            .iter()
            .map(|file| file.blobs.clone())
            .collect::<Vec<_>>(),
        [vec![[9; 32]], vec![[10; 32]], vec![[11; 32]]]
    );
    assert!(cx.find("chat-gallery").is_none());
    assert!(cx.find("chat-message-m3-gallery/1").is_some());
    view.read(|chat| {
        assert!(chat.enlarged.is_none());
        assert!(chat.opening.is_none());
        assert_eq!(chat.room.as_ref().unwrap().id, "general");
    });
}

#[test]
fn mobile_gallery_keeps_an_unavailable_item_in_its_native_order() {
    let (mut cx, view) = gallery_room(true, 2);
    cx.host().handle::<FilePreview>(|_| Ok(true));
    cx.update(&view, |chat, _, cx| {
        let file = file(1, true);
        let key = (file.path.clone(), file.snapshot);
        chat.shown_files.remove(&key);
        chat.unread_files
            .insert(key, (file, crate::attach::Unread::Absent));
        cx.notify();
    });
    cx.run_until_parked();
    cx.simulate_click("chat-message-m3-gallery/1");
    let requests = cx.host().requests::<FilePreview>();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].selected, 1);
    assert_eq!(requests[0].files[1].name, "1.png");
    assert!(requests[0].files[1].blobs.is_empty());
}

#[test]
fn mobile_gallery_metadata_loading_keeps_a_valid_inert_tile_then_enables_native_opening() {
    let (mut cx, view) = gallery_room(true, 2);
    cx.host().handle::<FilePreview>(|_| Ok(true));
    cx.update(&view, |chat, _, cx| {
        let file = file(1, true);
        let key = (file.path.clone(), file.snapshot);
        chat.shown_files.remove(&key);
        chat.unread_files
            .insert(key, (file, crate::attach::Unread::Reading));
        cx.notify();
    });
    cx.run_until_parked();
    for index in 0..2 {
        let Some(wire::Node::Container(tile)) =
            cx.find(&format!("chat-message-m3-gallery/{index}"))
        else {
            panic!("the loading tile stays present");
        };
        let input = tile.interactivity.as_deref().unwrap();
        assert!(input.on_click.is_none());
        assert!(!input.consumes_click);
    }
    assert!(cx.host().requests::<FilePreview>().is_empty());
    cx.update(&view, |chat, _, cx| {
        let file = file(1, true);
        chat.shown_files.insert(
            (file.path, file.snapshot),
            Shown {
                chunks: Some(vec![[10; 32]]),
                picture: None,
                site: false,
                text: None,
            },
        );
        cx.notify();
    });
    cx.run_until_parked();
    cx.simulate_click("chat-message-m3-gallery/1");
    let requests = cx.host().requests::<FilePreview>();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].selected, 1);
    assert_eq!(requests[0].files[1].blobs, [[10; 32]]);
}
