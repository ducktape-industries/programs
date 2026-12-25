//! A bare `duck://` link's content under its message where no embed draws it (an older host, a
//! foreign author), as `link.read` read it: a picture fitted, text as a snippet, else its size.
use view::design::Ladder;
use view::prelude::*;

use super::attachment::{FILE_W, PICTURE_H};
use crate::message::ChatMessage;
use crate::previews::{LinkShown, bare_links};
use crate::{Conversation, words};

pub(crate) fn cards(
    chat: &Conversation,
    message: &ChatMessage,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    if crate::markup::embeds_links(Some(&message.from), chat.host_draws_embeds) {
        return Vec::new();
    }
    bare_links(&message.blocks)
        .into_iter()
        .enumerate()
        .filter_map(|(at, link)| {
            let shown = chat.link_shown(link)?;
            let id = format!("chat-message-{}-link-{at}", message.id);
            Some(card(id, last_part(link), shown, theme, ladder))
        })
        .collect()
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
