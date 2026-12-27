//! The page a reader stands at before it is read: blank paper under what its title will be, and why
//! it does not open where it does not.
use view::design::{self, space};
use view::prelude::*;
use view::{Div, Stateful};

use crate::open_page::Unopened;
use crate::{Cx, Kit, Pages, words};

pub(crate) fn title(view: &Pages) -> (String, bool) {
    match (view.listed_title(), view.unopened()) {
        (Some(title), _) => (title, false),
        (None, None) => (words::READING_PAGE.to_owned(), true),
        (None, Some(_)) => (says!("Page", "페이지").to_owned(), false),
    }
}

pub(crate) fn body(view: &Pages, cx: Cx, k: &Kit) -> AnyElement {
    match view.unopened() {
        None => super::blocks::unread_paper(view, k),
        Some(Unopened::Gone) => design::empty_state(
            "pages-gone",
            "file-question-mark",
            words::GONE,
            words::GONE_HINT,
            &k.ladder,
            &k.theme,
        )
        .into_any_element(),
        Some(Unopened::Refused(sentence)) => {
            refused(sentence, cx, k).m(space::BLOCK).into_any_element()
        }
    }
}

pub(crate) fn refused(sentence: &str, cx: Cx, k: &Kit) -> Stateful<Div> {
    let again = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.open_again(cx));
    design::refused(
        "pages-page",
        sentence.to_owned(),
        &k.ladder,
        &k.theme,
        again,
    )
}
