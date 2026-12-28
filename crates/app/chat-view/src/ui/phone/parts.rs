//! What the phone's chat screens share (Expo `src/chat/parts.tsx`, and the
//! kit pieces the SDK does not draw yet: `Notice`, `Quiet`, a small
//! `Button` with an icon): the room's notice and the note about chat's
//! settings. Reads the open room; writes only what their actions do (dismiss).
use files_sealed::settings::Shared;
use view::Rems;
use view::prelude::*;
use view::{Div, Stateful};

use crate::Chat;
use crate::words;
use view::FontWeight;
use view::design::Ladder;

const NOTICE_ICON: Rems = design::rem(18.);
const BAND: f32 = 0.35;
const NOTICE_ACTION_HEIGHT: Rems = design::rem(30.);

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
        .map(|strip| design::wraps(strip, ladder))
        .py(design::space::MD)
        .px(design::space::BLOCK)
        .bg(ground)
        .when(kind == NoticeKind::Quiet, |strip| {
            strip.border_b_1().border_color(theme.border)
        })
        .text_type(ladder.secondary)
        .text_color(tone)
        .children(icon.map(|icon| design::icon(icon, NOTICE_ICON).text_color(tone)))
        .child(design::beside(div()).child(words.into()))
        .children(action)
}

pub(super) fn band(
    id: &'static str,
    held: impl IntoIterator<Item = AnyElement>,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let held: Vec<AnyElement> = held.into_iter().collect();
    let as_they_are = !ladder.narrow || held.is_empty();
    if as_they_are {
        return held;
    }
    let held = div()
        .id(id)
        .flex_none()
        .overflow_y_scroll()
        .role(Role::Group)
        .aria_label(words::NOTICES)
        .flex()
        .flex_col()
        .children(held);
    let held = fitted(held, |size, style| style.max_h(size.height * BAND));
    vec![held.into_any_element()]
}

pub(super) fn notice_action(
    id: impl Into<ElementId>,
    label: view::Words,
    ladder: &Ladder,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .relative()
        .map(|action| design::tall(action, NOTICE_ACTION_HEIGHT, ladder))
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

pub(super) fn names_notice(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let refusal = chat.accounts.refused()?;
    let again = cx.listener(|chat, _: &ClickEvent, _window, cx| chat.read_names_again(cx));
    let again = notice_action("chat-names-again", design::TRY_AGAIN, ladder, again);
    let words = words::unreadable_names(&design::sentence(refusal));
    Some(
        notice(
            "chat-names-unread",
            NoticeKind::Warning,
            None,
            words,
            Some(again),
            theme,
            ladder,
        )
        .into_any_element(),
    )
}

pub(super) fn session_unread(chat: &Chat, theme: &Theme, ladder: &Ladder) -> Option<AnyElement> {
    let words = words::unreadable_session(chat.session_unread.as_deref()?);
    let (id, kind) = ("chat-session-unread", NoticeKind::Warning);
    Some(notice(id, kind, None, words, None, theme, ladder).into_any_element())
}

pub(super) fn room_notice(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Div> {
    if chat.notice.is_empty() {
        return None;
    }
    let dismiss = cx.listener(|chat, _: &(), _window, cx| {
        chat.notice.clear();
        cx.notify();
    });
    let said = chat.notice.clone();
    let line = |put_away: design::PutAway| {
        let dismiss = notice_action("chat-room-notice-dismiss", words::DISMISS, ladder, put_away);
        notice(
            "chat-room-notice",
            NoticeKind::Danger,
            None,
            chat.notice.clone(),
            Some(dismiss),
            theme,
            ladder,
        )
    };
    let id = "chat-room-notice-over";
    Some(design::goes_over_content(id, said, theme, dismiss, line))
}

pub(super) fn settings_started_again(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Div> {
    if !chat.shared.started_again() {
        return None;
    }
    let dismiss = cx.listener(|chat, _: &(), _window, cx| {
        Shared::heard_started_again(chat, cx);
    });
    let said = words::SETTINGS_STARTED_AGAIN;
    let line = |put_away: design::PutAway| {
        let dismiss = notice_action(
            "chat-settings-started-again-dismiss",
            words::DISMISS,
            ladder,
            put_away,
        );
        notice(
            "chat-settings-started-again",
            NoticeKind::Quiet,
            None,
            said,
            Some(dismiss),
            theme,
            ladder,
        )
    };
    let id = "chat-settings-started-again-over";
    Some(design::goes_over_content(id, said, theme, dismiss, line))
}
