//! A link a view opens, under its block: a card whose chevron unfolds it in place into the frame
//! that view draws, a third of the pane tall, and folds it again, and whose open button opens it
//! in a pane.
use view::design::Ladder;
use view::prelude::*;

use crate::{Conversation, words};

pub(crate) fn view(
    chat: &Conversation,
    id: String,
    link: String,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let open = chat.opened(&id);
    let (glyph, said) = match open {
        true => ("chevron-down", words::FOLD_LINK),
        false => ("chevron-right", words::UNFOLD_LINK),
    };
    let toggled = id.clone();
    let unfold = design::icon_button(
        format!("{id}-unfold"),
        design::icon(glyph, ladder.icon),
        said,
        ladder,
        theme,
        cx.listener(move |chat: &mut Conversation, _: &ClickEvent, _, cx| {
            chat.toggle_opened(&toggled, cx)
        }),
    );
    let paned = link.clone();
    let pane = design::icon_button(
        format!("{id}-open"),
        design::icon("maximize-2", ladder.icon),
        words::OPEN_SEPARATELY,
        ladder,
        theme,
        cx.listener(move |chat: &mut Conversation, _: &ClickEvent, _, cx| {
            chat.open_in_pane(paned.clone(), cx)
        }),
    );
    let title = match chat.preview_label(&link) {
        Some(label) => label.to_owned(),
        None => last_name(&link).to_owned(),
    };
    let words = design::row_words(design::row_title(title, ladder, theme))
        .child(design::row_caption(link.clone(), ladder, theme));
    let head = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .p(design::space::XS)
        .child(unfold)
        .child(words)
        .child(pane);
    let frame = open.then(|| {
        div()
            .w_full()
            .h(px(chat.embed_cap()))
            .flex()
            .flex_col()
            .child(embed(id.clone(), link).flex_1().min_h_0().w_full())
    });
    div()
        .id(format!("{id}-card"))
        .w_full()
        .flex()
        .flex_col()
        .border_1()
        .border_color(theme.border)
        .child(head)
        .children(frame)
        .into_any_element()
}

fn last_name(link: &str) -> &str {
    let trimmed = link.trim_end_matches('/');
    trimmed.rsplit('/').next().unwrap_or(trimmed)
}
