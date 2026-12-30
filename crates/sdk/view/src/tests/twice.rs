//! A title row under a finger holds one `···`, which is the phone's.
use super::*;
use crate::design::{self, Nav};

#[derive(Default, Serialize, Deserialize)]
struct Plan;

impl View for Plan {
    const NAME: &'static str = "Plan";
}

impl Render for Plan {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (ladder, theme) = (window.ladder(), *cx.global::<Theme>());
        let glyph = design::icon("ellipsis", ladder.icon);
        let more = design::icon_button("more", glyph, "More", &ladder, &theme, |_, _, _| {});
        design::page("plan", "Van plan", Nav::Child, &ladder, &theme).trailing(more)
    }
}

#[test]
fn a_pointers_title_row_may_hold_a_more() {
    let mut cx = TestAppContext::new();
    cx.open::<Plan>();
    assert!(cx.has_text("Van plan"));
}

#[test]
#[should_panic(expected = "a phone draws a `···` of its own")]
fn a_second_more_in_a_title_row_under_a_finger_fails_a_views_test() {
    let mut cx = TestAppContext::new();
    cx.open::<Plan>();
    cx.simulate_touch(true);
}
