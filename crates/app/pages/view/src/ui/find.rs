//! The open page's find bar: the view SDK's, asking the page's find.
use view::find::Bar;
use view::prelude::*;
use view::wire;

use crate::find::FIELD;
use crate::{Cx, Kit, Pages, words};

pub(crate) fn bar(view: &Pages, cx: Cx, k: &Kit) -> Option<AnyElement> {
    let find = view.open_page.find.as_ref()?;
    let changed =
        cx.listener(|view: &mut Pages, _: &wire::TextChange, _, cx| view.find_changed(cx));
    let step = cx.listener(|view: &mut Pages, forward: &bool, _, cx| view.find_step(*forward, cx));
    let close = cx.listener(|view: &mut Pages, _: &(), window, cx| view.find_close(window, cx));
    let bar = Bar::new(FIELD, find, words::FIND_IN_PAGE)
        .said(view.find_said())
        .on_change(changed)
        .on_step(step)
        .on_close(close);
    Some(bar.draw(&k.ladder, &k.theme).into_any_element())
}
