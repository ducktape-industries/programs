//! Search, a page of its own (Expo `app/(tabs)/chat/search.tsx`, board 55): Back, the field, Clear;
//! the one scope; then the rooms whose names hold it and the messages, newest first, the searched
//! words in medium. A room, or a hit landed on, opens over this page.
use view::prelude::*;
use view::{Div, Stateful};
use view::{FontWeight, HighlightStyle};

use crate::ui::Sides;
use crate::words;
use crate::{Chat, Hits};
use conversations_contract::MsgRow;
use view::design::Ladder;

const CHIP: Pixels = px(32.);

pub(super) fn screen(
    chat: &Chat,
    back: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let asked = !chat.search.query.is_empty();
    div()
        .id("chat-search-page")
        .size_full()
        .flex()
        .flex_col()
        .bg(theme.background)
        .child(title_row(chat, back, cx, theme, ladder))
        .child(scope(theme, ladder))
        .when(asked, |page| page.child(results(chat, cx, theme, ladder)))
        .into_any_element()
}

fn title_row(
    chat: &Chat,
    back: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let submit = cx.listener(|chat, _: &(), _window, cx| {
        cx.notify();
        chat.search_submit(cx)
    });
    let clear = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        chat.search_empty();
        cx.notify();
    });
    let searching = !chat.search.query.is_empty() | !chat.search.draft.is_blank();
    let input = Input::new("search", &chat.search.draft, words::SEARCH_MESSAGES)
        .virtual_keyboard(VirtualKeyboard::Search)
        .input_action(TextInputAction::Search)
        .placeholder(words::SEARCH_MESSAGES)
        .on_submit(submit);
    let field = design::field(input, ladder, theme).lead("search");
    let field = design::drawn_out(field, chat.search.draft.is_blank(), ladder);
    let row = design::TitleRow {
        back: true,
        rises: false,
    };
    design::title_row("chat-search-title", row, ladder, theme)
        .border_b_1()
        .border_color(theme.border)
        .child(design::icon_button(
            "chat-search-back",
            design::icon("arrow-left", ladder.icon),
            says!("Back", "뒤로"),
            ladder,
            theme,
            back,
        ))
        .child(field)
        .children(searching.then(|| {
            design::icon_button(
                "chat-search-clear",
                design::icon("x", ladder.icon),
                says!("Clear", "비우기"),
                ladder,
                theme,
                clear,
            )
        }))
}

fn scope(theme: &Theme, ladder: &Ladder) -> Div {
    div()
        .flex()
        .py(design::space::SM)
        .px(design::space::BLOCK)
        .child(
            div()
                .id("chat-search-scope")
                .h(CHIP)
                .flex()
                .items_center()
                .px(design::space::MD)
                .border_1()
                .border_color(theme.primary)
                .bg(theme.primary)
                .text_type(ladder.secondary)
                .text_color(theme.primary_foreground)
                .child(says!("All rooms", "모든 방")),
        )
}

// What an asked search shows, in one scroll: the rooms whose names hold it, then the messages.
fn results(chat: &Chat, cx: &mut Context<Chat>, theme: &Theme, ladder: &Ladder) -> Div {
    let results = div()
        .id("chat-search-results")
        .size_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .children(rooms(chat, cx, theme, ladder))
        .child(hits(chat, cx, theme, ladder));
    crate::ui::room::searched(chat, results, theme)
}

// The rooms whose names hold the search, under Rooms and how many, a row each that opens it over
// this page; nothing when no room's name does.
fn rooms(chat: &Chat, cx: &mut Context<Chat>, theme: &Theme, ladder: &Ladder) -> Vec<AnyElement> {
    let found = chat.found_rooms();
    if found.is_empty() {
        return Vec::new();
    }
    let head = design::section_head("chat-search-rooms-head", words::ROOMS, ladder, theme)
        .child(found.len().to_string());
    let mut rows = vec![head.into_any_element()];
    for info in found {
        let room = info.channel.id.clone();
        let open = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
            cx.notify();
            chat.open(room.clone(), cx)
        });
        let name = info.channel.name.clone();
        let hash = design::icon("hash", ladder.icon_row).text_color(theme.muted);
        let row = design::row(
            format!("chat-search-room-{}", info.channel.id),
            ladder,
            theme,
        )
        .role(Role::Button)
        .aria_label(name.clone())
        .focusable()
        .on_click(open)
        .child(design::lead(hash))
        .child(
            design::one_line(design::beside(div()), ladder)
                .text_type(ladder.body)
                .text_color(theme.foreground)
                .child(name),
        );
        rows.push(row.into_any_element());
    }
    rows
}

fn searching(theme: &Theme) -> AnyElement {
    div()
        .p(design::space::BLOCK)
        .child(crate::ui::room::searching(theme))
        .into_any_element()
}

/// What an asked search shows: its wait, its failure with the way to try
/// again, or its hits.
fn hits(chat: &Chat, cx: &mut Context<Chat>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    match &chat.search.hits {
        Loadable::Idle | Loadable::Loading(_) => searching(theme),
        Loadable::Reloading(hits, _) if hits.rows.is_empty() => searching(theme),
        Loadable::Failed(refusal) => {
            let retry = cx.listener(|chat, _: &ClickEvent, _window, cx| {
                cx.notify();
                chat.search_now(cx)
            });
            let sentence = design::sentence(refusal);
            design::refused("chat-search", sentence, ladder, theme, retry).into_any_element()
        }
        Loadable::Ready(hits) | Loadable::Reloading(hits, _) => {
            list(chat, hits, cx, theme, ladder).into_any_element()
        }
    }
}

// Messages and how many, newest first; a row per hit; Show more under them while a page follows.
fn list(chat: &Chat, hits: &Hits, cx: &mut Context<Chat>, theme: &Theme, ladder: &Ladder) -> Div {
    let count = says!(
        format!("{} · newest first", hits.rows.len()),
        format!("{} · 최신순", hits.rows.len())
    );
    div()
        .flex()
        .flex_col()
        .child(
            design::section_head(
                "chat-search-head",
                says!("Messages", "메시지"),
                ladder,
                theme,
            )
            .child(count),
        )
        .children(
            hits.rows
                .iter()
                .map(|row| hit(chat, row, cx, theme, ladder)),
        )
        .children(crate::ui::room::more_hits(
            chat,
            Sides::Reached,
            cx,
            theme,
            ladder,
        ))
}

fn hit(
    chat: &Chat,
    row: &MsgRow,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let names = chat.names();
    let author = names.author(&row.author);
    let (id, seq) = (crate::place::of(row), row.seq);
    let key = format!("chat-search-hit-{id}-{seq}");
    let open = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
        cx.notify();
        chat.open_at(id.clone(), seq, cx)
    });
    let room = chat.room_name(&crate::place::of(row));
    let day = design::day(row.time);
    let said = chat.hit_words(row);
    let named = says!(
        format!("{author} in {room}, {day}"),
        format!("{room}, 작성자 {author}, {day}")
    );
    let place = says!(format!(" in {room} · {day}"), format!(" · {room} · {day}"));
    let title = div()
        .flex()
        .items_baseline()
        .map(|title| design::wraps(title, ladder))
        .min_w(px(0.))
        .text_type(ladder.body)
        .child(
            div()
                .when(!ladder.narrow, Styled::flex_none)
                .child(author.clone()),
        )
        .child(
            design::one_line(div(), ladder)
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(place),
        );
    let words = div()
        .truncate()
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(marked(&said, &chat.search.query, theme));
    let face = design::face(chat.faces().by(&row.author), ladder.avatar, theme);
    design::row(key, ladder, theme)
        .min_h(ladder.row_tall)
        .role(Role::Button)
        .aria_label(named)
        .aria_description(said)
        .focusable()
        .on_click(open)
        .child(design::lead(face))
        .child(
            design::beside(div())
                .flex()
                .flex_col()
                .child(title)
                .child(words),
        )
        .into_any_element()
}

fn marked(body: &str, query: &str, theme: &Theme) -> StyledText {
    let words: Vec<&str> = match query.trim_start().starts_with('#') {
        true => Vec::new(),
        false => query.split_whitespace().collect(),
    };
    let style = HighlightStyle {
        font_weight: Some(FontWeight::MEDIUM),
        color: Some(theme.foreground),
        ..Default::default()
    };
    let mut highlights = Vec::new();
    let mut at = 0;
    while at < body.len() {
        let found = words.iter().find_map(|word| {
            let end = at + word.len();
            body.get(at..end)
                .filter(|part| part.eq_ignore_ascii_case(word))
                .map(|_| end)
        });
        match found {
            Some(end) => {
                highlights.push((at..end, style));
                at = end;
            }
            None => at += body[at..].chars().next().map_or(1, char::len_utf8),
        }
    }
    StyledText::new(body.to_owned()).with_highlights(highlights)
}
