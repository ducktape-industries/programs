//! A `.schema` file drawn as its shapes by schema-view, the fields the reader opened kept in
//! [`Files::schema_folds`] for the file on screen.
use view::design::Ladder;
use view::prelude::*;

use crate::Files;

pub(crate) fn draw(
    view: &Files,
    path: &str,
    record: &schema_view::Record,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Files>,
) -> AnyElement {
    let held = path.to_owned();
    let fold: schema_view::OnFold =
        std::rc::Rc::new(cx.listener(move |view, key: &String, _, cx| {
            view.schema_folds.flip(&held, key);
            cx.notify();
        }));
    schema_view::draw(
        "files-schema",
        record,
        view.schema_folds.open_in(path),
        &fold,
        ladder,
        theme,
    )
}
