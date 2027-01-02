//! The desk's sidebar in large letters, which leave its column half as wide: at its own width a row
//! is one line as it always was, and past that a name is whole and its marks go under it.
use super::groups::{HEAD, row, three_put_together_and_two_opened_after};
use super::*;

fn wraps(cx: &TestAppContext, line: &str) -> bool {
    cx.style(line).flex_wrap == Some(view::wire::gpui::FlexWrap::Wrap)
}

#[test]
fn a_row_is_one_line_in_the_column_it_starts_with_and_whole_in_half_of_it() {
    let Workspace { mut cx, .. } = three_put_together_and_two_opened_after();
    cx.simulate_resize(236., 600.);
    cx.run_until_parked();
    let lines = [HEAD.to_owned(), row("sealpond"), "folder-1".to_owned()];
    for line in &lines {
        assert!(!wraps(&cx, line), "{line} stands as it did");
    }
    assert!(!cx.cut().is_empty());
    cx.simulate_resize(121., 309.);
    cx.run_until_parked();
    for line in &lines {
        assert!(wraps(&cx, line), "{line}");
    }
    assert_eq!(cx.cut(), [""; 0]);
}
