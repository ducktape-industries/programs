//! Read-only detail for one recorded payload, independent of other frames.
use crate::Agents;
use crate::results::Kept;
use crate::walked::List;
use view::design::{Ladder, fonts, space};
use view::prelude::*;
use view::{Div, Stateful};

const DETAIL: &str = "payload-detail";

pub(crate) struct Opened {
    key: String,
    pressed: String,
    title: String,
    raw: String,
    pub(crate) read: Option<harness_contract::BlobId>,
    failed: bool,
    raw_open: bool,
}

impl Opened {
    pub(crate) fn frame(frame: &harness_contract::Frame) -> Opened {
        let (read, failed) = match &frame.body {
            harness_contract::Body::Read { blob, .. } => (Some(*blob), false),
            harness_contract::Body::Result { failed, .. }
            | harness_contract::Body::Arrived { failed, .. } => (None, *failed),
            harness_contract::Body::Refused { .. } => (None, true),
            _ => (None, false),
        };
        Opened {
            key: format!("context-{}", frame.seq),
            pressed: List::Frames.id(),
            title: format!("Frame {}", frame.seq),
            raw: frame.body.text(),
            read,
            failed,
            raw_open: false,
        }
    }
}

pub(super) enum Raw<'a> {
    Text(&'a str),
    Read(&'a str, harness_contract::BlobId),
}

pub(super) fn row(
    key: String,
    title: String,
    raw: Raw,
    failed: bool,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let id = format!("payload-{key}");
    let (raw, read) = match raw {
        Raw::Text(text) => (text, None),
        Raw::Read(text, blob) => (text, Some(blob)),
    };
    let held = raw.to_owned();
    let label = title.clone();
    let open = cx.listener(move |view: &mut Agents, _: &ClickEvent, window, cx| {
        window.focus("payload-close");
        view.sheet = None;
        view.payload = Some(Opened {
            key: key.clone(),
            pressed: format!("payload-{key}"),
            title: title.clone(),
            raw: held.clone(),
            read,
            failed,
            raw_open: false,
        });
        cx.notify();
    });
    div()
        .min_w_0()
        .w_full()
        .flex()
        .flex_col()
        .when(failed, |row| row.text_color(theme.danger))
        .child(
            div()
                .id(id)
                .role(Role::Button)
                .focusable()
                .cursor_pointer()
                .min_h(ladder.hit)
                .flex()
                .items_center()
                .gap(space::SM)
                .w_full()
                .min_w_0()
                .whitespace_normal()
                .on_click(open)
                .consumes_click()
                .map(|row| design::pressed_row(row, ladder))
                .child(div().flex_1().min_w_0().child(label))
                .child(design::chevron(ladder, theme).flex_none()),
        )
        .child(
            div()
                .min_w_0()
                .w_full()
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .truncate()
                .child(crate::words::first_line(raw)),
        )
        .into_any_element()
}

fn close(view: &mut Agents, window: &mut Window) {
    if let Some(opened) = view.payload.take() {
        window.focus(opened.pressed);
    }
}

fn content(value: &serde_json::Value, theme: &Theme, ladder: &Ladder) -> AnyElement {
    match value {
        serde_json::Value::Object(fields) => div()
            .min_w_0()
            .w_full()
            .flex()
            .flex_col()
            .gap(space::SM)
            .when(fields.is_empty(), |body| body.child(words("{}", ladder)))
            .children(fields.iter().map(|(name, value)| {
                div()
                    .min_w_0()
                    .w_full()
                    .flex()
                    .flex_col()
                    .child(
                        super::flow()
                            .text_type(ladder.caption)
                            .text_color(theme.muted)
                            .child(name.clone()),
                    )
                    .child(content(value, theme, ladder))
            }))
            .into_any_element(),
        serde_json::Value::Array(items) => div()
            .min_w_0()
            .w_full()
            .flex()
            .flex_col()
            .gap(space::SM)
            .when(items.is_empty(), |body| body.child(words("[]", ladder)))
            .children(items.iter().map(|value| content(value, theme, ladder)))
            .into_any_element(),
        serde_json::Value::String(text) => words(text, ladder).into_any_element(),
        value => words(&value.to_string(), ladder).into_any_element(),
    }
}

fn words(text: &str, ladder: &Ladder) -> Div {
    div()
        .min_w_0()
        .w_full()
        .whitespace_normal()
        .text_type(ladder.body)
        .child(text.to_owned())
}

/// The payload opened, if one is.
pub(super) fn body(
    view: &Agents,
    cx: &Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let (theme, ladder) = (*theme, *ladder);
    view.payload.as_ref()?;
    let body = cx.part(DETAIL, move |view, _, cx| {
        let opened = view.payload.as_ref();
        let drawn = opened.map(|opened| detail(view, opened, cx, &theme, &ladder));
        drawn.unwrap_or_else(|| div().id(DETAIL))
    });
    Some(body.into_any_element())
}

fn detail(
    view: &Agents,
    opened: &Opened,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let raw_key = format!("payload-raw-{}", opened.key);
    let raw_open = opened.raw_open;
    let (raw, failed) = match &opened.read {
        Some(blob) => {
            let kept = view.talk().map(|talk| talk.results.get(blob));
            let kept = kept.unwrap_or(Kept::Reading);
            (kept.words().to_owned(), kept.failed())
        }
        None => (opened.raw.clone(), opened.failed),
    };
    let parsed = serde_json::from_str::<serde_json::Value>(&raw);
    let readable = match parsed {
        Ok(value) => content(&value, theme, ladder),
        Err(_) => words(&raw, ladder).into_any_element(),
    };
    let dismiss_button = cx.listener(|view: &mut Agents, _: &ClickEvent, window, cx| {
        close(view, window);
        cx.notify();
    });
    let copy_raw = raw.clone();
    let copy = cx
        .listener(move |view: &mut Agents, _: &ClickEvent, _, cx| view.copy(copy_raw.clone(), cx));
    div()
        .id(DETAIL)
        .role(Role::Group)
        .aria_label("Recorded payload")
        .on_key_down(
            cx.listener(|view: &mut Agents, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    close(view, window);
                    cx.notify();
                }
            }),
        )
        .min_w_0()
        .w_full()
        .flex()
        .flex_col()
        .gap(space::LG)
        .child(
            div()
                .min_w_0()
                .flex()
                .flex_wrap()
                .justify_between()
                .items_center()
                .gap(space::SM)
                .child(
                    design::heading("payload-title", opened.title.clone(), 2, theme)
                        .max_w_full()
                        .min_w_0()
                        .whitespace_normal(),
                )
                .child(
                    design::button("payload-close", "Close", ladder, theme, dismiss_button)
                        .kind(design::Kind::Quiet),
                ),
        )
        .when(failed, |body| body.text_color(theme.danger))
        .child(readable)
        .child(
            div()
                .id(raw_key)
                .role(Role::Button)
                .aria_expanded(raw_open)
                .focusable()
                .cursor_pointer()
                .min_h(ladder.hit)
                .flex()
                .items_center()
                .gap(space::XS)
                .on_click(cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| {
                    if let Some(opened) = &mut view.payload {
                        opened.raw_open = !opened.raw_open;
                        cx.notify();
                    }
                }))
                .map(|row| design::pressed_row(row, ladder))
                .child(design::fold_mark(raw_open, ladder.icon_row).text_color(theme.faint))
                .child("Raw payload"),
        )
        .when(raw_open, |body| {
            body.child(
                div()
                    .min_w_0()
                    .w_full()
                    .p(space::SM)
                    .bg(theme.surface)
                    .whitespace_normal()
                    .font_family(fonts::FAMILY_MONO)
                    .text_type(ladder.code)
                    .child(raw.clone()),
            )
        })
        .child(
            design::button("payload-copy", "Copy raw payload", ladder, theme, copy)
                .result("Copied", view.answers.of(&raw, cx))
                .kind(design::Kind::Quiet),
        )
}

pub(super) fn sheet(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let body = body(view, cx, theme, ladder)?;
    let dismiss = cx.listener(|view: &mut Agents, _: &(), window, cx| {
        close(view, window);
        cx.notify();
    });
    Some(
        design::sheet("payload-sheet", "Recorded payload", ladder, theme)
            .on_dismiss(dismiss)
            .child(div().min_w_0().p(space::BLOCK).child(body))
            .into_any_element(),
    )
}
