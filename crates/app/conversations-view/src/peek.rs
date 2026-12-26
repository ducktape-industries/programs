//! A press on a link in a message previews it: a message of this chain's chat as chat draws it, any
//! other link as the program it names answers for it; only Open in the preview leaves the room.
//! The secondary modifier still opens a pane at once.

use fence_view::Key;
use futures::future::OptionFuture;
use program::preview::{Preview, PreviewBody};
use view::Task;
use view::design::{Ladder, Said as Tells, Told};
use view::methods::Pressed;
use view::prelude::*;
use view::{Anchor, AnchoredPositionMode, Div, Edges, FontWeight, Point, Stateful};

use crate::fences::{code_keys, message_key};
use crate::{Conversation, links, words};

#[derive(Default)]
pub(crate) struct Peek {
    // the newest press, until the app says whether it opened the link or it is previewed here
    pressed: Option<Task<()>>,
    open: Option<Peeking>,
    told: Told,
}

struct Peeking {
    link: String,
    at: Option<(f32, f32)>,
    shown: Shown,
    reading: Option<Task<()>>,
}

/// What an open preview shows.
enum Shown {
    /// The program the link names has been asked.
    Reading,
    /// Its answer, or what the view knows of the link without one.
    Preview(Preview),
    /// A message of this chain's chat: the answer's title and caption over the message's blocks.
    Message { preview: Preview, said: Said },
}

struct Said {
    message_id: String,
    blocks: Vec<conversations_contract::Block>,
}

impl Conversation {
    pub(crate) fn press_link(&mut self, link: String, cx: &mut Context<Self>) {
        let names_an_account = link.parse::<u64>().is_ok();
        if names_an_account {
            return self.open_link(link, cx);
        }
        let pressing = cx.host().press_link(&link);
        self.peek.pressed = Some(cx.land(pressing, move |chat, pressed, cx| match pressed {
            Ok(Pressed::Opened) => {}
            Ok(Pressed::Preview { at }) => chat.peek(link, at, cx),
            Err(refusal) => cx.log_refused("the link press", &refusal),
        }));
    }

    #[cfg(test)]
    pub(crate) fn peeked(&self) -> Option<&str> {
        self.peek.open.as_ref().map(|peeking| peeking.link.as_str())
    }

    pub(crate) fn close_peek(&mut self) -> bool {
        self.peek.open.take().is_some()
    }

    fn peek(&mut self, link: String, at: Option<(f32, f32)>, cx: &mut Context<Self>) {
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
        let lines = (crate::room::screenful(cx) / 3).max(1) as u64;
        let message = self.peeked_message(&link);
        let message_host = cx.host();
        let asked = link.clone();
        let reading = cx.land(
            async move {
                let said: OptionFuture<_> = message
                    .map(|source| read_message(message_host, source))
                    .into();
                let preview = view::preview::read(&host, &parsed, lines);
                let (preview, said) = futures::join!(preview, said);
                Ok((preview, said.flatten()))
            },
            move |chat, answered, cx| {
                let Some(peeking) = chat.peek.open.as_mut() else {
                    return;
                };
                if peeking.link != asked {
                    return;
                }
                peeking.reading = None;
                let (preview, said) = answered.unwrap_or_default();
                let preview = preview.unwrap_or(known);
                peeking.shown = match said {
                    Some(said) => Shown::Message { preview, said },
                    None => Shown::Preview(preview),
                };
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

    fn peeked_message(&self, link: &str) -> Option<(String, u64)> {
        let (room, seq) = links::link_target(&self.session.chain_id, &self.stored, link)?;
        let names_a_message = seq != 0;
        let drawn_unsealed = !self.sealed(&room);
        (names_a_message && drawn_unsealed).then_some((room, seq))
    }

    fn known_preview(&self, link: &str) -> Preview {
        let label = self.preview_label(link).map(str::to_owned);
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
}

pub(crate) fn embed_cap(size: Size<Pixels>) -> Pixels {
    size.height / 3.
}

const LOW: Pixels = px(430.);

fn card_cap(size: Size<Pixels>) -> Pixels {
    match size.height < LOW {
        true => size.height * 0.8,
        false => embed_cap(size),
    }
}

pub(crate) fn web_host(link: &str) -> &str {
    let address = link
        .strip_prefix("https://")
        .or_else(|| link.strip_prefix("http://"));
    let Some(address) = address else {
        return link;
    };
    let mut parts = address
        .trim_start_matches(['/', '\\'])
        .split(['/', '\\', '?', '#']);
    let authority = parts.next().unwrap_or_default();
    authority.rsplit('@').next().unwrap_or_default()
}

async fn read_message(host: view::Host, source: (String, u64)) -> Option<Said> {
    let quoted = host
        .query(conversations_contract::ask::Quotes {
            sources: vec![(crate::place::resource(&source.0), source.1)],
            page: chat_contract::PageRequest::first(1),
        })
        .await
        .ok()?;
    let (_, row) = quoted.items.into_iter().next()?;
    let row = row?;
    let said = Said {
        message_id: row.message_id,
        blocks: row.blocks,
    };
    (!said.blocks.is_empty()).then_some(said)
}

pub(crate) fn over(
    chat: &Conversation,
    screen: AnyElement,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let popover = chat.peek.open.as_ref().map(|peeking| {
        let ((x, y), placed) = match peeking.at {
            Some(at) => (at, AnchoredPositionMode::Window),
            None => (crate::state::key_spot(cx), AnchoredPositionMode::Local),
        };
        let card = card(chat, peeking, false, cx, theme, ladder)
            .w(design::widths::DETAIL)
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            .shadow_lg()
            .occlude();
        anchored()
            .position(Point { x: px(x), y: px(y) })
            .position_mode(placed)
            .snap_to_window_with_margin(Edges::all(design::space::SM))
            .anchor(Anchor::TopLeft)
            .child(fitted(card, |size, style| {
                let margins = px(2. * design::spacing::SM as f32);
                style.max_h(card_cap(size)).max_w(size.width - margins)
            }))
    });
    modal_overlay("chat-peek-overlay", words::LINK_PREVIEW, screen, popover)
        .fit_base(chat.fits_frame())
        .on_dismiss(close(cx))
        .into_any_element()
}

pub(crate) fn sheet(
    chat: &Conversation,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let peeking = chat.peek.open.as_ref()?;
    let card = card(chat, peeking, true, cx, theme, ladder);
    let sheet = design::sheet("chat-peek-sheet", words::LINK_PREVIEW, ladder, theme)
        .on_dismiss(close(cx))
        .child(
            div()
                .pb(design::space::XL)
                .child(fitted(card, |size, style| style.max_h(card_cap(size)))),
        );
    Some(sheet.into_any_element())
}

fn close(cx: &mut Context<Conversation>) -> impl Fn(&(), &mut Window, &mut App) + 'static {
    cx.listener(|chat, _: &(), _, cx| {
        chat.close_peek();
        cx.notify();
    })
}

fn card(
    chat: &Conversation,
    peeking: &Peeking,
    touch: bool,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let reading = matches!(peeking.shown, Shown::Reading);
    let (title, caption) = match &peeking.shown {
        Shown::Reading => (peeking.link.clone(), words::PREVIEW_READING.to_owned()),
        Shown::Preview(preview) | Shown::Message { preview, .. } => {
            (preview.title.clone(), preview.caption.clone())
        }
    };
    let opens = cx.listener(|chat, _: &ClickEvent, _, cx| {
        chat.open_peeked(false, cx);
        cx.notify();
    });
    let heard = words::with_state(&title, Some(&caption));
    let told = (!reading).then(|| Tells::polite(heard.clone()));
    let head = div()
        .id("chat-peek-head")
        .role(view::Role::Link)
        .aria_label(heard)
        .flex_none()
        .focusable()
        .consumes_keys(["enter", "space"])
        .cursor_pointer()
        .flex()
        .flex_col()
        .min_w_0()
        .px(design::space::BLOCK)
        .py(design::space::SM)
        .child(div().font_weight(FontWeight::MEDIUM).child(title))
        .child({
            let line = div()
                .id("caption")
                .text_size(design::text::CAPTION)
                .text_color(theme.muted)
                .child(caption);
            match reading {
                true => design::spinner_after(line, theme),
                false => line,
            }
        })
        .on_click(opens)
        .consumes_click();
    let body = match &peeking.shown {
        Shown::Preview(preview) => shown_body(chat, peeking, &preview.body, touch, theme, ladder),
        Shown::Message { said, .. } => Some(said_body(
            (&peeking.link, said),
            chat,
            touch,
            cx,
            theme,
            ladder,
        )),
        Shown::Reading => None,
    };
    let body = body.map(|body| div().min_h_0().overflow_hidden().child(body));
    div()
        .id("chat-peek")
        .relative()
        .flex()
        .flex_col()
        .overflow_y_scroll()
        .child(head)
        .children(body)
        .child(verbs(touch, cx, theme, ladder))
        .child(chat.peek.told.tells("chat-peek-told", told, cx))
}

fn shown_body(
    chat: &Conversation,
    peeking: &Peeking,
    body: &PreviewBody,
    touch: bool,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    match body {
        PreviewBody::Nothing | PreviewBody::Op { .. } | PreviewBody::Other => None,
        PreviewBody::Words(said) => {
            Some(framed(div().child(said.clone()).into_any_element(), theme))
        }
        PreviewBody::Lines { lines, .. } => {
            let text = lines.join("\n");
            let code = match touch {
                true => markdown::phone::code_box("chat-peek-lines", "", &text, ladder, theme),
                false => markdown::desktop::code("chat-peek-lines", "", &text, theme),
            };
            Some(framed(code, theme))
        }
        PreviewBody::Page if !chat.host_draws_embeds => None,
        PreviewBody::Page => {
            let page = div()
                .id("chat-peek-page-frame")
                .w_full()
                .flex()
                .flex_col()
                .overflow_hidden()
                .border_t_1()
                .border_color(theme.border)
                .child(
                    embed("chat-peek-page", peeking.link.clone())
                        .flex_1()
                        .min_h_0()
                        .w_full(),
                );
            Some(fitted(page, |size, style| style.h(embed_cap(size))).into_any_element())
        }
    }
}

fn said_body(
    (link, said): (&str, &Said),
    chat: &Conversation,
    touch: bool,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let names = chat.names();
    let document = conversations_contract::document::read(
        &said.blocks,
        names,
        conversations_contract::document::Mentions::NameOnly,
    );
    let on_link = markdown::OnLink::new(cx.listener(|chat, link: &String, _, cx| {
        chat.press_link(link.clone(), cx);
    }));
    let mut blocks = code_keys(&message_key(&said.message_id), &said.blocks).into_iter();
    let mut fence = |drawn: &str, lang: &str, text: &str| {
        let (block, place) = (blocks.next()?, format!("chat-peek-{link}-{drawn}"));
        let (block, place) = (&*block, &*place);
        Some((chat.fences).read(Key { block, place }, lang, text, ladder, theme, cx))
    };
    let drawn = document.iter().enumerate().map(|(at, block)| {
        let key = format!("chat-peek-said-{at}");
        match touch {
            true => markdown::phone::block(&key, block, &on_link, &mut fence, ladder, theme),
            false => markdown::desktop::block(&key, block, theme, &on_link, &mut fence),
        }
    });
    let blocks = div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .children(drawn);
    framed(blocks.into_any_element(), theme)
}

fn framed(inner: AnyElement, theme: &Theme) -> AnyElement {
    div()
        .px(design::space::BLOCK)
        .py(design::space::XS)
        .border_t_1()
        .border_b_1()
        .border_color(theme.border)
        .bg(theme.surface)
        .child(inner)
        .into_any_element()
}

fn verbs(touch: bool, cx: &mut Context<Conversation>, theme: &Theme, ladder: &Ladder) -> Div {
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
            words::OPEN_SEPARATELY,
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
        .flex_none()
        .flex()
        .items_center()
        .gap(design::space::XS)
        .px(design::space::BLOCK)
        .py(design::space::XS)
        .map(|verbs| match touch {
            true => verbs.flex_col().items_stretch(),
            false => verbs.flex_wrap(),
        })
        .child(open)
        .children(pane)
        .child(copy)
}
