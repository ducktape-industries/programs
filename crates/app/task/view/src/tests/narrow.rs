//! The list and an opened task in a pane narrower than the smallest phone, as large letters make it:
//! a row is read whole there, and a task scrolls whole with room left for its flow.
use view::prelude::Role;
use view::testing::drawn_px;

use super::*;

const PHONE: f32 = 320.;
const TALL: f32 = 600.;

fn at(cx: &mut TestAppContext, width: f32) {
    cx.simulate_resize(width, TALL);
    cx.run_until_parked();
}

#[test]
fn a_row_is_read_whole_in_large_letters() {
    for touch in [false, true] {
        let mut cx = opened_with(false, touch);
        for (width, is_cut) in [(PHONE, true), (PHONE - 1., false)] {
            at(&mut cx, width);
            for words in ["Op cards", "reading the schema"] {
                assert!(cx.has_text(words), "{touch} {width}: {:?}", cx.texts());
                let cut = cx.cut();
                assert_eq!(cut.iter().any(|cut| cut == words), is_cut, "{cut:?}");
            }
        }
    }
}

#[test]
fn a_task_scrolls_whole_in_large_letters_and_leaves_its_flow_room() {
    let mut cx = routed(false, "1111");
    let least = |cx: &TestAppContext| drawn_px(cx.style("task-talk-frame").min_size.height);
    at(&mut cx, PHONE);
    assert_eq!(cx.interactivity("task-whole").role, Some(Role::Group));
    let seat = talk_seat(&cx, false);
    assert_eq!(least(&cx), Some(TALL * 0.5));
    at(&mut cx, PHONE - 1.);
    assert_eq!(cx.interactivity("task-whole").role, Some(Role::Group));
    assert_eq!(least(&cx), Some(TALL * 0.75));
    assert_eq!(talk_seat(&cx, false), seat);
    assert_eq!(cx.interactivity("task-summary").aria.expanded, Some(false));
    press(&mut cx, "task-summary");
    assert!(cx.find("task-summary-body").is_some());
    assert_eq!(talk_seat(&cx, false), seat);
}
