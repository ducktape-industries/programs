//! The lists in a pane narrower than the smallest phone, as large letters make it: what a row cuts
//! to a line or two with room is there whole.
use approvals::Response as Answered;
use view::testing::TestAppContext;

use super::many::{three, wide};
use super::{Book, asked, one, press, rename};

const PHONE: f32 = 320.;

fn cuts(cx: &mut TestAppContext, width: f32, words: &str) -> bool {
    cx.simulate_resize(width, 600.);
    cx.run_until_parked();
    assert!(cx.has_text(words), "{width}: {:?}", cx.texts());
    cx.cut().iter().any(|cut| cut == words)
}

#[test]
fn a_waiting_request_is_read_whole_in_large_letters() {
    let mut cx = wide(&three());
    let why = "Rename the release room";
    assert!(cuts(&mut cx, PHONE, why));
    assert!(!cuts(&mut cx, PHONE - 1., why));
}

#[test]
fn where_a_request_came_from_is_read_whole_in_large_letters() {
    let launch = "duck://example-0a1b2c3d/@ducktape-industries/chat/launch/42";
    let limit = asked(1, "Raise the upload limit", one(rename("uploads", "large")));
    let mut cx = wide(&Book::of(vec![limit]).came_from(1, launch));
    let by = "Asked by tech · #launch 42";
    assert!(cuts(&mut cx, PHONE, by));
    assert!(!cuts(&mut cx, PHONE - 1., by));
}

#[test]
fn an_answered_request_is_read_whole_in_large_letters() {
    let why = "Raise the upload limit";
    let limit = asked(1, why, one(rename("uploads", "large")));
    let by = super::ORTHORY;
    let mut cx = wide(&Book::of(vec![super::answered(
        limit,
        by,
        950,
        Answered::Ran,
    )]));
    press(&mut cx, "approval-tab-history");
    assert!(cuts(&mut cx, PHONE, why));
    assert!(!cuts(&mut cx, PHONE - 1., why));
}
