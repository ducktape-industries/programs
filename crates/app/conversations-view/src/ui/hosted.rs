//! One of the embedder's rows, as both designs draw it in a row of the message list: words its actor says
//! (`Piece::Said`) as a message, the newest in full ink and those before it muted, and any other row as one small
//! line in the words' column, its actors' faces before it. When it was is heard, and stands only on a message.
use chat_contract::Principal;
use conversations_contract::frame::{Piece, Row, Tone};
use conversations_contract::message::mention_at;
use view::design::{Ladder, space};
use view::prelude::*;
use view::{Div, FontWeight};

use super::bursts::small_faces;
use super::columns::Columns;
use crate::hosted::{key, said};
use crate::in_place::toggles;
use crate::{Conversation, words};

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
    chat.names().member(&Principal::Account(account))
}

fn with_names(chat: &Conversation, words: &str) -> String {
    let letters: Vec<char> = words.chars().collect();
    let mut said = String::with_capacity(words.len());
    let mut at = 0;
    while let Some(letter) = letters.get(at) {
        match mention_at(&letters, at) {
            Some((who, letters_long)) => {
                said.push_str(&chat.names().mention(&who));
                at += letters_long;
            }
            None => {
                said.push(*letter);
                at += 1;
            }
        }
    }
    said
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
        Piece::Said(words) => div()
            .id(id.to_owned())
            .min_w_0()
            .child(with_names(chat, words))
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
        Piece::Said(words) => with_names(chat, words),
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

pub(crate) fn line(
    chat: &Conversation,
    row: &Row,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    match said(row) {
        Some(words) => message(chat, row, &with_names(chat, words), theme, ladder),
        None => small_line(chat, row, cx, theme, ladder),
    }
}

fn opens(row: &Row, heard: &str, theme: &Theme) -> Option<AnyElement> {
    let link = row.link.clone()?;
    let when = design::date(row.time);
    let opens = div()
        .id(format!("{}-open", key(row)))
        .resource(link.clone())
        .absolute()
        .inset_0()
        .cursor_pointer()
        .role(Role::Link)
        .aria_label(words::with_state(heard, Some(&when)))
        .focusable()
        .on_click(move |_: &ClickEvent, _: &mut Window, app: &mut App| app.host().open_link(&link));
    Some(design::focus_shown(opens, theme, |row| row).into_any_element())
}

fn message(
    chat: &Conversation,
    row: &Row,
    text: &str,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let columns = Columns::of(chat, ladder);
    let author = row.actors.first().copied();
    let named = author.map(|author| name(chat, author)).unwrap_or_default();
    let ink = match chat.hosted.is_newest_said(row) {
        true => theme.foreground,
        false => theme.muted,
    };
    let when = div()
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .child(design::clock(row.time));
    let head = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(space::SM)
        .child(div().font_weight(FontWeight::MEDIUM).child(named.clone()))
        .child(design::on_baseline(
            when,
            ladder.caption.size,
            ladder.body.size,
        ));
    let head = (chat.accounts).once_named(head, author.map(|_| named.as_str()));
    let face = author.filter(|_| !chat.full_width).map(|author| {
        let face = match ladder.touch {
            true => ladder.avatar,
            false => super::message::corners(),
        };
        design::face(chat.faces().by(&Principal::Account(author)), face, theme)
    });
    let told = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(head)
        .child(div().min_w_0().text_color(ink).child(text.to_owned()));
    let heard = format!("{named}. {text}");
    div()
        .id(key(row))
        .relative()
        .w_full()
        .px(columns.edge)
        .pt(space::SM)
        .pb(space::HAIR)
        .flex()
        .items_start()
        .gap(columns.gap)
        .text_type(ladder.body)
        .text_color(theme.foreground)
        .children(opens(row, &heard, theme))
        .child(div().w(columns.face).flex_none().children(face))
        .child(told)
        .into_any_element()
}

fn small_line(
    chat: &Conversation,
    row: &Row,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let id = key(row);
    let columns = Columns::of(chat, ladder);
    let unfolded = chat.hosted.unfolded.contains(&row.key);
    let actors: Vec<String> = row.actors.iter().map(|actor| name(chat, *actor)).collect();
    let said = (row.pieces.iter()).map(|piece| heard(chat, piece));
    let said = (actors.iter().cloned()).chain(said).collect::<Vec<_>>();
    let said = said.join(" ");
    let mut head = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(space::XS)
        .text_type(ladder.caption)
        .text_color(theme.muted);
    if !row.details.is_empty() {
        let key = row.key.clone();
        let toggle = toggles(move |chat, cx| chat.toggle_row(&key, cx), cx);
        head = head.child(
            div()
                .id(format!("{id}-fold"))
                .cursor_pointer()
                .role(Role::Button)
                .aria_label(words::with_state(words::DETAILS, Some(&said)))
                .aria_expanded(unfolded)
                .focusable()
                .p(space::XS)
                .m(-space::XS)
                .on_click(toggle)
                .consumes_click()
                .child(design::fold_mark(unfolded, ladder.icon_row)),
        );
    }
    if !actors.is_empty() {
        let who: Vec<Principal> = row.actors.iter().copied().map(Principal::Account).collect();
        head = head
            .child(small_faces(chat, &who, theme))
            .child(div().text_color(theme.foreground).child(actors.join(", ")));
    }
    head = head.children(pieces(chat, &id, &row.pieces, theme, ladder));
    let told = row.pieces.iter().filter_map(|piece| match piece {
        Piece::Account(account) => Some(name(chat, *account)),
        _ => None,
    });
    let told: Vec<String> = told.collect();
    let says = actors.iter().chain(&told).map(String::as_str);
    let head = chat.accounts.once_named(head, says);
    let mut drawn = div()
        .id(id.clone())
        .relative()
        .w_full()
        .pl(columns.words())
        .pr(columns.edge)
        .py(space::XS)
        .flex()
        .flex_col()
        .children(opens(row, &said, theme))
        .child(head);
    if !row.details.is_empty() {
        let details = row.details.iter().enumerate();
        let details = details.filter(|_| unfolded).map(|(index, detail)| {
            let detail_id = format!("{id}-detail-{index}");
            div()
                .pl(space::MD)
                .flex()
                .flex_wrap()
                .items_center()
                .gap(space::XS)
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .children(pieces(chat, &detail_id, detail, theme, ladder))
        });
        let details: Vec<Div> = details.collect();
        let details = unfolded.then(|| {
            div()
                .pt(space::XS)
                .flex()
                .flex_col()
                .gap(space::XS)
                .children(details)
        });
        drawn = drawn.child(design::unfolded("held", details));
    }
    drawn.into_any_element()
}
