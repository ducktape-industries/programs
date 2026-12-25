//! A `.schema` blob drawn as its shapes by schema-view, the fields the reader opened and the one the
//! arrows are on kept in [`Forge::schema_folds`] for the blob on screen.
use view::design::Ladder;
use view::prelude::*;

use crate::Forge;

pub(crate) fn draw(
    forge: &Forge,
    oid: &str,
    record: &schema_view::Record,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let held = oid.to_owned();
    let turns: schema_view::OnTurn =
        std::rc::Rc::new(cx.listener(move |forge, turn: &schema_view::Turn, _, cx| {
            forge.schema_folds.turns(&held, turn);
            cx.notify();
        }));
    schema_view::draw(
        "forge-schema",
        record,
        forge.schema_folds.held_in(oid),
        &turns,
        ladder,
        theme,
    )
}
