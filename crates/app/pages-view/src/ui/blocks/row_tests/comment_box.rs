use super::*;
use crate::words;
use gpui::{AlignItems, FlexDirection, JustifyContent};
use view::design::{POINTER, TOUCH};

const BOX: &str = "pages-bubble-5";
const FRAME: &str = "pages-bubble-5-frame";
const CLOSE: &str = "pages-bubble-5-close";

#[test]
fn close_stands_beside_an_empty_composer_and_above_a_full_width_conversation() {
    for (width, touch) in [(390., true), (2000., false)] {
        for (count, direction) in [(0, FlexDirection::Row), (1, FlexDirection::Column)] {
            let mut cx = discussed_on(width, touch, |view| {
                view.talk.parts = Loadable::Ready(vec![heard(6, 2), heard(5, count)]);
                view.show_comments(5);
            });
            assert!(!cx.has_text(words::COMMENTS));
            let label = cx.interactivity(BOX).aria.label.as_deref();
            assert_eq!(label, Some(words::COMMENTS));
            assert_eq!(cx.style(BOX).flex_direction, Some(direction));
            let [first, last] = cx.node(BOX).children() else {
                panic!("only the conversation and its close control");
            };
            let (frame, controls) = if count == 0 {
                (first, last)
            } else {
                (last, first)
            };
            assert_eq!(frame.key(), Some(FRAME));
            assert!(fits(&cx, FRAME));
            assert_eq!(controls.children(), std::slice::from_ref(cx.node(CLOSE)));
            let strip = &cx.styles()[controls.style().unwrap()];
            assert_eq!(strip.align_items, Some(AlignItems::Center));
            assert_eq!(strip.justify_content, Some(JustifyContent::End));
            assert_eq!((strip.padding.top, strip.padding.bottom), (None, None));
            assert_eq!(strip.flex_shrink, Some(0.));
            let button = cx.style(CLOSE);
            if touch {
                assert_eq!(button.size.width, Some(TOUCH.hit.into()));
                assert_eq!(button.size.height, Some(TOUCH.hit.into()));
            } else {
                assert_eq!(button.min_size.height, Some(POINTER.hit.into()));
            }
            let action = cx.interactivity(CLOSE);
            assert_eq!(action.aria.label.as_deref(), Some(words::CLOSE));
            assert!(action.focusable);
            cx.simulate_click(CLOSE);
            cx.run_until_parked();
            assert!(cx.find(BOX).is_none());
            assert_eq!(
                cx.focused().and_then(Node::key),
                Some(crate::doc::field_id(5).as_str())
            );
        }
    }
}

#[test]
fn the_first_comment_moves_close_without_reopening_and_toggle_and_escape_still_close() {
    let (mut cx, pages) = opened_on_two_blocks();
    cx.update(&pages, |view, _, cx| {
        view.chain = CHAIN.into();
        view.open_comments(5, cx);
    });
    cx.run_until_parked();
    assert_eq!(cx.node(BOX).children()[0].key(), Some(FRAME));
    cx.update(&pages, |view, _, cx| {
        view.talk.parts = Loadable::Ready(vec![heard(5, 1)]);
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(cx.node(BOX).children()[1].key(), Some(FRAME));
    assert_eq!(framed(&mut cx, FRAME), conversation(5));
    cx.simulate_click("pages-row-5-comments");
    cx.run_until_parked();
    assert!(cx.find(BOX).is_none());
    cx.simulate_click("pages-row-5-comments");
    cx.run_until_parked();
    assert!(cx.find(BOX).is_some());
    cx.simulate_field_key(&crate::doc::field_id(5), "escape");
    cx.run_until_parked();
    assert!(cx.find(BOX).is_none());
}
