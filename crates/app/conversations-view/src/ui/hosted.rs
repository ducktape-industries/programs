//! The embedder's rows among accepted messages, ahead of the timeline's pending posts.
use conversations_contract::frame::{Piece, Row, Tone};
use view::design::Ladder;
use view::prelude::*;
use view::{Div, FontWeight};

use crate::message::ChatMessage;
use crate::{Conversation, Pane, words};

pub(crate) fn around(
    chat: &Conversation,
    pane: Pane,
    messages: &[ChatMessage],
    at: usize,
    drawn: AnyElement,
    cx: &mut Context<Conversation>,
    (theme, ladder): (&Theme, &Ladder),
) -> AnyElement {
    let Some(message) = messages.get(at) else {
        return drawn;
    };
    if pane != Pane::Timeline {
        return drawn;
    }
    let (above, below) = match message.time {
        Some(time) => {
            let before = at.checked_sub(1).and_then(|i| messages[i].time);
            let next = messages.get(at + 1).and_then(|next| next.time);
            let below = match next {
                Some(_) => Vec::new(),
                None => chat.hosted.between(Some(time), None),
            };
            (chat.hosted.between(before, Some(time)), below)
        }
        None if at == 0 => (chat.hosted.between(None, None), Vec::new()),
        None => return drawn,
    };
    let alone = above.is_empty() && below.is_empty();
    if alone {
        return drawn;
    }
    let above: Vec<AnyElement> = (above.into_iter())
        .map(|row| line(chat, row, cx, theme, ladder))
        .collect();
    let below: Vec<AnyElement> = (below.into_iter())
        .map(|row| line(chat, row, cx, theme, ladder))
        .collect();
    div()
        .w_full()
        .flex()
        .flex_col()
        .children(above)
        .child(drawn)
        .children(below)
        .into_any_element()
}

pub(crate) fn only(
    chat: &Conversation,
    pane: Pane,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let rows = chat.hosted.between(None, None);
    let shows = pane == Pane::Timeline && !rows.is_empty();
    if !shows {
        return None;
    }
    let rows: Vec<AnyElement> = (rows.into_iter())
        .map(|row| line(chat, row, cx, theme, ladder))
        .collect();
    Some(
        div()
            .id("chat-hosted")
            .w_full()
            .flex()
            .flex_col()
            .children(rows)
            .into_any_element(),
    )
}

fn ink(tone: Tone, theme: &Theme) -> Hsla {
    match tone {
        Tone::Plain => theme.foreground,
        Tone::Good => theme.success,
        Tone::Warning => theme.warning,
        Tone::Danger => theme.danger,
        Tone::Quiet => theme.muted,
    }
}

fn name(chat: &Conversation, account: u64) -> String {
    let principal = chat_contract::Principal::Account(account);
    chat.names().member(&principal)
}

pub(crate) fn piece(
    chat: &Conversation,
    id: &str,
    piece: &Piece,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    match piece {
        Piece::Text(text) => div()
            .id(id.to_owned())
            .min_w_0()
            .child(text.clone())
            .into_any_element(),
        Piece::Strong(text) => div()
            .id(id.to_owned())
            .min_w_0()
            .text_color(theme.foreground)
            .font_weight(FontWeight::MEDIUM)
            .child(text.clone())
            .into_any_element(),
        Piece::State { text, tone } => div()
            .px(design::space::XS)
            .border_1()
            .border_color(ink(*tone, theme))
            .text_color(ink(*tone, theme))
            .child(text.clone())
            .into_any_element(),
        Piece::Count { n, label, tone } => div()
            .text_color(ink(*tone, theme))
            .child(format!("{n} {label}"))
            .into_any_element(),
        Piece::Grid(marks) => {
            let marks = marks.iter().enumerate().map(|(index, (named, tone))| {
                div()
                    .id(format!("{id}-mark-{index}"))
                    .size(px(8.))
                    .bg(ink(*tone, theme))
                    .role(Role::Image)
                    .aria_label(named.clone())
            });
            div()
                .flex()
                .items_center()
                .gap(design::space::HAIR)
                .children(marks)
                .into_any_element()
        }
        Piece::Link { text, href } => {
            let text = chat.preview_label(href).unwrap_or(text.as_str()).to_owned();
            design::link(id.to_owned(), text, href.clone(), ladder, theme).into_any_element()
        }
        Piece::Account(account) => div()
            .text_color(theme.foreground)
            .child(name(chat, *account))
            .into_any_element(),
    }
}

fn heard(chat: &Conversation, piece: &Piece) -> String {
    match piece {
        Piece::Text(text) | Piece::Strong(text) | Piece::State { text, .. } => text.clone(),
        Piece::Count { n, label, .. } => format!("{n} {label}"),
        Piece::Grid(marks) => {
            let named = marks.iter().map(|(named, _)| named.as_str());
            named.collect::<Vec<_>>().join(", ")
        }
        Piece::Link { text, href } => chat.preview_label(href).unwrap_or(text.as_str()).to_owned(),
        Piece::Account(account) => name(chat, *account),
    }
}

fn pieces(
    chat: &Conversation,
    id: &str,
    shown: &[Piece],
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    (shown.iter().enumerate())
        .map(|(index, shown)| piece(chat, &format!("{id}-{index}"), shown, theme, ladder))
        .collect()
}

fn line(
    chat: &Conversation,
    row: &Row,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let id = format!("hosted-{}", row.key);
    let unfolded = chat.hosted.unfolded.contains(&row.key);
    let actors: Vec<String> = row.actors.iter().map(|actor| name(chat, *actor)).collect();
    let said = (row.pieces.iter()).map(|piece| heard(chat, piece));
    let said = (actors.iter().cloned()).chain(said).collect::<Vec<_>>();
    let said = said.join(" ");
    let mut head = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(design::space::XS)
        .text_type(ladder.caption)
        .text_color(theme.muted);
    if !row.details.is_empty() {
        let key = row.key.clone();
        let toggle = cx.listener(move |chat, _: &ClickEvent, _, cx| chat.toggle_row(&key, cx));
        head = head.child(
            div()
                .id(format!("{id}-fold"))
                .cursor_pointer()
                .role(Role::Button)
                .aria_label(words::with_state(words::DETAILS, Some(&said)))
                .aria_expanded(unfolded)
                .focusable()
                .p(design::space::XS)
                .m(-design::space::XS)
                .on_click(toggle)
                .consumes_click()
                .child(design::fold_mark(unfolded, ladder.icon_row)),
        );
    }
    if !actors.is_empty() {
        head = head.child(div().text_color(theme.foreground).child(actors.join(", ")));
    }
    head = head
        .children(pieces(chat, &id, &row.pieces, theme, ladder))
        .child(div().child(format!("· {}", design::date(row.time))));
    let mut drawn = div()
        .id(id.clone())
        .px(design::space::LG)
        .py(design::space::XS)
        .flex()
        .flex_col()
        .child(head);
    if let Some(link) = row.link.clone() {
        let when = design::date(row.time);
        let opens = (drawn.cursor_pointer().role(Role::Link))
            .aria_label(words::with_state(&said, Some(&when)))
            .focusable()
            .on_click(move |_: &ClickEvent, _: &mut Window, app: &mut App| {
                app.host().open_link(&link)
            });
        drawn = design::focus_shown(opens, theme, |row| row);
    }
    if !row.details.is_empty() {
        let details = row.details.iter().enumerate();
        let details = details.filter(|_| unfolded).map(|(index, detail)| {
            let detail_id = format!("{id}-detail-{index}");
            div()
                .pl(design::space::MD)
                .flex()
                .flex_wrap()
                .items_center()
                .gap(design::space::XS)
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .children(pieces(chat, &detail_id, detail, theme, ladder))
        });
        let details: Vec<Div> = details.collect();
        let details = unfolded.then(|| {
            div()
                .pt(design::space::XS)
                .flex()
                .flex_col()
                .gap(design::space::XS)
                .children(details)
        });
        drawn = drawn.child(design::unfolded("held", details));
    }
    drawn.into_any_element()
}
