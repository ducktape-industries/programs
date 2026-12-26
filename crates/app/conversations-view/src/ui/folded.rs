//! A Details block as both designs draw it: its summary a button that opens and shuts it, and the
//! blocks it folds drawn under it, inset, while it is open.
use view::design::Ladder;
use view::prelude::*;

use crate::Conversation;
use crate::in_place::toggles;

pub(crate) fn view(
    key: String,
    label: String,
    summary: AnyElement,
    folded: Option<Vec<AnyElement>>,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let open = folded.is_some();
    let toggled = key.clone();
    let click = toggles(move |chat, cx| chat.toggle_opened(&toggled, cx), cx);
    let head = div()
        .id(format!("{key}-summary"))
        .flex()
        .items_center()
        .gap(design::space::XS)
        .min_h(ladder.hit)
        .cursor_pointer()
        .role(Role::Button)
        .aria_label(label)
        .aria_expanded(open)
        .focusable()
        .on_click(click)
        .consumes_click()
        .child(div().min_w(px(0.)).child(summary))
        .child(design::drop_mark(open, ladder.icon).text_color(theme.muted));
    let body = folded.map(|blocks| {
        div()
            .flex()
            .flex_col()
            .gap(design::space::XS)
            .pl(design::space::SM)
            .border_l_2()
            .border_color(theme.border)
            .children(blocks)
    });
    let body = body.map(|body| div().pt(design::space::XXS).child(body));
    div()
        .id(key)
        .flex()
        .flex_col()
        .child(head)
        .child(design::unfolded("held", body))
        .into_any_element()
}
