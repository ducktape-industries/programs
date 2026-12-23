//! What the phone's chat screens share (Expo `src/chat/parts.tsx`, and the
//! kit pieces the SDK does not draw yet: `Notice`, `Quiet`, a small
//! `Button` with an icon): a person's face, the room's notice, a copy's confirmation and the
//! note about chat's settings. Reads the open room; writes only what their actions do (dismiss).
use files_sealed::settings::Shared;
use view::Rems;
use view::prelude::*;
use view::{Div, Stateful};

use crate::Chat;
use crate::words;
use view::FontWeight;
use view::design::Ladder;

const NOTICE_ICON: Rems = design::rem(18.);
const NOTICE_ACTION_HEIGHT: Rems = design::rem(30.);

pub(super) fn face(
    name: &str,
    agent: bool,
    picture: Option<std::sync::Arc<view::Image>>,
    size: design::Face,
    theme: &Theme,
) -> Div {
    match agent {
        true => design::agent_avatar(name, picture, size, theme),
        false => design::avatar_with(name, picture, size, theme),
    }
}

pub(super) fn quiet(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    div()
        .id(id)
        .p(design::space::BLOCK)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(text.into())
}

pub(super) fn waiting(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    view::design::waiting(id, text, theme)
        .p(design::space::BLOCK)
        .text_type(ladder.secondary)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum NoticeKind {
    Danger,
    Warning,
    Quiet,
}

pub(super) fn notice(
    id: impl Into<ElementId>,
    kind: NoticeKind,
    icon: Option<&'static str>,
    words: impl Into<SharedString>,
    action: Option<AnyElement>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let (ground, tone) = match kind {
        NoticeKind::Danger => (theme.danger_soft, theme.danger),
        NoticeKind::Warning => (theme.warning_soft, theme.warning),
        NoticeKind::Quiet => (theme.surface, theme.muted),
    };
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(design::space::MD)
        .py(design::space::MD)
        .px(design::space::BLOCK)
        .bg(ground)
        .when(kind == NoticeKind::Quiet, |strip| {
            strip.border_b_1().border_color(theme.border)
        })
        .when(kind == NoticeKind::Danger, |strip| {
            strip
                .role(Role::Alert)
                .aria_live(view::accesskit::Live::Assertive)
        })
        .text_type(ladder.secondary)
        .text_color(tone)
        .children(icon.map(|icon| design::icon(icon, NOTICE_ICON).text_color(tone)))
        .child(div().flex_1().min_w(px(0.)).child(words.into()))
        .children(action)
}

pub(super) fn notice_action(
    id: impl Into<ElementId>,
    label: &'static str,
    ladder: &Ladder,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .relative()
        .h(NOTICE_ACTION_HEIGHT)
        .flex()
        .items_center()
        .pl(design::space::SM)
        .font_weight(FontWeight::MEDIUM)
        .child(label)
        .child(
            design::hit(id, ladder.hit, NOTICE_ACTION_HEIGHT, px(0.), ladder)
                .role(Role::Button)
                .aria_label(label)
                .focusable()
                .on_click(click),
        )
        .into_any_element()
}

pub(super) fn names_notice(chat: &Chat, theme: &Theme, ladder: &Ladder) -> Option<AnyElement> {
    let refusal = chat.roster.failed()?;
    let words = words::unreadable_names(&design::sentence(refusal));
    Some(
        notice(
            "chat-names-unread",
            NoticeKind::Warning,
            None,
            words,
            None,
            theme,
            ladder,
        )
        .into_any_element(),
    )
}

pub(super) fn room_notice(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    if chat.notice.is_empty() {
        return None;
    }
    let dismiss = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        chat.notice.clear();
        cx.notify();
    });
    let dismiss = notice_action("chat-room-notice-dismiss", words::DISMISS, ladder, dismiss);
    let words = chat.notice.clone();
    Some(
        notice(
            "chat-room-notice",
            NoticeKind::Danger,
            None,
            words,
            Some(dismiss),
            theme,
            ladder,
        )
        .into_any_element(),
    )
}

pub(super) fn confirmation(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    if chat.confirmation.is_empty() {
        return None;
    }
    let dismiss = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        chat.confirmation.clear();
        cx.notify();
    });
    let dismiss = notice_action(
        "chat-room-confirmation-dismiss",
        words::DISMISS,
        ladder,
        dismiss,
    );
    let said = chat.confirmation.clone();
    Some(dismissed(
        "chat-room-confirmation",
        said,
        dismiss,
        theme,
        ladder,
    ))
}

pub(super) fn settings_started_again(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    if !chat.shared.started_again() {
        return None;
    }
    let dismiss = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        Shared::heard_started_again(chat, cx);
    });
    let dismiss = notice_action(
        "chat-settings-started-again-dismiss",
        words::DISMISS,
        ladder,
        dismiss,
    );
    Some(dismissed(
        "chat-settings-started-again",
        words::SETTINGS_STARTED_AGAIN,
        dismiss,
        theme,
        ladder,
    ))
}

fn dismissed(
    id: &'static str,
    said: impl Into<SharedString>,
    dismiss: AnyElement,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    notice(
        id,
        NoticeKind::Quiet,
        None,
        said,
        Some(dismiss),
        theme,
        ladder,
    )
    .role(Role::Status)
    .aria_live(view::accesskit::Live::Polite)
    .motion(view::design::appears())
    .into_any_element()
}
