//! A text file a message carries drawn as a snippet: its name, Copy and Download over its first lines
//! in the code panel, and the rest opened in place with Show all.
use conversations_contract::message::Attachment;
use view::design::Ladder;
use view::prelude::*;

use super::full;
use crate::in_place::{says_it_shows_more, shows_more};
use crate::snippets::{PREVIEW_LINES, lang, preview};
use crate::{Conversation, Pane, words};

pub(crate) fn copy(
    chat: &Conversation,
    id: String,
    code: &str,
    side: view::Rems,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let answer = chat.answers.of(&id, cx);
    let (code, control) = (code.to_owned(), id.clone());
    let click =
        cx.listener(move |chat, _: &ClickEvent, _, cx| chat.copy_code(code.clone(), &control, cx));
    design::icon_button(
        id,
        design::done_icon("copy", words::COPIED_CODE, answer, side, theme),
        words::COPY_CODE,
        ladder,
        theme,
        click,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn view(
    chat: &Conversation,
    pane: Option<Pane>,
    id: String,
    file: &Attachment,
    text: &str,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let key = format!("{id}/snippet");
    let open = chat.opened(&key);
    let lines = text.lines().count();
    let shown = match open {
        true => text.to_owned(),
        false => preview(text),
    };
    let copy = copy(
        chat,
        format!("{id}/copy"),
        text,
        ladder.icon,
        cx,
        theme,
        ladder,
    );
    let save = super::attachment::save(
        chat,
        &id,
        file,
        words::DOWNLOAD.to_owned(),
        cx,
        theme,
        ladder,
    );
    let whole = text.len() as u64 >= file.size;
    let said = match whole {
        true => words::snippet(lines, file.size),
        false => words::snippet_cut(lines, file.size),
    };
    let named = super::attachment::opens(chat, &id, file, &said, cx, theme);
    let named = design::beside(named)
        .flex()
        .flex_col()
        .child(
            design::one_line(div(), ladder)
                .text_type(ladder.body)
                .child(file.name.clone()),
        )
        .child(
            div()
                .id(format!("{id}/status"))
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(said),
        );
    let head = design::wraps(div().flex().gap(design::space::SM), ladder)
        .items_center()
        .child(design::icon("file", ladder.icon).text_color(theme.muted))
        .child(named)
        .child(copy)
        .child(save);
    let lang = lang(&file.name);
    let panel = match (chat.full_width, ladder.touch) {
        (true, _) => markdown::ruled::source(&key, lang, &shown, ladder, theme).into_any_element(),
        (false, true) => markdown::phone::code_box(&key, lang, &shown, ladder, theme),
        (false, false) => markdown::desktop::code(&key, lang, &shown, theme),
    };
    let toggle = (lines > PREVIEW_LINES).then(|| {
        let toggled = key.clone();
        let click = shows_more(pane, move |chat, cx| chat.toggle_opened(&toggled, cx), cx);
        let said = match open {
            true => words::SHOW_LESS.to_owned(),
            false => words::show_all_lines(lines),
        };
        let button = design::button(format!("{id}/toggle"), said, ladder, theme, click)
            .kind(design::Kind::Quiet)
            .small();
        let button = says_it_shows_more(chat, pane, button, open);
        div().flex().child(button)
    });
    div()
        .id(id)
        .w_full()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .p(design::space::SM)
        .border_1()
        .border_color(theme.border)
        .bg(full::in_a_line(chat, theme))
        .child(head)
        .child(panel)
        .children(toggle)
        .into_any_element()
}
