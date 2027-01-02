//! A picture staged in a composer opens whole from a press on it, in a room and in a thread, on a
//! pointer and on touch, before it is up and after, and leaves the draft as it was. Any other file
//! stays within the box it waits in, its close with it.
use super::attachments::{on_a_phone, png};
use super::full_width::{drawn, page_wide};
use super::threads::room_of;
use super::voices::Kept;
use super::*;
use crate::composer::{Target, Upload};
use view::methods::{
    BlobGet, FilePreview, FileRead, FileShrink, HostMethods, Hosted, Method, OpPut, Picked, Putting,
};
use view::testing::drawn_px;
use view::wire::{Node, gpui::Length};
use view::{Role, ScrollDelta, ScrollEvent, TouchPhase};

const CHUNK: [u8; 32] = [9; 32];
const SAVE: &str = "gallery/save";

pub(super) fn reads_the_device(cx: &mut TestAppContext) {
    Kept::default().serve(cx);
    cx.host().handle::<FileRead>(|_| Ok(png(96, 48)));
    cx.host().handle::<BlobGet>(|_| Ok(Some(png(96, 96))));
    cx.host()
        .handle::<FileShrink>(|_| Ok(vec![[40, 90, 160, 255], [20, 30, 60, 255]]));
}

fn on(touch: bool) -> (TestAppContext, Entity<Conversation>) {
    let (mut cx, view, _) = open_on(Talk::new(), reads_the_device);
    if touch {
        on_a_phone(&mut cx);
    }
    (cx, view)
}

fn on_a_whole_page(touch: bool) -> (TestAppContext, Entity<Conversation>) {
    let (mut cx, view) = on(touch);
    let route = conversations::link::path(&Address::of(a_page()), None).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
    (cx, view)
}

pub(super) fn under(view: &Entity<Conversation>, thread: Option<u64>) -> Target {
    Target::Post {
        channel: room_of(view),
        thread,
    }
}

pub(super) fn stages(
    cx: &mut TestAppContext,
    view: &Entity<Conversation>,
    target: &Target,
    names: &[&str],
) -> Vec<String> {
    let picked = names.iter().zip(3..).map(|(name, file)| Picked {
        file,
        name: (*name).into(),
        size: 3,
    });
    let picked = picked.collect();
    cx.update(view, |chat, _, cx| chat.attach(target, picked, cx));
    cx.run_until_parked();
    chips(view, target)
}

pub(super) fn chips(view: &Entity<Conversation>, target: &Target) -> Vec<String> {
    let key = target.key();
    view.read(|chat| {
        let draft = chat.drafts.get(&key).expect("the draft");
        let files = draft.attachments.iter();
        files
            .map(|file| format!("{key}/file/{}", file.id))
            .collect()
    })
}

fn presses(cx: &mut TestAppContext, chip: &str) {
    cx.simulate_click(&format!("{chip}/picture"));
    cx.run_until_parked();
    cx.simulate_bounds("gallery/room", (0., 100.), (390., 400.));
    cx.run_until_parked();
}

fn swipes_back(cx: &mut TestAppContext) {
    for (touch_phase, by) in [(TouchPhase::Started, 60.), (TouchPhase::Ended, 0.)] {
        let delta = ScrollDelta::Pixels(view::Point {
            x: px(by),
            y: px(0.),
        });
        let event = ScrollEvent {
            delta,
            touch_phase,
            ..Default::default()
        };
        cx.simulate_scroll_wheel("gallery/stage", event);
        cx.run_until_parked();
    }
}

/// The name what stands at `key` moves under.
fn goes_by(cx: &TestAppContext, key: &str) -> Option<String> {
    cx.find(key)?;
    let moves = cx.interactivity(key).motion.as_ref()?.moves.as_ref();
    moves?.name.clone()
}

fn is_whole(cx: &TestAppContext) -> bool {
    cx.find("gallery/image").is_some()
}

fn answers(cx: &TestAppContext, button: &str) -> bool {
    cx.interactivity(button).on_click.is_some()
}

#[test]
fn a_press_on_a_staged_picture_opens_it_whole_and_closing_leaves_the_draft_as_it_was() {
    for touch in [false, true] {
        for thread in [None, Some(2)] {
            let (mut cx, view) = on_a_whole_page(touch);
            if let Some(root) = thread {
                cx.update(&view, |chat, _, cx| {
                    chat.toggle_thread(InThread::under(root), cx)
                });
                cx.run_until_parked();
            }
            let target = under(&view, thread);
            let editor = format!("{}/editor", target.key());
            cx.simulate_input(&editor, "look at these");
            let staged = stages(
                &mut cx,
                &view,
                &target,
                &["one.png", "two.png", "words.txt"],
            );

            presses(&mut cx, &staged[1]);
            assert!(is_whole(&cx), "touch {touch}, thread {thread:?}");
            let second = match touch {
                true => "2 of 2",
                false => "2 / 2",
            };
            assert!(cx.has_text(second), "{:?}", cx.texts());
            let focused = cx.focused().and_then(|node| node.key());
            assert_ne!(focused, Some(editor.as_str()), "no keyboard comes up");
            swipes_back(&mut cx);
            assert!(is_whole(&cx), "the picture beside it is one swipe away");
            assert!(!cx.has_text(second), "{:?}", cx.texts());

            match touch {
                true => cx.simulate_back(),
                false => cx.simulate_click("gallery/close"),
            }
            cx.run_until_parked();
            assert!(cx.find("gallery").is_none());
            assert_eq!(chips(&view, &target), staged);
            let written =
                view.read(|chat| chat.drafts.get(&target.key()).expect("the draft").body());
            assert_eq!(written, "look at these");
            assert!(cx.host().requests::<FilePreview>().is_empty());
        }
    }
}

#[test]
fn a_staged_picture_opens_out_of_its_place_and_goes_back_into_it() {
    const WHOLE: &str = "gallery/image";
    let names = |cx: &TestAppContext, keys: [&str; 3]| keys.map(|key| goes_by(cx, key));
    for touch in [false, true] {
        let (mut cx, view) = on(touch);
        let staged = stages(&mut cx, &view, &under(&view, None), &["one.png", "two.png"]);
        let [first, second] = [0, 1].map(|at: usize| format!("{}/photo", staged[at]));
        let keys = [first.as_str(), second.as_str(), WHOLE];
        let rests = names(&cx, keys);
        let [Some(one), Some(two), None] = &rests else {
            panic!("{rests:?}");
        };
        assert_ne!(one, two);

        presses(&mut cx, &staged[1]);
        assert_eq!(names(&cx, keys), [None, None, Some(two.clone())]);
        assert!(
            cx.find(&second).unwrap().children().is_empty(),
            "its place is empty"
        );

        match touch {
            true => cx.simulate_back(),
            false => cx.simulate_click("gallery/close"),
        }
        cx.run_until_parked();
        assert_eq!(names(&cx, keys), rests);
    }
}

#[test]
fn a_picture_taken_out_from_between_two_moves_neither() {
    for touch in [false, true] {
        let (mut cx, view) = on(touch);
        let target = under(&view, None);
        let staged = stages(
            &mut cx,
            &view,
            &target,
            &["one.png", "two.png", "three.png"],
        );
        let photos = staged.iter().map(|chip| format!("{chip}/photo"));
        let photos: Vec<_> = photos.collect();
        let rests = [0, 2].map(|at: usize| goes_by(&cx, &photos[at]));
        assert!(rests.iter().all(Option::is_some));

        cx.simulate_click(&format!("{}/remove", staged[1]));
        cx.run_until_parked();
        assert_eq!(
            chips(&view, &target),
            [staged[0].clone(), staged[2].clone()]
        );
        assert!(goes_by(&cx, &photos[1]).is_none());
        assert_eq!([0, 2].map(|at: usize| goes_by(&cx, &photos[at])), rests);
    }
}

#[test]
fn a_finger_on_a_staged_picture_never_reaches_the_field_around_it() {
    for touch in [false, true] {
        let (mut cx, view) = on(touch);
        let staged = stages(&mut cx, &view, &under(&view, None), &["one.png"]);
        let picture = format!("{}/picture", staged[0]);
        assert_eq!(cx.interactivity(&picture).block_mouse_except_scroll, touch);
    }
}

#[test]
fn a_picture_going_up_or_failed_opens_and_one_that_lands_while_open_can_be_saved() {
    let (mut cx, view) = on(false);
    let target = under(&view, None);
    let staged = stages(&mut cx, &view, &target, &["one.png"]);
    presses(&mut cx, &staged[0]);
    assert!(is_whole(&cx));
    assert!(!answers(&cx, SAVE), "the network has no chunk of it yet");
    assert!(cx.find("chat-picture/open").is_none());
    assert!(cx.find("gallery/ground/0").is_none());

    cx.host().stream::<OpPut>().send(Putting::Held(vec![CHUNK]));
    cx.run_until_parked();
    let landed = view.read(|chat| {
        let draft = chat.drafts.get(&target.key()).expect("the draft");
        draft.attachments[0].landed().is_some()
    });
    assert!(landed);
    assert!(is_whole(&cx), "it stays the picture it was");
    assert!(answers(&cx, SAVE));
    assert!(cx.find("chat-picture/open").is_none(), "it is not in Files");
    assert!(cx.find("gallery/ground/0").is_some());
    cx.simulate_click("gallery/close");

    cx.update(&view, |chat, _, cx| {
        let mut draft = chat.drafts.get_mut(&target.key()).expect("the draft");
        draft.attachments[0].upload = Upload::Failed("too large".into());
        cx.notify();
    });
    cx.run_until_parked();
    presses(&mut cx, &staged[0]);
    assert!(is_whole(&cx));
}

#[test]
fn a_picture_opens_with_no_connection() {
    let (mut cx, view) = on(false);
    let staged = stages(&mut cx, &view, &under(&view, None), &["one.png"]);
    let mut offline = session();
    offline.connected = false;
    cx.host().stream::<HostSession>().send(offline);
    cx.run_until_parked();
    presses(&mut cx, &staged[0]);
    assert!(is_whole(&cx));
}

#[test]
fn a_restored_picture_opens_once_it_is_read_back_from_its_locked_copy() {
    let (mut cx, view) = on(false);
    let target = under(&view, None);
    let staged = stages(&mut cx, &view, &target, &["one.png"]);
    let forgets_the_devices_copy = |cx: &mut TestAppContext| {
        cx.update(&view, |chat, _, cx| {
            let mut draft = chat.drafts.get_mut(&target.key()).expect("the draft");
            draft.attachments[0].photo = None;
            cx.notify();
        });
        cx.run_until_parked();
    };
    let picture = format!("{}/picture", staged[0]);
    forgets_the_devices_copy(&mut cx);
    assert_eq!(cx.interactivity(&picture).role, Some(Role::Image));
    assert!(!answers(&cx, &picture), "there is nothing to show yet");

    cx.host().stream::<OpPut>().send(Putting::Held(vec![CHUNK]));
    cx.run_until_parked();
    assert_eq!(cx.interactivity(&picture).role, Some(Role::Button));
    presses(&mut cx, &staged[0]);
    assert!(is_whole(&cx));
}

#[test]
fn taking_a_picture_out_opens_nothing_and_keeps_its_press_from_the_picture_under_it() {
    let (mut cx, view) = on(true);
    let target = under(&view, None);
    let staged = stages(&mut cx, &view, &target, &["one.png", "two.png"]);
    let remove = format!("{}/remove", staged[0]);
    assert!(cx.interactivity(&remove).consumes_click);
    cx.simulate_click(&remove);
    cx.run_until_parked();
    assert_eq!(chips(&view, &target), staged[1..]);
    assert!(cx.find("gallery").is_none());
}

#[test]
fn a_file_that_is_no_picture_is_never_wider_than_the_box_it_waits_in() {
    let (mut cx, view) = on_a_whole_page(false);
    cx.update(&view, |chat, _, cx| {
        chat.toggle_thread(InThread::under(2), cx)
    });
    cx.run_until_parked();
    let staged = stages(&mut cx, &view, &under(&view, Some(2)), &["notes.txt"]);
    let bound = cx.style(&staged[0]).max_size.width;
    assert_eq!(bound, div().max_w_full().style().max_size.width);
    assert!(answers(&cx, &format!("{}/remove", staged[0])));
}

#[test]
fn a_phone_that_reads_no_colours_opens_a_staged_picture_itself() {
    let (mut cx, view, _) = open_on(Talk::new(), |cx| {
        reads_the_device(cx);
        cx.host().handle::<HostMethods>(|()| {
            let every = view::methods::ALL.iter().copied();
            let known = every.filter(|kind| *kind != FileShrink::KIND);
            Ok(Hosted {
                level: 95,
                kinds: known.map(str::to_owned).collect(),
            })
        });
    });
    on_a_phone(&mut cx);
    let staged = stages(&mut cx, &view, &under(&view, None), &["one.png"]);
    presses(&mut cx, &staged[0]);
    assert!(is_whole(&cx));
    assert!(cx.host().requests::<FilePreview>().is_empty());
}

fn holding<'a>(node: &'a Node, key: &str) -> Option<&'a Node> {
    let holds = node.children().iter().any(|child| child.key() == Some(key));
    match holds {
        true => Some(node),
        false => (node.children().iter()).find_map(|child| holding(child, key)),
    }
}

fn long(length: Option<impl Into<Length>>) -> f32 {
    drawn_px(length.map(Into::into)).unwrap_or(0.)
}

fn clears_its_close(cx: &TestAppContext, picture: &str) {
    let frame = holding(cx.root(), &format!("{picture}/picture")).expect("the picture's frame");
    let frame = &cx.styles()[frame.style().expect("the frame's style")];
    let press = format!("{picture}/remove");
    let close = holding(cx.root(), &press).expect("the close its press lies on");
    let close = &cx.styles()[close.style().expect("the close's style")];
    let press = cx.style(&press);
    let edge = long(close.border_widths.top);
    let over = -(long(close.inset.top) + edge + long(press.inset.top));
    let beside = -(long(close.inset.right) + edge + long(press.inset.right));
    let (room_over, room_beside) = (long(frame.margin.top), long(frame.margin.right));
    assert!(over >= 8., "the close is put out over the corner: {over}");
    assert!(room_over >= over, "{over} hang into {room_over} over");
    assert!(room_beside >= beside, "{beside} hang into {room_beside}");
}

fn in_the_corner(cx: &TestAppContext, key: &str, first: &str, width: f32) {
    let field = format!("{key}/box");
    let layout = view::testing::laid::laid(cx.node(&field), cx.styles(), width);
    let corner = layout.place(&field).unwrap();
    let picture = layout.place(&format!("{first}/picture")).unwrap();
    let text = layout.place(&format!("{key}/text")).unwrap();
    assert_eq!(picture.left - corner.left, picture.top - corner.top);
    assert!(picture.bottom <= text.top);
}

#[test]
fn every_staged_picture_clears_its_own_close_and_press_even_on_the_next_line() {
    let full_width = |route: String| drawn(true, route, Talk::new(), reads_the_device);
    let threaded = |touch: bool| {
        let (mut cx, view) = on_a_whole_page(touch);
        cx.update(&view, |chat, _, cx| {
            chat.toggle_thread(InThread::under(2), cx)
        });
        cx.run_until_parked();
        (cx, view)
    };
    let places = [
        (on(false), None),
        (threaded(false), Some(2)),
        (on(true), None),
        (threaded(true), Some(2)),
        (full_width(page_wide()), None),
        (full_width(a_whole_page_thread(2)), Some(2)),
    ];
    for ((mut cx, view), thread) in places {
        let target = under(&view, thread);
        let key = target.key();
        let field = format!("{key}/box");
        for (added, total) in [(3..4, "1 file"), (4..6, "3 files"), (6..13, "10 files")] {
            let picked = added.map(|file| Picked {
                file,
                name: format!("{file}.png"),
                size: 3,
            });
            cx.simulate_file_drop(&field, picked.collect());
            cx.run_until_parked();
            let staged = chips(&view, &target);
            for picture in &staged {
                clears_its_close(&cx, picture);
            }
            let files = format!("{key}/files");
            assert_eq!(cx.interactivity(&files).aria.label.as_deref(), Some(total));
            assert!(!cx.has_text(total));
            in_the_corner(&cx, &key, &staged[0], 370.);
        }
    }
}

#[test]
fn the_picture_stays_in_the_corner_above_several_lines_when_the_keys_take_room() {
    let (mut cx, view) = drawn(true, page_wide(), Talk::new(), reads_the_device);
    let target = under(&view, None);
    let key = target.key();
    let picked = Picked {
        file: 3,
        name: "one.png".into(),
        size: 3,
    };
    cx.simulate_file_drop(&format!("{key}/drop"), vec![picked]);
    cx.run_until_parked();
    let staged = chips(&view, &target);
    cx.simulate_input(&format!("{key}/editor"), "one\ntwo\nthree");
    for (width, height) in [(402., 480.), (402., 780.), (200., 433.)] {
        cx.simulate_resize(width, height);
        cx.run_until_parked();
        in_the_corner(&cx, &key, &staged[0], width);
    }
}
