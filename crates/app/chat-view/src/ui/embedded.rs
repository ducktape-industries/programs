//! A link a view opens, under its block: the view SDK's link card, unfolded in place up to a third
//! of the pane tall and folded by this view's folds, and opened in a pane by its open button.
use view::design::{Ladder, LinkCard};
use view::prelude::*;

use crate::Chat;

pub(crate) fn view(
    chat: &Chat,
    id: String,
    link: String,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let toggled = id.clone();
    let toggle =
        cx.listener(move |chat: &mut Chat, _: &ClickEvent, _, cx| chat.toggle_opened(&toggled, cx));
    let paned = link.clone();
    let open = cx.listener(move |chat: &mut Chat, _: &ClickEvent, _, cx| {
        chat.open_in_pane(paned.clone(), cx)
    });
    let card = LinkCard {
        link: &link,
        label: chat.preview_label(&link),
        caption: None,
        unfolded: chat.opened(&id),
        frame_h: px(chat.embed_cap()),
    };
    design::link_card(&id, card, ladder, theme, toggle, open).into_any_element()
}
