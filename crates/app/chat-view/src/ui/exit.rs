//! An exit's page as chat draws it: the exit's name and region over one card, by what the page
//! shows: reading, not published, this device without a key, not listed yet, not in the group,
//! or ready, with the profile to copy.
use view::design::{Ladder, Nav};
use view::prelude::*;
use view::{Div, FontWeight};

use crate::exit::{ExitPage, Shown};
use crate::sealing::Publication;
use crate::{Chat, words};

fn card(
    icon: &'static str,
    title: String,
    caption: String,
    badge: Option<AnyElement>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let words_column = div()
        .flex_1()
        .min_w(px(0.))
        .flex()
        .flex_col()
        .child(div().font_weight(FontWeight::MEDIUM).child(title))
        .child(
            div()
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(caption),
        );
    let top = div()
        .flex()
        .items_center()
        .gap(design::space::MD)
        .child(
            div()
                .flex_none()
                .p(design::space::SM)
                .bg(theme.surface_raised)
                .text_color(theme.muted)
                .child(design::icon(icon, ladder.icon)),
        )
        .child(words_column)
        .children(badge);
    div()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .p(design::space::MD)
        .border_1()
        .border_color(theme.border)
        .child(top)
}

fn body(
    chat: &Chat,
    page: &ExitPage,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let title = |region: &str| format!("{} · {region}", page.at.name);
    let owner = &page.at.owner;
    match &page.shown {
        Shown::Reading => design::empty_state(
            "chat-exit-reading",
            "globe",
            words::EXIT_READING,
            words::exit_of(owner),
            ladder,
            theme,
        )
        .into_any_element(),
        Shown::Unpublished => design::empty_state(
            "chat-exit-unpublished",
            "globe",
            words::EXIT_UNPUBLISHED,
            words::exit_unpublished(owner),
            ladder,
            theme,
        )
        .into_any_element(),
        Shown::Refused(said) => {
            let retry = cx.listener(|chat, _: &ClickEvent, _window, cx| {
                chat.read_exit(cx);
                cx.notify();
            });
            design::refused("chat-exit", said.clone(), ladder, theme, retry).into_any_element()
        }
        Shown::NotInGroup { region } => card(
            "globe",
            title(region),
            words::exit_not_in_group(owner),
            None,
            theme,
            ladder,
        )
        .id("chat-exit-not-in-group")
        .into_any_element(),
        Shown::NotListed { region } => match chat.seals.publication {
            Publication::Missing | Publication::Asking => {
                let asking = matches!(chat.seals.publication, Publication::Asking);
                let publish = cx.listener(|chat, _: &ClickEvent, _window, cx| {
                    chat.publish_at_press(cx);
                    cx.notify();
                });
                let publish = design::button(
                    "chat-exit-publish",
                    words::EXIT_PUBLISH,
                    ladder,
                    theme,
                    publish,
                )
                .kind(design::Kind::Primary)
                .enabled(!asking)
                .busy(asking);
                card(
                    "key-round",
                    title(region),
                    words::EXIT_NO_KEY.to_owned(),
                    None,
                    theme,
                    ladder,
                )
                .id("chat-exit-no-key")
                .child(div().flex().child(publish))
                .into_any_element()
            }
            _ => {
                let waiting = design::badge(
                    "chat-exit-waiting-badge",
                    words::EXIT_WAITING_BADGE,
                    ladder,
                    theme.muted,
                    theme.surface_raised,
                );
                card(
                    "hourglass",
                    title(region),
                    words::EXIT_WAITING.to_owned(),
                    Some(waiting.into_any_element()),
                    theme,
                    ladder,
                )
                .id("chat-exit-waiting")
                .into_any_element()
            }
        },
        Shown::Ready { region, .. } => {
            let ready = design::badge(
                "chat-exit-ready-badge",
                words::EXIT_READY_BADGE,
                ladder,
                theme.success,
                theme.success_soft,
            );
            let copy = cx.listener(|chat, _: &ClickEvent, _window, cx| {
                chat.copy_exit_profile(cx);
            });
            let copy = design::button("chat-exit-copy", words::EXIT_COPY, ladder, theme, copy)
                .kind(design::Kind::Primary);
            card(
                "globe",
                title(region),
                words::exit_admitted(owner),
                Some(ready.into_any_element()),
                theme,
                ladder,
            )
            .id("chat-exit-ready")
            .child(
                div()
                    .text_type(ladder.secondary)
                    .text_color(theme.muted)
                    .child(words::EXIT_HOW),
            )
            .child(div().flex().child(copy))
            .into_any_element()
        }
    }
}

pub(crate) fn page(
    chat: &Chat,
    page: &ExitPage,
    depth: usize,
    back: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let title = words::exit_title(&page.at.name);
    design::page("chat-exit", title, Nav::back(depth, back), ladder, theme)
        .child(
            div()
                .id("chat-exit-body")
                .flex()
                .flex_col()
                .gap(design::space::LG)
                .p(design::space::BLOCK)
                .child(body(chat, page, cx, theme, ladder)),
        )
        .into_any_element()
}
