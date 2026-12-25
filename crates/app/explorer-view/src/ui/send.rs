//! The desktop's Send an op form under a program page's title: the op as typed or linked in,
//! what its program says it does, Send and Copy link (`sending.rs`).
use super::*;
use crate::sending::{Read, Sending};
use view::design::Ladder;
use view::methods::Description;
use view::wire::TextChange;

const OP_W: Pixels = px(560.);

pub(super) fn opener(cx: Cx, theme: &Theme) -> AnyElement {
    press(
        "explorer-send-open",
        words::SEND_AN_OP,
        cx,
        theme,
        |view, window, cx| {
            view.open_send("", cx);
            window.focus("explorer-send-op");
        },
    )
}

pub(super) fn form(view: &Explorer, cx: Cx, theme: &Theme, ladder: &Ladder) -> Option<AnyElement> {
    let sending = view.sending()?;
    let sending = sending.get();
    let reread = cx.listener(|view: &mut Explorer, _: &TextChange, _, cx| view.read_op(cx));
    let field = design::field_box(
        Input::new("explorer-send-op", &sending.op, words::OP),
        &design::POINTER,
        theme,
    )
    .w(OP_W)
    .placeholder(words::OP_HINT)
    .on_change(reread);
    let send = cx.listener(|view: &mut Explorer, _: &ClickEvent, _, cx| view.send_op(cx));
    let close = cx.listener(|view: &mut Explorer, _: &ClickEvent, window, cx| {
        view.close_send(cx);
        window.focus("explorer-send-open");
    });
    let copy = view.send_link(&sending).map(|link| {
        let copy = cx.listener(move |view: &mut Explorer, _: &ClickEvent, _, cx| {
            view.copy(link.clone(), COPY_SENT, cx)
        });
        let answer = view.here.answers.of(COPY_SENT, cx);
        design::button(COPY_SENT, "Copy link", ladder, theme, copy)
            .kind(design::Kind::Outline)
            .result(words::LINK_COPIED, answer)
    });
    Some(
        div()
            .id("explorer-send")
            .flex()
            .flex_col()
            .gap(design::space::SM)
            .px(design::space::BLOCK)
            .py(design::space::MD)
            .border_b_1()
            .border_color(theme.border)
            .bg(theme.surface)
            .child(design::heading(
                "explorer-send-title",
                words::send_to(&sending.program),
                3,
                theme,
            ))
            .child(field)
            .children(said(view, &sending, cx, theme))
            .children(sending.problem.as_ref().map(|problem| {
                design::alerted(div().id("explorer-send-problem"))
                    .text_size(design::text::SECONDARY)
                    .text_color(theme.danger)
                    .child(problem.clone())
            }))
            .child(
                div()
                    .flex()
                    .gap(design::space::SM)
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
        design::announced(div().id("explorer-send-read"))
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
            .gap(design::space::LG)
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
        .p(design::space::LG)
        .flex()
        .flex_col()
        .gap(design::space::XXS)
        .bg(theme.background)
        .border_1()
        .border_color(theme.border)
        .child(
            design::announced(div().id("explorer-send-title-read"))
                .font_weight(FontWeight::MEDIUM)
                .child(said.title.clone()),
        )
        .children(fields)
        .into_any_element()
}
