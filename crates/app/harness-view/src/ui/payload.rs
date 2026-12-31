//! Read-only detail for one recorded payload, independent of other frames.
use crate::Agents;
use crate::results::{Kept, READING};
use crate::walked::List;
use view::design::{Ladder, fonts, space};
use view::prelude::*;
use view::{Div, Stateful};

const DETAIL: &str = "payload-detail";

#[derive(Clone)]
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
    pub(super) fn of(key: &str, title: &str, raw: &str, failed: bool) -> Opened {
        Opened {
            key: key.to_owned(),
            pressed: Opened::row_of(key),
            title: title.to_owned(),
            raw: raw.to_owned(),
            read: None,
            failed,
            raw_open: false,
        }
    }

    pub(super) fn row_of(key: &str) -> String {
        format!("payload-{key}")
    }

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
            title: say!(frame_seq, seq = frame.seq),
            raw: frame.body.text(),
            read,
            failed,
            raw_open: false,
        }
    }
}

impl Agents {
    pub(super) fn open_payload(
        &mut self,
        opened: Opened,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus("payload-close");
        self.sheet = None;
        self.payload = Some(opened);
        cx.notify();
    }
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
                            .text_type(ladder.secondary)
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
    let kept = opened.read.as_ref().map(|blob| {
        let kept = view.talk().map(|talk| talk.results.get(blob));
        kept.unwrap_or(Kept::Reading)
    });
    let (raw, failed) = match &kept {
        Some(kept) => (kept.words().to_owned(), kept.failed()),
        None => (opened.raw.clone(), opened.failed),
    };
    let parsed = serde_json::from_str::<serde_json::Value>(&raw);
    let readable = match (kept, parsed) {
        (Some(Kept::Reading), _) => {
            let result = design::coming("payload-reading", READING, ladder, theme).inset();
            result
                .said(design::placeholder::ROWS)
                .build()
                .into_any_element()
        }
        (_, Ok(value)) => content(&value, theme, ladder),
        (_, Err(_)) => words(&raw, ladder).into_any_element(),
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
        .aria_label(say!(recorded_payload))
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
                    design::button("payload-close", say!(close), ladder, theme, dismiss_button)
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
                .child(say!(raw_payload)),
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
                    .text_type(ladder.secondary)
                    .child(raw.clone()),
            )
        })
        .child(
            design::button("payload-copy", say!(copy_raw_payload), ladder, theme, copy)
                .result(say!(copied), view.answers.of(&raw, cx))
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
        design::sheet("payload-sheet", say!(recorded_payload), ladder, theme)
            .on_dismiss(dismiss)
            .child(div().min_w_0().p(space::BLOCK).child(body))
            .into_any_element(),
    )
}
