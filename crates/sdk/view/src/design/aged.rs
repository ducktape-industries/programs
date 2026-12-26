//! How long ago something was, an element of its own: the block that moves its words draws those words
//! and nothing around them.
use gpui::Styled;

use crate::{ElementId, InteractiveElement, Memo, ParentElement, div, memo};

/// How long before `now` a time was, both in milliseconds: `design::ago`, or a view's own words.
pub type Worded = fn(u64, u64) -> String;

/// `then` as `words` tells it at the chain's time, in the ink around it, and nothing till the view
/// heard a time (`cx.time_is`). `id` is unique under the nearest element around it with an id, so
/// each row that tells one has an id of its own.
pub fn aged(id: impl Into<ElementId>, then: u64, words: Worded) -> Memo {
    let id = id.into();
    memo(id.clone(), (then, words as usize), move |_, app| {
        let said = app.timed(move |now| words(now, then));
        div()
            .id(id.clone())
            .flex_none()
            .whitespace_nowrap()
            .child(said.unwrap_or_default())
    })
}
