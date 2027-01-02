//! One of the embedder's rows, as both designs draw it in a row of the message list: words its actor says
//! (`Piece::Said`) as a message's words are, with what they link and mention pressed there (`Row::blocks`) and no
//! card under them, the newest in full ink and those before it muted, and any other row as one small line in the
//! words' column, its actors' faces before it. When it was is heard, and stands only on a message. A press on a
//! link in words is heard by what lies under them too, so what a message's row opens lies under its name alone.
use conversations_contract::Block;
use conversations_contract::Principal;
use conversations_contract::frame::{Piece, Row, Tone};
use conversations_contract::message::mention_at;
use view::design::{Ladder, space};
use view::prelude::*;
use view::{Div, FontWeight, Rems, Stateful};

use super::columns::Columns;
use super::message::Whose;
use super::{full, phone};
use crate::find::Found;
use crate::hosted::{key, said};
use crate::in_place::toggles;
use crate::message::blocks_heard;
use crate::{Conversation, Pane, words};

const SMALL_FACE: Rems = design::rem(18.);
const FACES_LAP: Rems = design::rem(-6.);
const MOST_FACES: usize = 4;

pub(super) fn small_faces(chat: &Conversation, who: &[u64], theme: &Theme) -> Div {
    let faces = who.iter().take(MOST_FACES).enumerate().map(|(at, one)| {
        div()
            .flex_none()
            .when(at > 0, |held| held.ml(FACES_LAP))
            .child(design::face(
                chat.faces().by(&Principal::Account(*one)),
                SMALL_FACE,
                theme,
            ))
    });
    div().flex_none().flex().items_center().children(faces)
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
        Some(words) => message(chat, row, words, cx, theme, ladder),
        None => small_line(chat, row, cx, theme, ladder),
    }
}

fn opens(row: &Row, heard: &str, theme: &Theme) -> Option<Stateful<Div>> {
    let link = row.link.clone()?;
    let when = design::date(row.time);
    let opens = div()
        .id(format!("{}-open", key(row)))
        .resource(link.clone())
        .absolute()
        .inset_0()
        .role(Role::Link)
        .aria_label(words::with_state(heard, Some(&when)))
        .focusable()
        .on_click(move |_: &ClickEvent, _: &mut Window, app: &mut App| app.host().open_link(&link));
    Some(design::focus_shown(opens, theme, |row| row))
}

fn blocks_said(chat: &Conversation, row: &Row, words: &str) -> Vec<Block> {
    if row.blocks.is_empty() {
        return vec![Block::paragraph(with_names(chat, words))];
    }
    let said = conversations_contract::citations::normalize(&row.blocks, &[]);
    chat.rooms_shown.blocks(said)
}

fn message(
    chat: &Conversation,
    row: &Row,
    words: &str,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let columns = Columns::of(chat, Pane::Timeline, ladder);
    let id = key(row);
    let blocks = blocks_said(chat, row, words);
    let author = row.actors.first().copied();
    let named = author.map(|author| name(chat, author)).unwrap_or_default();
    let heard = format!("{named}. {}", blocks_heard(&blocks, chat.names()));
    let ink = match chat.hosted.is_newest_said(row) {
        true => theme.foreground,
        false => theme.muted,
    };
    let when = div()
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(design::clock(row.time));
    let head = div()
        .relative()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(space::SM)
        .children(opens(row, &heard, theme).map(design::dense))
        .child(div().font_weight(FontWeight::MEDIUM).child(named.clone()))
        .child(design::on_baseline(
            when,
            ladder.secondary.size,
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
    let by = author.map(Principal::Account);
    let whose = Whose::supplied(&id, by.as_ref(), row.time);
    let drawn = match ladder.touch {
        true => phone::rich::whose_drawn(chat, &id, &blocks, whose, cx, theme, ladder),
        false => {
            let found = Found::default();
            super::message::found_drawn(chat, &id, &blocks, whose, &found, cx, theme)
        }
    };
    let said = (drawn.into_iter())
        .map(|drawn| (drawn.part, drawn.piece))
        .collect();
    let said = full::parts(said, full::between_parts(chat, whose.is_own));
    let told = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(head)
        .child(said.min_w_0().text_color(ink));
    let told_at = match chat.full_width {
        true => full::inset(div(), chat, Pane::Timeline),
        false => (div().px(columns.edge).gap(columns.gap))
            .child(div().w(columns.face).flex_none().children(face)),
    };
    told_at
        .id(id.clone())
        .w_full()
        .pt(space::SM)
        .pb(space::HAIR)
        .flex()
        .items_start()
        .text_type(ladder.body)
        .text_color(theme.foreground)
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
    let columns = Columns::of(chat, Pane::Timeline, ladder);
    let unfolded = chat.is_row_open(&row.key);
    let actors: Vec<String> = row.actors.iter().map(|actor| name(chat, *actor)).collect();
    let said = (row.pieces.iter()).map(|piece| heard(chat, piece));
    let said = (actors.iter().cloned()).chain(said).collect::<Vec<_>>();
    let said = said.join(" ");
    let mut head = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(space::XS)
        .text_type(ladder.secondary)
        .text_color(theme.muted);
    if !row.details.is_empty() {
        let key = row.key.clone();
        let toggle = toggles(move |chat, cx| chat.toggle_row(&key, cx), cx);
        head = head.child(
            div()
                .id(format!("{id}-fold"))
                .role(Role::Button)
                .aria_label(words::with_state(&words::DETAILS, Some(&said)))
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
        head = head
            .child(small_faces(chat, &row.actors, theme))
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
    let told_at = match chat.full_width {
        true => full::inset(div(), chat, Pane::Timeline),
        false => div().pl(columns.words()).pr(columns.edge),
    };
    let mut drawn = told_at
        .id(id.clone())
        .relative()
        .w_full()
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
                .text_type(ladder.secondary)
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
