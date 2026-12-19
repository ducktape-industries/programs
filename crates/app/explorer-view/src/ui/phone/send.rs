//! The phone's Send an op: a row on a program's page that opens it, and the sheet with the op as
//! typed or linked in, what its program says it does, Copy link, Close and Send (`sending.rs`).
use view::design::space;
use view::methods::Description;
use view::prelude::*;
use view::wire::TextChange;
use view::{Div, Stateful};

use crate::sending::{Read, Sending};
use crate::state::Note;
use crate::{Cx, Explorer, words};

use super::Look;
use super::tx::value;

pub(super) fn row(name: &str, cx: Cx, k: &Look) -> Stateful<Div> {
    let name = name.to_owned();
    let open = cx.listener(move |view: &mut Explorer, _: &ClickEvent, _, cx| {
        view.open_send(name.clone(), "", cx)
    });
    let row = design::row("explorer-send-open", &k.ladder, &k.theme);
    design::pressed(row, &k.ladder)
        .role(Role::Button)
        .aria_label(words::SEND_AN_OP)
        .focusable()
        .on_click(open)
        .child(div().flex_1().truncate().child(words::SEND_AN_OP))
}

pub(super) fn sheet(view: &Explorer, cx: Cx, k: &Look) -> Option<AnyElement> {
    let sending = view.sending.as_ref()?;
    let title = words::send_to(&sending.program);
    let reread = cx.listener(|view: &mut Explorer, _: &TextChange, _, cx| view.read_op(cx));
    let input = Input::new("explorer-send-op", &sending.op, words::OP)
        .placeholder(words::OP_HINT)
        .on_change(reread);
    let field = design::field(input, &k.ladder, &k.theme)
        .label(words::OP)
        .mono();
    let problem = sending.problem.as_ref().map(|problem| {
        div()
            .id("explorer-send-problem")
            .text_type(k.ladder.secondary)
            .text_color(k.theme.danger)
            .child(problem.clone())
    });
    let dismiss = cx.listener(|view: &mut Explorer, _: &(), _, cx| view.close_send(cx));
    let send = cx.listener(|view: &mut Explorer, _: &ClickEvent, _, cx| view.send_op(cx));
    let close = cx.listener(|view: &mut Explorer, _: &ClickEvent, _, cx| view.close_send(cx));
    let copy = view.send_link().map(|link| {
        let copy = cx.listener(move |view: &mut Explorer, _: &ClickEvent, _, cx| {
            view.copy(link.clone(), words::LINK, cx)
        });
        design::button("explorer-send-link", "Copy link", &k.ladder, &k.theme, copy)
            .kind(design::Kind::Outline)
    });
    let copied = view
        .note
        .as_ref()
        .filter(|note| matches!(note, Note::Copied(_)))
        .map(|note| {
            div()
                .id("explorer-send-copied")
                .text_type(k.ladder.secondary)
                .text_color(k.theme.muted)
                .child(words::note(note))
        });
    let verbs = design::form_verbs(
        design::button("explorer-send-close", "Close", &k.ladder, &k.theme, close)
            .kind(design::Kind::Quiet),
        design::button(
            "explorer-send-submit",
            words::SEND,
            &k.ladder,
            &k.theme,
            send,
        )
        .kind(design::Kind::Primary)
        .enabled(sending.ready())
        .busy(sending.busy),
    );
    let body = div()
        .flex()
        .flex_col()
        .gap(space::LG)
        .p(design::SHEET_INSET)
        .child(field)
        .children(said(view, sending, cx, k))
        .children(problem)
        .children(copy)
        .children(copied)
        .child(verbs);
    Some(
        design::sheet("explorer-send-sheet", title.clone(), &k.ladder, &k.theme)
            .on_dismiss(dismiss)
            .child(
                div()
                    .id("explorer-send")
                    .flex()
                    .flex_col()
                    .child(design::sheet_title(
                        "explorer-send-head",
                        title,
                        &k.ladder,
                        &k.theme,
                    ))
                    .child(body),
            )
            .into_any_element(),
    )
}

fn said(view: &Explorer, sending: &Sending, cx: Cx, k: &Look) -> Option<AnyElement> {
    let quiet = |text: String, color: Hsla| {
        div()
            .id("explorer-send-read")
            .text_type(k.ladder.secondary)
            .text_color(color)
            .child(text)
            .into_any_element()
    };
    match &sending.read {
        Read::Empty => None,
        Read::Reading => Some(
            view::design::waiting("explorer-send-read", words::READING_OP, &k.theme)
                .into_any_element(),
        ),
        Read::Unread(why) => Some(quiet(why.clone(), k.theme.danger)),
        Read::Op { said, .. } => Some(described(view, said, cx, k)),
    }
}

fn described(view: &Explorer, said: &Description, cx: Cx, k: &Look) -> AnyElement {
    let fields = said.fields.iter().enumerate().map(|(index, field)| {
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .text_type(k.ladder.small)
                    .text_color(k.theme.muted)
                    .child(field.label.clone()),
            )
            .child(value(view, &field.value, &format!("send-{index}"), cx, k))
    });
    div()
        .id("explorer-send-said")
        .p(space::LG)
        .flex()
        .flex_col()
        .gap(space::SM)
        .bg(k.theme.surface)
        .text_type(k.ladder.small)
        .child(said.title.clone())
        .children(fields)
        .into_any_element()
}
