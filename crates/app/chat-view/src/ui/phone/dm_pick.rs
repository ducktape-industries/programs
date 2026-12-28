//! New message, a page of its own: the search, then every account but the reader's, which a
//! direct message may go to (`Chat::dm_listed`), a page at a time; a row, or the keyboard's
//! return on the first match, opens their room in this page's place.
use view::prelude::*;

use super::parts::quiet;
use crate::room_list::DmChoice;
use crate::ui::Sides;
use crate::ui::dialogs::DM_PICK_FIELD;
use crate::words;
use crate::{Chat, DmPick};
use view::Div;
use view::design::Ladder;

pub(super) fn screen(
    chat: &Chat,
    back: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let Some(pick) = &chat.dm_pick else {
        return div().into_any_element();
    };
    let listed = chat.dm_listed(&pick.query.text());
    let choices = listed.as_deref().unwrap_or_default();
    design::page(
        "chat-dm-pick-page",
        words::NEW_MESSAGE,
        design::Nav::back(chat.pages(cx).depth(), back),
        ladder,
        theme,
    )
    .child(crate::ui::dialogs::first_of(chat, pick, choices, cx))
    .child(field(pick, cx, theme, ladder))
    .child(choices_list(chat, listed.as_deref(), cx, theme, ladder))
    .into_any_element()
}

fn field(pick: &DmPick, cx: &mut Context<Chat>, theme: &Theme, ladder: &Ladder) -> Div {
    let submit = cx.listener(|chat, _: &(), _window, cx| {
        cx.notify();
        chat.open_first_dm(cx)
    });
    let input = Input::new(DM_PICK_FIELD, &pick.query, words::FIND_SOMEONE)
        .placeholder(words::SEARCH_PEOPLE)
        .on_submit(submit);
    div()
        .flex_none()
        .p(design::space::BLOCK)
        .child(design::field(input, ladder, theme).lead("search"))
}

fn choices_list(
    chat: &Chat,
    listed: Option<&[DmChoice]>,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let note = |id: &'static str, text: view::Words| quiet(id, text, theme, ladder);
    if let Some(nobody) = chat.nobody() {
        let first = nobody.before(&words::TO_MESSAGE);
        return quiet("chat-dm-pick-nobody", first, theme, ladder).into_any_element();
    }
    if chat.people.refused().is_some() {
        let refused = crate::ui::dialogs::more_people(chat, Sides::Reached, cx, theme, ladder);
        return div().children(refused).into_any_element();
    }
    let Some(choices) = listed else {
        let loading = words::LOADING_PEOPLE;
        return design::coming("chat-dm-pick-loading", loading, ladder, theme)
            .names(design::Lead::Face, design::placeholder::PAGE)
            .build()
            .into_any_element();
    };
    if choices.is_empty() {
        return note("chat-dm-pick-none", words::NO_ONE_MATCHES).into_any_element();
    }
    div()
        .id("chat-dm-pick-list")
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .children(choices.iter().map(|choice| {
            let wearer = chat.faces().by(&choice.peer);
            choice_row(choice, wearer, cx, theme, ladder)
        }))
        .children(crate::ui::dialogs::more_people(
            chat,
            Sides::Reached,
            cx,
            theme,
            ladder,
        ))
        .into_any_element()
}

fn choice_row(
    choice: &DmChoice,
    wearer: view::faces::Wearer,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let peer = choice.peer.clone();
    let id = format!("chat-dm-pick-{}", crate::names::peer_key(&peer));
    let handle = crate::names::unnamed(&peer);
    let open = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
        cx.notify();
        chat.open_dm(peer.clone(), cx)
    });
    let words_ = design::beside(div())
        .flex()
        .flex_col()
        .child(
            design::one_line(div(), ladder)
                .text_type(ladder.body)
                .child(choice.name.clone()),
        )
        .child(design::row_caption(handle, ladder, theme));
    design::row(id.clone(), ladder, theme)
        .min_h(ladder.row_tall)
        .role(Role::Button)
        .aria_label(choice.name.clone())
        .when(choice.agent, |row| row.aria_description(words::AGENT))
        .focusable()
        .on_click(open)
        .child(design::lead(design::face(wearer, ladder.avatar, theme)))
        .child(words_)
        .when(choice.agent, |row| {
            row.child(design::badge(
                format!("{id}-agent"),
                words::AGENT,
                ladder,
                theme.highlight,
                theme.highlight_soft,
            ))
        })
        .into_any_element()
}
