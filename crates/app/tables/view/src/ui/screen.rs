//! A screen somebody made for the table, in the place of its rows: json-render draws it, each figure as its
//! program answers whoever looks.
use json_render::Setting;
use view::design::{self, Ladder, space};
use view::prelude::*;

use super::Look;
use crate::Tables;

/// The screen of the view that is open, once its text is here.
pub(crate) fn drawn(
    view: &Tables,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tables>,
) -> Option<AnyElement> {
    let text = view.open.screen.ready()?.as_deref()?;
    let (table, saved) = (view.route.table()?, view.open.asks.view?);
    let key = format!("table-screen-{table}-{saved}");
    let setting = Setting::default();
    Some((view.screens).draw_as(setting, &key, text, ladder, theme, cx))
}

pub(super) fn screen(view: &Tables, look: Look, cx: &mut Context<Tables>) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let read = &view.open.screen;
    let drawn = match (read.ready(), read.failed()) {
        (Some(_), _) => {
            let page = div()
                .w_full()
                .p(space::MD)
                .pb(design::bar_room(ladder.touch))
                .children(drawn(view, ladder, theme, cx));
            page.into_any_element()
        }
        (None, Some(refused)) => {
            let why = design::sentence(refused);
            let again = cx.listener(|view: &mut Tables, _: &ClickEvent, _, cx| {
                view.read_screen_again(cx);
            });
            design::refused("table-screen", why, ladder, theme, again).into_any_element()
        }
        (None, None) => {
            let coming = design::coming(
                "table-screen-coming",
                say!(reading_the_table),
                ladder,
                theme,
            );
            coming.build().into_any_element()
        }
    };
    div()
        .id("table-screen-shown")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .child(drawn)
        .into_any_element()
}
