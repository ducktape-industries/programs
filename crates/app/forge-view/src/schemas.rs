//! A `.schema` blob drawn as its shapes by schema-view, the fields the reader opened kept in
//! [`Forge::schema_folds`] for the blob on screen.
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
    let fold: schema_view::OnFold =
        std::rc::Rc::new(cx.listener(move |forge, key: &String, _, cx| {
            forge.schema_folds.flip(&held, key);
            cx.notify();
        }));
    schema_view::draw(
        "forge-schema",
        record,
        forge.schema_folds.open_in(oid),
        &fold,
        ladder,
        theme,
    )
}
