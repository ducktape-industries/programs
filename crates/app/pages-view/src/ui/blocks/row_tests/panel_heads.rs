use super::*;
use crate::{Side, words};
use view::design::{POINTER, TOUCH, space};

#[test]
fn the_comments_head_uses_the_touch_target_instead_of_padding_it_again() {
    for (width, touch) in [(390., true), (2000., false)] {
        let mut cx = discussed_on(width, touch, |view| {
            view.talk.parts = Loadable::Ready(vec![heard(5, 2)]);
        });
        cx.simulate_click("pages-row-5-comments");
        cx.run_until_parked();
        let head = &cx.node("pages-bubble-5").children()[0];
        let row = &cx.styles()[head.style().unwrap()];
        let close = "pages-bubble-5-close";
        let button = cx.style(close);
        assert!(cx.has_text(words::COMMENTS));
        let action = cx.interactivity(close);
        assert_eq!(action.aria.label.as_deref(), Some(words::CLOSE));
        assert!(action.focusable);
        let padding = (row.padding.top, row.padding.bottom);
        if touch {
            assert_eq!(padding, (None, None));
            assert_eq!(row.flex_shrink, Some(0.));
            assert_eq!(row.size.height, None);
            assert_eq!(row.min_size.height, None);
            assert_eq!(button.size.width, Some(TOUCH.hit.into()));
            assert_eq!(button.size.height, Some(TOUCH.hit.into()));
        } else {
            let pad = Some(space::SM.into());
            assert_eq!(padding, (pad, pad));
            assert_eq!(button.min_size.height, Some(POINTER.hit.into()));
        }
        cx.simulate_click(close);
        cx.run_until_parked();
        assert!(cx.find("pages-bubble-5").is_none());
    }
}

#[test]
fn side_panels_leave_close_to_the_sheet_only_on_a_phone() {
    for (side, name) in [(Side::History, "history"), (Side::Discussion, "discussion")] {
        let close = format!("pages-{name}-close");
        let phone = discussed_on(390., true, |view| view.side = side);
        assert!(phone.find(&format!("pages-{name}-sheet")).is_some());
        assert!(phone.find(&close).is_none());
        let mut desktop = discussed(2000., |view| view.side = side);
        assert!(desktop.find("pages-side").is_some());
        desktop.simulate_click(&close);
        desktop.run_until_parked();
        assert!(desktop.find("pages-side").is_none());
    }
}
