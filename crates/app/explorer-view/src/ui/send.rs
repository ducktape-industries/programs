//! The desktop's Send an op form under a program page's title: the op as typed or linked in,
//! what its program says it does, Send and Copy link (`sending.rs`).
use super::*;
use crate::sending::{Read, Sending};
use view::design::Ladder;
use view::methods::Description;
use view::wire::TextChange;

const OP_W: Pixels = px(560.);

pub(super) fn opener(name: &str, cx: Cx, theme: &Theme) -> AnyElement {
    let name = name.to_owned();
    press(
        "explorer-send-open",
        words::SEND_AN_OP,
        cx,
        theme,
        move |view, cx| view.open_send(name.clone(), "", cx),
    )
}

pub(super) fn form(
    view: &Explorer,
    name: &str,
    cx: Cx,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let sending = view
        .sending
        .as_ref()
        .filter(|sending| sending.program == name)?;
    let reread = cx.listener(|view: &mut Explorer, _: &TextChange, _, cx| view.read_op(cx));
    let field = Input::new("explorer-send-op", &sending.op, words::OP)
        .h(design::size::CONTROL)
        .w(OP_W)
        .px_2()
        .border_1()
        .border_color(theme.border_strong)
        .bg(theme.background)
        .text_size(design::text::SECONDARY)
        .placeholder(words::OP_HINT)
        .on_change(reread);
    let send = cx.listener(|view: &mut Explorer, _: &ClickEvent, _, cx| view.send_op(cx));
    let close = cx.listener(|view: &mut Explorer, _: &ClickEvent, _, cx| view.close_send(cx));
    let copy = view.send_link().map(|link| {
        let copy = cx.listener(move |view: &mut Explorer, _: &ClickEvent, _, cx| {
            view.copy(link.clone(), words::LINK, cx)
        });
        let copied = view.copied(words::LINK);
        design::button("explorer-send-link", "Copy link", ladder, theme, copy)
            .kind(design::Kind::Outline)
            .result(words::LINK_COPIED, copied)
    });
    Some(
        div()
            .id("explorer-send")
            .flex()
            .flex_col()
            .gap_2()
            .px_5()
            .py_3()
            .border_b_1()
            .border_color(theme.border)
            .bg(theme.surface)
            .child(design::heading(
                "explorer-send-title",
                words::send_to(name),
                3,
                theme,
            ))
            .child(field)
            .children(said(view, sending, cx, theme))
            .children(sending.problem.as_ref().map(|problem| {
                div()
                    .id("explorer-send-problem")
                    .text_size(design::text::SECONDARY)
                    .text_color(theme.danger)
                    .child(problem.clone())
            }))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        design::button("explorer-send-submit", words::SEND, ladder, theme, send)
                            .kind(design::Kind::Primary)
                            .enabled(sending.ready()),
                    )
                    .children(copy)
                    .child(
                        design::button("explorer-send-close", "Close", ladder, theme, close)
                            .kind(design::Kind::Outline),
                    ),
            )
            .into_any_element(),
    )
}

fn said(view: &Explorer, sending: &Sending, cx: Cx, theme: &Theme) -> Option<AnyElement> {
    let quiet = |text: String, color: Hsla| {
        div()
            .id("explorer-send-read")
            .text_size(design::text::SECONDARY)
            .text_color(color)
            .child(text)
            .into_any_element()
    };
    match &sending.read {
        Read::Empty => None,
        Read::Reading => Some(
            view::design::waiting("explorer-send-read", words::READING_OP, theme)
                .into_any_element(),
        ),
        Read::Unread(why) => Some(quiet(why.clone(), theme.danger)),
        Read::Op { said, .. } => Some(described(view, said, cx, theme)),
    }
}

fn described(view: &Explorer, said: &Description, cx: Cx, theme: &Theme) -> AnyElement {
    let fields = said.fields.iter().enumerate().map(|(index, field)| {
        div()
            .flex()
            .items_center()
            .gap_4()
            .child(
                mono(field.label.clone())
                    .w(design::widths::LABEL)
                    .flex_shrink_0()
                    .text_color(theme.muted),
            )
            .child(div().flex_1().child(transactions::value(
                view,
                &field.value,
                &format!("send-{index}"),
                cx,
                theme,
            )))
    });
    div()
        .id("explorer-send-said")
        .p_4()
        .flex()
        .flex_col()
        .gap_1()
        .bg(theme.background)
        .border_1()
        .border_color(theme.border)
        .child(
            div()
                .font_weight(FontWeight::MEDIUM)
                .child(said.title.clone()),
        )
        .children(fields)
        .into_any_element()
}
