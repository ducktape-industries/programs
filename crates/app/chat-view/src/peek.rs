//! A press on a link in a message previews it, as the program the link names answers for it; only
//! Open in the preview leaves the room. The secondary modifier still opens a pane at once.
use program::preview::{Preview, PreviewBody};
use serde_json::json;
use view::Task;
use view::design::Ladder;
use view::methods::{Call, NamedQuery, Pressed};
use view::prelude::*;
use view::{Anchor, AnchoredPositionMode, Div, Edges, FontWeight, Point, Stateful};

use crate::program_schema::Schemas;
use crate::{Chat, Pane, words};

#[derive(Default)]
pub(crate) struct Peek {
    open: Option<Peeking>,
    schemas: Schemas,
}

struct Peeking {
    link: String,
    at: (f32, f32),
    shown: Shown,
    reading: Option<Task<()>>,
}

/// What an open preview shows.
enum Shown {
    /// The program the link names has been asked.
    Reading,
    /// Its answer, or what the view knows of the link without one.
    Preview(Preview),
}

impl Chat {
    pub(crate) fn press_link(&mut self, link: String, cx: &mut Context<Self>) {
        let names_an_account = link.parse::<u64>().is_ok();
        if names_an_account {
            return self.open_link(link, cx);
        }
        self.create = None;
        let pressing = cx.host().press_link(&link);
        cx.land(pressing, move |chat, pressed, cx| match pressed {
            Ok(Pressed::Opened) => {}
            Ok(Pressed::Preview { at }) => chat.peek(link, at, cx),
            Err(refusal) => cx.log_refused("the link press", &refusal),
        })
        .detach();
    }

    pub(crate) fn close_peek(&mut self) -> bool {
        self.peek.open.take().is_some()
    }

    fn peek(&mut self, link: String, at: Option<(f32, f32)>, cx: &mut Context<Self>) {
        let at = at.unwrap_or_else(|| self.key_spot(Pane::Timeline));
        let known = self.known_preview(&link);
        let Ok(parsed) = ducklink::Link::parse(&link) else {
            self.peek.open = Some(Peeking {
                link,
                at,
                shown: Shown::Preview(known),
                reading: None,
            });
            return cx.notify();
        };
        let host = cx.host();
        let schemas = self.peek.schemas.clone();
        let lines = (self.screenful() / 3).max(1) as u64;
        let asked = link.clone();
        let reading = cx.land(
            async move { Ok(read(host, parsed, schemas, lines).await) },
            move |chat, answered, cx| {
                let Some(peeking) = chat.peek.open.as_mut() else {
                    return;
                };
                if peeking.link != asked {
                    return;
                }
                peeking.reading = None;
                peeking.shown = Shown::Preview(answered.ok().flatten().unwrap_or(known));
                cx.notify();
            },
        );
        self.peek.open = Some(Peeking {
            link,
            at,
            shown: Shown::Reading,
            reading: Some(reading),
        });
        cx.notify();
    }

    fn known_preview(&self, link: &str) -> Preview {
        let label = self.preview_labels().remove(link);
        match ducklink::Link::parse(link) {
            Ok(parsed) => Preview {
                title: label.unwrap_or_else(|| parsed.tail.join("/")),
                caption: parsed.program,
                body: PreviewBody::Nothing,
            },
            Err(_) => Preview {
                title: web_host(link).to_owned(),
                caption: link.to_owned(),
                body: PreviewBody::Nothing,
            },
        }
    }

    fn open_peeked(&mut self, in_pane: bool, cx: &mut Context<Self>) {
        let Some(peeking) = self.peek.open.take() else {
            return;
        };
        match in_pane {
            true => self.open_in_pane(peeking.link, cx),
            false => self.open_link(peeking.link, cx),
        }
    }

    fn copy_peeked(&mut self, cx: &mut Context<Self>) {
        if let Some(peeking) = self.peek.open.take() {
            self.copy_text(peeking.link, "link", cx);
        }
    }

    fn peeked_page_height(&self) -> f32 {
        let pane = self.layout.pane.as_ref().map(|pane| pane.height);
        pane.unwrap_or(self.layout.viewport.1) / 3.
    }
}

fn web_host(link: &str) -> &str {
    let address = link
        .strip_prefix("https://")
        .or_else(|| link.strip_prefix("http://"));
    address
        .and_then(|rest| rest.split('/').next())
        .unwrap_or(link)
}

async fn read(
    host: view::Host,
    link: ducklink::Link,
    schemas: Schemas,
    lines: u64,
) -> Option<Preview> {
    let interface = crate::program_schema::read(&host, &link.program, &schemas)
        .await
        .ok()?;
    let query = json!({"link_preview": {"path": link.tail, "lines": lines}});
    let body = interface.encode_query(&query).ok()?;
    let asked = Call {
        target: link.program.clone(),
        body,
    };
    let bytes = host.ask::<NamedQuery>(asked).await.ok()?;
    let reply = interface.decode_reply(&bytes).ok()?;
    let preview = reply.get("link_preview")?.clone();
    serde_json::from_value::<Option<Preview>>(preview)
        .ok()
        .flatten()
}

pub(crate) fn over(
    chat: &Chat,
    screen: AnyElement,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let Some(peeking) = chat.peek.open.as_ref() else {
        return screen;
    };
    let (x, y) = peeking.at;
    let card = card(chat, peeking, false, cx, theme, ladder)
        .w(design::widths::DETAIL)
        .border_1()
        .border_color(theme.border)
        .bg(theme.background)
        .shadow_lg()
        .occlude();
    let popover = anchored()
        .position(Point { x: px(x), y: px(y) })
        .position_mode(AnchoredPositionMode::Window)
        .snap_to_window_with_margin(Edges::all(design::space::SM))
        .anchor(Anchor::TopLeft)
        .child(card);
    modal_overlay(
        "chat-peek-overlay",
        words::LINK_PREVIEW,
        screen,
        Some(popover),
    )
    .on_dismiss(close(cx))
    .into_any_element()
}

pub(crate) fn sheet(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let peeking = chat.peek.open.as_ref()?;
    let card = card(chat, peeking, true, cx, theme, ladder);
    let sheet = design::sheet("chat-peek-sheet", words::LINK_PREVIEW, ladder, theme)
        .on_dismiss(close(cx))
        .child(div().pb(design::space::XL).child(card));
    Some(sheet.into_any_element())
}

fn close(cx: &mut Context<Chat>) -> impl Fn(&(), &mut Window, &mut App) + 'static {
    cx.listener(|chat, _: &(), _, cx| {
        chat.close_peek();
        cx.notify();
    })
}

fn card(
    chat: &Chat,
    peeking: &Peeking,
    touch: bool,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let (title, caption) = match &peeking.shown {
        Shown::Reading => (peeking.link.clone(), words::PREVIEW_READING.to_owned()),
        Shown::Preview(preview) => (preview.title.clone(), preview.caption.clone()),
    };
    let opens = cx.listener(|chat, _: &ClickEvent, _, cx| {
        chat.open_peeked(false, cx);
        cx.notify();
    });
    let head = div()
        .id("chat-peek-head")
        .role(view::Role::Link)
        .aria_label(title.clone())
        .focusable()
        .consumes_keys(["enter", "space"])
        .cursor_pointer()
        .flex()
        .flex_col()
        .min_w_0()
        .px(design::space::BLOCK)
        .py(design::space::SM)
        .child(div().font_weight(FontWeight::MEDIUM).child(title))
        .child(
            div()
                .text_size(design::text::CAPTION)
                .text_color(theme.muted)
                .child(caption),
        )
        .on_click(opens)
        .consumes_click();
    let body = match &peeking.shown {
        Shown::Preview(preview) => shown_body(chat, peeking, &preview.body, touch, theme, ladder),
        Shown::Reading => None,
    };
    div()
        .id("chat-peek")
        .flex()
        .flex_col()
        .child(head)
        .children(body)
        .child(verbs(touch, cx, theme, ladder))
}

fn shown_body(
    chat: &Chat,
    peeking: &Peeking,
    body: &PreviewBody,
    touch: bool,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let framed = |inner: AnyElement| {
        div()
            .px(design::space::BLOCK)
            .py(design::space::XS)
            .border_t_1()
            .border_b_1()
            .border_color(theme.border)
            .bg(theme.surface)
            .child(inner)
            .into_any_element()
    };
    match body {
        PreviewBody::Nothing => None,
        PreviewBody::Words(said) => Some(framed(div().child(said.clone()).into_any_element())),
        PreviewBody::Lines { lines, .. } => {
            let text = lines.join("\n");
            let code = match touch {
                true => markdown::phone::code_box("chat-peek-lines", "", &text, ladder, theme),
                false => markdown::desktop::code("chat-peek-lines", "", &text, theme),
            };
            Some(framed(code))
        }
        PreviewBody::Page => Some(
            div()
                .w_full()
                .h(px(chat.peeked_page_height()))
                .overflow_hidden()
                .border_t_1()
                .border_color(theme.border)
                .child(
                    artifact("chat-peek-page", peeking.link.clone())
                        .open()
                        .w_full(),
                )
                .into_any_element(),
        ),
    }
}

fn verbs(touch: bool, cx: &mut Context<Chat>, theme: &Theme, ladder: &Ladder) -> Div {
    let open = cx.listener(|chat, _: &ClickEvent, _, cx| {
        chat.open_peeked(false, cx);
        cx.notify();
    });
    let pane = cx.listener(|chat, _: &ClickEvent, _, cx| {
        chat.open_peeked(true, cx);
        cx.notify();
    });
    let copy = cx.listener(|chat, _: &ClickEvent, _, cx| {
        chat.copy_peeked(cx);
        cx.notify();
    });
    let open = design::button("chat-peek-open", words::OPEN, ladder, theme, open)
        .kind(design::Kind::Primary);
    let pane = (!touch).then(|| {
        design::button(
            "chat-peek-pane",
            words::OPEN_IN_NEW_PANE,
            ladder,
            theme,
            pane,
        )
        .kind(design::Kind::Quiet)
    });
    let copy = design::icon_button(
        "chat-peek-copy",
        design::icon("link", ladder.icon),
        words::COPY_LINK,
        ladder,
        theme,
        copy,
    );
    div()
        .flex()
        .items_center()
        .gap(design::space::XS)
        .px(design::space::BLOCK)
        .py(design::space::XS)
        .when(touch, |verbs| verbs.flex_col().items_stretch())
        .child(open)
        .children(pane)
        .child(copy)
}
