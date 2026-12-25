//! A `.schema` file drawn as its shapes by schema-view, the fields the reader opened and the one the
//! arrows are on kept in [`Files::schema_folds`] for the file on screen.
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
    let turns: schema_view::OnTurn =
        std::rc::Rc::new(cx.listener(move |view, turn: &schema_view::Turn, _, cx| {
            view.schema_folds.turns(&held, turn);
            cx.notify();
        }));
    schema_view::draw(
        "files-schema",
        record,
        view.schema_folds.held_in(path),
        &turns,
        ladder,
        theme,
    )
}
