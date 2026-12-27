//! What a bare link holds, under its message: a web page as it says of itself (`web_pages`), unfolded
//! until the reader folds it; a `duck://` link where no embed draws it (an older host, a foreign
//! author) as `link.read` read it, a picture fitted, text as a snippet, else its size.
use conversations_contract::{PagePicture, WebPage};
use view::design::{Ladder, LinkCard, LinkShows, space};
use view::prelude::*;
use view::{Div, Img, Stateful};

use super::attachment::{FILE_W, PICTURE_H};
use crate::in_place::toggles;
use crate::message::ChatMessage;
use crate::previews::LinkShown;
use crate::{Conversation, words};

pub(crate) fn cards(
    chat: &Conversation,
    message: &ChatMessage,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let embeds = crate::markup::embeds_links(Some(&message.from), chat.host_draws_embeds);
    chat.bare_links(&message.blocks)
        .into_iter()
        .enumerate()
        .filter_map(|(at, link)| {
            let id = format!("chat-message-{}-link-{at}", message.id);
            if let Some(page) = chat.web_page(message.seq, link) {
                let is_own = super::full::is_own(chat, message);
                let at_the_right = is_own && super::full::own_at_the_right(ladder);
                let card = web_card(chat, id, link, page, cx, theme, ladder);
                return Some(card.when(at_the_right, Styled::ml_auto).into_any_element());
            }
            let shown = chat.link_shown(link).filter(|_| !embeds)?;
            Some(card(id, last_part(link), shown, theme, ladder))
        })
        .collect()
}

fn web_card(
    chat: &Conversation,
    id: String,
    link: &str,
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
                    true => ladder.caption,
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
    design::link_card(&id, card, ladder, theme, toggle, open)
        .max_w(design::widths::DETAIL)
        .bg(theme.background)
}

fn pictured(picture: &PagePicture, theme: &Theme) -> Img {
    let size = (picture.width, picture.height);
    let (width, height) = view::picture::fit(size, (FILE_W.into(), PICTURE_H.into()));
    let theme = *theme;
    blob_img(vec![view::pictures::blob_get_id(&picture.blob)])
        .w(px(width))
        .max_w_full()
        .aspect_ratio(width / height)
        .flex_none()
        .with_loading(move || div().size_full().bg(theme.surface).into_any_element())
        .with_fallback(move || design::quiet(words::NO_PICTURE, &theme).into_any_element())
}

fn last_part(link: &str) -> &str {
    let mut parts = link.rsplit('/');
    parts.find(|part| !part.is_empty()).unwrap_or(link)
}

fn card(id: String, name: &str, shown: &LinkShown, theme: &Theme, ladder: &Ladder) -> AnyElement {
    match shown {
        LinkShown::Picture { image, size } => {
            let (width, height) = view::picture::fit(*size, (FILE_W.into(), PICTURE_H.into()));
            img(image.clone())
                .id(id)
                .role(Role::Image)
                .aria_label(name.to_owned())
                .w(px(width))
                .h(px(height))
                .max_w_full()
                .flex_none()
                .object_fit(ObjectFit::Contain)
                .into_any_element()
        }
        LinkShown::Text(text) => div()
            .id(id)
            .max_w(FILE_W)
            .max_h(PICTURE_H)
            .overflow_hidden()
            .text_type(ladder.caption)
            .text_color(theme.muted)
            .child(text.clone())
            .into_any_element(),
        LinkShown::Sized {
            status,
            content_type,
            total,
        } => {
            let said = words::link_sized(*status, content_type.as_deref(), *total);
            div()
                .id(id)
                .child(design::quiet(said, theme))
                .into_any_element()
        }
    }
}
