use super::*;
use crate::words;
use conversations::frame;

const BOX: &str = "pages-bubble-5";
const FRAME: &str = "pages-bubble-5-frame";
const CLOSE: &str = "pages-bubble-5-close";

#[test]
fn the_frame_has_the_whole_width_and_its_close_returns_focus_to_the_block() {
    for (width, touch) in [(390., true), (2000., false)] {
        for count in [0, 1, 4] {
            let mut cx = discussed_on(width, touch, |view| {
                *view.open_page.talk.parts = Loadable::Ready(vec![heard(6, 2), heard(5, count)]);
                view.show_comments(5);
            });
            assert!(!cx.has_text(words::COMMENTS));
            let label = cx.interactivity(BOX).aria.label.as_deref();
            assert_eq!(label, Some(words::COMMENTS));
            assert_eq!(
                cx.node(BOX).children(),
                std::slice::from_ref(cx.node(FRAME))
            );
            assert!(fits(&cx, FRAME));
            assert_eq!(framed(&mut cx, FRAME), conversation(5));
            cx.simulate_frame_ask(FRAME, None, frame::SHOWN, Vec::new());
            cx.run_until_parked();
            assert!(cx.find(BOX).is_some());
            cx.simulate_frame_ask(FRAME, None, frame::CLOSE, Vec::new());
            cx.run_until_parked();
            assert!(cx.find(BOX).is_none());
            assert_eq!(
                cx.focused().and_then(Node::key),
                Some(crate::hand::field_id(5).as_str())
            );
        }
    }
}

#[test]
fn the_first_comment_keeps_the_frame_in_place_and_toggle_and_escape_still_close() {
    let (mut cx, pages) = opened_on_two_blocks();
    cx.update(&pages, |view, _, cx| {
        view.chain = CHAIN.into();
        view.open_comments(5, cx);
    });
    cx.run_until_parked();
    assert_eq!(cx.node(BOX).children()[0].key(), Some(FRAME));
    cx.update(&pages, |view, _, cx| {
        *view.open_page.talk.parts = Loadable::Ready(vec![heard(5, 1)]);
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(cx.node(BOX).children()[0].key(), Some(FRAME));
    assert_eq!(framed(&mut cx, FRAME), conversation(5));
    cx.simulate_click("pages-row-5-comments");
    cx.run_until_parked();
    assert!(cx.find(BOX).is_none());
    cx.simulate_click("pages-row-5-comments");
    cx.run_until_parked();
    assert!(cx.find(BOX).is_some());
    cx.simulate_field_key(&crate::hand::field_id(5), "escape");
    cx.run_until_parked();
    assert!(cx.find(BOX).is_none());
}

#[test]
fn a_box_that_cannot_report_a_press_still_closes() {
    for hears in [false, true] {
        let (mut cx, pages) = opened_on_two_blocks();
        cx.update(&pages, |view, _, cx| {
            view.chain = CHAIN.into();
            view.host_frames_hear = hears;
            *view.open_page.talk.parts = Loadable::Ready(vec![heard(5, 1)]);
            view.show_comments(5);
            cx.notify();
        });
        cx.run_until_parked();
        if hears {
            assert!(cx.find(CLOSE).is_none());
            cx.simulate_frame_stopped(FRAME, "no view");
            cx.run_until_parked();
        }
        cx.simulate_click(CLOSE);
        cx.run_until_parked();
        assert!(cx.find(BOX).is_none());
        cx.simulate_click("pages-row-5-comments");
        cx.run_until_parked();
        assert_eq!(cx.find(CLOSE).is_none(), hears);
    }
}

fn asks_for_the_keyboard(cx: &TestAppContext) -> bool {
    let Node::Embed { given, .. } = cx.node(FRAME) else {
        panic!("the box frames its conversation");
    };
    frame::decode::<frame::Given>(given)
        .expect("the frame is handed a given")
        .compose
}

#[test]
fn a_box_the_reader_opens_at_its_block_asks_for_the_keyboard_and_one_a_link_opens_does_not() {
    let (mut cx, pages) = opened_on_two_blocks();
    cx.update(&pages, |view, _, cx| {
        view.chain = CHAIN.into();
        view.open_comments(5, cx);
    });
    cx.run_until_parked();
    assert!(asks_for_the_keyboard(&cx));
    cx.update(&pages, |view, _, cx| {
        view.close_comments(cx);
        view.show_comments(5);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(!asks_for_the_keyboard(&cx));
}
