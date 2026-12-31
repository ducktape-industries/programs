//! What the phone's chat screens share (Expo `src/chat/parts.tsx`, and the
//! kit pieces the SDK does not draw yet: `Notice`, `Quiet`, a small
//! `Button` with an icon): the room's notice, which lies over the messages,
//! and the write-gate strip. Reads the open room's notice and gate; writes
//! only what their actions do (dismiss the notice, unarchive).
use view::Rems;
use view::prelude::*;
use view::{Div, Stateful};

use crate::Conversation;
use crate::actions::COPIED;
use crate::session::Gate;
use crate::words;
use view::FontWeight;
use view::design::Ladder;
use view::methods::{HostShow, Place};
use view::nobody::Nobody;

pub(super) const HAIRLINE: Pixels = px(1.);
const NOTICE_ICON: Rems = design::rem(18.);
const NOTICE_ACTION_HEIGHT: Rems = design::rem(30.);
const SMALL_BUTTON: Rems = design::rem(36.);
const SMALL_BUTTON_ICON: Rems = design::rem(16.);
const NOTICE_WORDS: Rems = design::rem(120.);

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
        .flex_wrap()
        .items_center()
        .gap(design::space::MD)
        .py(design::space::MD)
        .px(design::space::BLOCK)
        .bg(ground)
        .when(kind == NoticeKind::Quiet, |strip| {
            strip.border_b_1().border_color(theme.border)
        })
        .text_type(ladder.secondary)
        .text_color(tone)
        .children(icon.map(|icon| design::icon(icon, NOTICE_ICON).text_color(tone)))
        .child(
            div()
                .flex_1()
                .flex_basis(NOTICE_WORDS)
                .min_w(px(0.))
                .child(words.into()),
        )
        .children(action)
}

pub(super) fn notice_action(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    ladder: &Ladder,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let label = label.into();
    div()
        .relative()
        .h(NOTICE_ACTION_HEIGHT)
        .flex()
        .items_center()
        .pl(design::space::SM)
        .font_weight(FontWeight::MEDIUM)
        .child(label.clone())
        .child(
            design::hit(id, ladder.hit, NOTICE_ACTION_HEIGHT, px(0.), ladder)
                .role(Role::Button)
                .aria_label(label)
                .focusable()
                .on_click(click),
        )
        .into_any_element()
}

pub(super) fn small_button(
    id: impl Into<ElementId>,
    icon: &'static str,
    says: String,
    name: String,
    theme: &Theme,
    ladder: &Ladder,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    div()
        .relative()
        .h(SMALL_BUTTON)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(design::space::SM)
        .px(design::space::LG)
        .border_1()
        .border_color(theme.border_strong)
        .bg(theme.background)
        .text_type(ladder.secondary)
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.foreground)
        .child(design::icon(icon, SMALL_BUTTON_ICON))
        .child(says)
        .child(
            design::hit(id, ladder.hit, SMALL_BUTTON, HAIRLINE, ladder)
                .role(Role::Button)
                .aria_label(name)
                .focusable()
                .on_click(click),
        )
}

pub(super) fn above(
    chat: &Conversation,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let names = names_notice(chat, cx, theme, ladder);
    let refused = room_notice(chat, cx, theme, ladder);
    let copied = copied(chat, cx, theme, ladder);
    let stand = session_unread(chat, theme, ladder).into_iter().chain(names);
    stand.chain(refused).chain(copied).collect()
}

fn session_unread(chat: &Conversation, theme: &Theme, ladder: &Ladder) -> Option<AnyElement> {
    let words = words::unreadable_session(chat.session_unread.as_deref()?);
    let (id, kind) = ("chat-session-unread", NoticeKind::Warning);
    Some(notice(id, kind, None, words, None, theme, ladder).into_any_element())
}

fn names_notice(
    chat: &Conversation,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let words = crate::heard::names_unread(chat)?;
    let again = cx.listener(|chat, _: &ClickEvent, _window, cx| chat.read_names_again(cx));
    let again = notice_action("chat-names-again", words::TRY_AGAIN, ladder, again);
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

fn room_notice(
    chat: &Conversation,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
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
    let over = design::goes_over_content("chat-room-notice-over", said, theme, dismiss, line);
    Some(over.into_any_element())
}

fn copied(chat: &Conversation, cx: &App, theme: &Theme, ladder: &Ladder) -> Option<AnyElement> {
    let answered = chat.answers.of(COPIED, cx)?;
    let line = notice(
        "chat-room-copied",
        NoticeKind::Quiet,
        None,
        chat.copied.clone(),
        None,
        theme,
        ladder,
    );
    let line = design::done_line(chat.copied.clone(), answered, line, theme);
    line.map(IntoElement::into_any_element)
}

pub(super) fn gate_strip(
    gate: &Gate,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    if gate.is_silent() {
        return div().into_any_element();
    }
    let (kind, icon) = match gate {
        Gate::Closed => (NoticeKind::Warning, None),
        Gate::Sealed => (NoticeKind::Quiet, Some("lock")),
        Gate::Nobody(Nobody::Locked | Nobody::KeyFailed(_)) => (NoticeKind::Quiet, Some("lock")),
        Gate::Nobody(_) | Gate::Opening | Gate::NoThreads => (NoticeKind::Quiet, None),
    };
    let account = gate.way(cx).map(|said| {
        let open = cx.listener(|_, _: &ClickEvent, _window, cx| {
            cx.host().notify::<HostShow>(Place::Account);
        });
        notice_action("chat-room-unlock", said, ladder, open)
    });
    notice(
        "chat-room-write-refusal",
        kind,
        icon,
        words::gate(gate),
        account,
        theme,
        ladder,
    )
    .into_any_element()
}
