//! Which rows a finger feels as it scrolls: a list's own, on a device a finger scrolls.
use super::*;
use crate::wire;

fn is_a_detent<E: crate::IntoElement>(element: impl FnOnce() -> E) -> bool {
    let (node, ..): (wire::Node, wire::Styles, _) =
        crate::testing::lower(|_: &mut Context<()>| element());
    node.interactivity().is_some_and(|row| row.detent)
}

#[test]
fn a_lists_rows_are_detents_where_a_finger_scrolls_them() {
    let theme = Theme::light();
    for (ladder, feels) in [(&TOUCH, true), (&POINTER, false)] {
        assert_eq!(is_a_detent(|| row("row", ladder, &theme)), feels);
        let side = || sidebar_row("side", false, ladder, &theme);
        assert_eq!(is_a_detent(side), feels);
    }
    let line = || div().id("line").detent();
    assert!(is_a_detent(line));
}
