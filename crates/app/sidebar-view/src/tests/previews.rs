//! The card a row of Desk shows under the pointer: beside the row of the app's own sidebar, and in a
//! pane, where the row is whole, only with more to say than the row and short of its star and ×.
use view::methods::WatchSlotWindows;
use view::preview::{Preview, PreviewBody};
use view::wire::{Anchor, Node};
use view::{MouseMoveEvent, ScrollEvent};

use super::*;
use crate::DESK;
use crate::desk::Shown;

const WIDE: f32 = 800.;

fn card(cx: &TestAppContext) -> Option<(Anchor, f32)> {
    fn find(node: &Node) -> Option<(Anchor, f32)> {
        if let Node::Anchored {
            anchor,
            position: Some([right, _]),
            children,
            ..
        } = node
        {
            let mut held = children.iter();
            let holds_the_card = held.any(|child| child.key() == Some("sidebar-preview"));
            if holds_the_card {
                return Some((*anchor, *right));
            }
        }
        node.children().iter().find_map(find)
    }
    find(cx.root())
}

fn points_at_a_row(cx: &mut TestAppContext) {
    let row = format!("row-{}", open_key("programs", "a"));
    cx.simulate_bounds(&format!("bounds-{row}"), (0., 40.), (WIDE, 26.));
    cx.simulate_hover(&row, true);
    cx.run_until_parked();
    assert_eq!(card(cx), None, "the row came under a hand at rest");
    cx.simulate_mouse_move(&row, MouseMoveEvent::default());
    cx.run_until_parked();
}

#[test]
fn a_pane_shows_a_card_only_with_more_to_say_and_short_of_the_rows_own_marks() {
    let Acting { mut cx, view, .. } = desk_of_two();
    points_at_a_row(&mut cx);
    assert_eq!(card(&cx), None, "the row's title is all there is to say");
    cx.update(&view, |sidebar, _, cx| {
        let previewing = sidebar.previewing.as_mut();
        previewing.expect("the row's program is asked").shown = Shown::Read(Preview {
            title: "Roster".into(),
            caption: "3 programs".into(),
            body: PreviewBody::Nothing,
        });
        cx.notify();
    });
    cx.run_until_parked();
    let (corner, right) = card(&cx).expect("its program had more to say");
    let mark = f32::from(view::design::POINTER.hit.to_pixels(cx.rem_size()));
    assert_eq!(corner, Anchor::TopRight);
    assert!(right < WIDE - 2. * mark, "{right} is over a mark");
}

#[test]
fn the_apps_sidebar_shows_the_card_beside_the_row_and_lets_it_go_as_the_rows_scroll() {
    let Acting { mut cx, .. } = desk_of_two();
    cx.host().stream::<WatchSlotWindows>().send(filer_here());
    cx.run_until_parked();
    points_at_a_row(&mut cx);
    assert_eq!(card(&cx), Some((Anchor::TopLeft, WIDE)));
    cx.simulate_scroll_wheel(DESK, ScrollEvent::default());
    cx.run_until_parked();
    assert_eq!(card(&cx), None, "another row is under the pointer now");
}
