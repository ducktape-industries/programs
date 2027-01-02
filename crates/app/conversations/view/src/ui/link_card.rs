//! What a bare link holds, under its message: a web page as it says of itself (`web_pages`), unfolded
//! until the reader folds it; a `duck://` link where no embed draws it (an older host, a foreign
//! author) as `link.read` read it, a picture fitted, text as a snippet, else its size.
use conversations_contract::{PagePicture, WebPage};
use view::design::{Ladder, LinkCard, LinkShows, space};
use view::picture::in_its_shape;
use view::prelude::*;
use view::{Div, Stateful};

use super::attachment::{FILE_W, PICTURE_H};
use crate::in_place::toggles;
use crate::message::ChatMessage;
use crate::pressed_on::{Holder, opens_the_menu_of};
use crate::previews::LinkShown;
use crate::{Conversation, Pane, words};

pub(crate) fn cards(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let embeds = crate::markup::embeds_links(Some(&message.from), chat.host_draws_embeds);
    let at_the_right = super::full::is_own(chat, message);
    let menu_of = super::message::menu_of(chat, message, pane);
    chat.bare_links(&message.blocks)
        .into_iter()
        .enumerate()
        .filter_map(|(at, link)| {
            let id = format!("chat-message-{}-link-{at}", message.id);
            let card = match chat.web_page(message.seq, link) {
                Some(page) => web_card(chat, id, (link, menu_of), page, cx, theme, ladder),
                None => {
                    let shown = chat.link_shown(link).filter(|_| !embeds)?;
                    card(id, last_part(link), shown, theme, ladder)
                }
            };
            Some(super::full::on_its_side(card, at_the_right).into_any_element())
        })
        .collect()
}

fn web_card(
    chat: &Conversation,
    id: String,
    (link, menu_of): (&str, Option<Holder>),
    page: &WebPage,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let folded = format!("{id}-folded");
    let unfolded = !chat.opened(&folded);
    let toggle = toggles(move |chat, cx| !chat.toggle_opened(&folded, cx), cx);
    let opened = link.to_owned();
    let open = cx.listener(move |chat: &mut Conversation, _: &ClickEvent, _, cx| {
        chat.open_link(opened.clone(), cx)
    });
    let slim = chat.full_width;
    let says_more = page.description.is_some() || page.picture.is_some();
    let drawn = says_more.then(|| {
        let description = page.description.clone().map(|said| {
            div()
                .text_type(match slim {
                    true => ladder.secondary,
                    false => ladder.secondary,
                })
                .text_color(theme.muted)
                .line_clamp(3)
                .child(said)
        });
        div()
            .id(format!("{id}-page"))
            .flex()
            .flex_col()
            .gap(space::SM)
            .children(description)
            .children(
                page.picture
                    .as_ref()
                    .map(|picture| pictured(picture, theme)),
            )
            .into_any_element()
    });
    let card = LinkCard {
        link,
        label: Some(&page.title),
        caption: Some(crate::web_pages::web_host(link)),
        standing: None,
        unfolded,
        shows: LinkShows::Drawn(drawn),
        arriving: false,
        slim,
    };
    let has_its_menu = |shown| opens_the_menu_of(shown, link, menu_of, cx);
    design::link_card_hearing(&id, card, ladder, theme, toggle, open, has_its_menu)
        .max_w(design::widths::DETAIL)
        .bg(theme.background)
}

fn pictured(picture: &PagePicture, theme: &Theme) -> Div {
    let theme = *theme;
    let drawn = blob_img(vec![view::pictures::blob_get_id(&picture.blob)])
        .with_loading(move || div().size_full().bg(theme.surface).into_any_element())
        .with_fallback(move || design::quiet(words::NO_PICTURE, &theme).into_any_element());
    in_its_shape(drawn, size_in_a_card((picture.width, picture.height)))
}

fn size_in_a_card(natural: (u32, u32)) -> (f32, f32) {
    view::picture::fit(natural, (FILE_W.into(), PICTURE_H.into()))
}

fn last_part(link: &str) -> &str {
    let mut parts = link.rsplit('/');
    parts.find(|part| !part.is_empty()).unwrap_or(link)
}

fn card(
    id: String,
    name: &str,
    shown: &LinkShown,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    match shown {
        LinkShown::Picture { image, size } => {
            in_its_shape(img(image.clone()), size_in_a_card(*size))
                .id(id)
                .role(Role::Image)
                .aria_label(name.to_owned())
        }
        LinkShown::Text(text) => div()
            .id(id)
            .max_w(FILE_W)
            .max_h(PICTURE_H)
            .overflow_hidden()
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .child(text.clone()),
        LinkShown::Sized {
            status,
            content_type,
            total,
        } => {
            let said = words::link_sized(*status, content_type.as_deref(), *total);
            div().id(id).child(design::quiet(said, theme))
        }
    }
}
