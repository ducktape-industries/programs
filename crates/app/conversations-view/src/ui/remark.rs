//! A notice with no subject that links a message, drawn as a quote: the place the message was said
//! at, as its program names it, over the message as it reads now (`cards::Remark`); a press on the
//! place opens it as the link card does.
use view::prelude::*;

use crate::Conversation;

pub(crate) fn view(
    chat: &Conversation,
    id: String,
    link: &str,
    said: Vec<AnyElement>,
    cx: &mut Context<Conversation>,
    theme: &Theme,
) -> AnyElement {
    let remark = chat.remark(link);
    let named = remark.as_ref().and_then(|remark| remark.place);
    let place = named.unwrap_or(link).to_owned();
    let opens = remark.map_or_else(|| link.to_owned(), |remark| remark.opens);
    let open = cx.listener(move |chat: &mut Conversation, _: &ClickEvent, _, cx| {
        chat.open_in_pane(opens.clone(), cx)
    });
    let quoted = div()
        .id(format!("{id}-place"))
        .role(view::Role::Link)
        .aria_label(format!("Open {place}"))
        .focusable()
        .consumes_keys(["enter", "space"])
        .cursor_pointer()
        .border_l_2()
        .border_color(theme.border_strong)
        .pl(design::space::SM)
        .text_color(theme.muted)
        .line_clamp(2)
        .text_ellipsis()
        .child(place)
        .on_click(open)
        .consumes_click();
    div()
        .id(id)
        .flex()
        .flex_col()
        .gap(design::space::XXS)
        .child(quoted)
        .children(said)
        .into_any_element()
}
