//! The open conversation, its notices, and its composer.

use view::prelude::*;

use super::timeline;
use crate::composer::Target;
use crate::session::Gate;
use crate::ui::button;
use crate::words;
use crate::{Conversation, Pane, Room};
use view::design::Ladder;
use view::methods::{HostShow, Place};

pub fn render(
    chat: &Conversation,
    room: &Room,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement {
    let fits = chat.fits_content();
    let pane = div()
        .id("chat-room")
        .flex_1()
        .min_w(px(0.))
        .when(!fits, |pane| pane.h_full())
        .flex()
        .flex_col()
        .bg(theme.background)
        .text_color(theme.foreground);
    let over_the_timeline = !fits && chat.write_gate().is_none();
    let beneath = match over_the_timeline {
        true => px(chat.layout.composer),
        false => px(0.),
    };
    let body = timeline::list(chat, Pane::Timeline, beneath, cx, theme, ladder).into_any_element();
    let compose = compose(chat, room, cx, theme, ladder);
    let compose = match fits {
        true => in_flow(compose, cx),
        false => compose,
    };
    let pane = pane
        .when(!chat.framed, |pane| {
            pane.child(place_header(chat, room, theme, ladder))
        })
        .children(super::find::bar(chat, cx, theme, ladder))
        .children(names_unread(chat, theme))
        .children(notice(chat, cx, theme, ladder))
        .children(confirmation(chat, cx, theme, ladder));
    match over_the_timeline {
        true => pane.child(
            div()
                .id("chat-room-under-composer")
                .relative()
                .flex_1()
                .min_h(px(0.))
                .flex()
                .flex_col()
                .child(body)
                .child(floating(compose, cx)),
        ),
        false => pane.child(body).child(compose),
    }
}

fn floating(compose: AnyElement, cx: &mut Context<Conversation>) -> impl IntoElement {
    let placed = composer_placed(cx);
    sensor("chat-room-composer", compose)
        .absolute()
        .left_0()
        .right(design::size::SCROLLBAR)
        .bottom_0()
        .on_bounds(placed)
}

fn in_flow(compose: AnyElement, cx: &Context<Conversation>) -> AnyElement {
    let placed = composer_placed(cx);
    sensor("chat-room-composer", compose)
        .on_bounds(placed)
        .into_any_element()
}

pub(crate) fn composer_placed(
    cx: &Context<Conversation>,
) -> impl Fn(&Bounds<Pixels>, &mut Window, &mut App) + 'static + use<> {
    cx.listener(|chat, bounds: &Bounds<Pixels>, _window, cx| {
        chat.layout.composer = f32::from(bounds.size.height);
        cx.notify();
    })
}

fn names_unread(chat: &Conversation, theme: &Theme) -> Option<impl IntoElement> {
    let refusal = chat.names.failed()?;
    Some(
        div()
            .id("chat-names-unread")
            .mx_3()
            .my_2()
            .p_2()
            .bg(theme.warning_soft)
            .text_color(theme.warning)
            .role(Role::Status)
            .aria_live(view::accesskit::Live::Polite)
            .child(words::unreadable_names(&design::sentence(refusal))),
    )
}

fn notice(
    chat: &Conversation,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<impl IntoElement> {
    let older_failed = chat
        .room
        .as_ref()
        .and_then(|room| room.older_failed.as_deref());
    let said = match (chat.notice.is_empty(), older_failed) {
        (false, _) => chat.notice.clone(),
        (true, Some(why)) => words::unreadable_room(why),
        (true, None) => return None,
    };
    let dismiss = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        chat.notice.clear();
        if let Some(room) = &mut chat.room {
            room.older_failed = None;
        }
        cx.notify();
    });
    Some(
        div()
            .id("chat-room-notice")
            .mx_3()
            .my_2()
            .p_2()
            .bg(theme.danger_soft)
            .text_color(theme.danger)
            .flex()
            .items_center()
            .gap_2()
            .child(div().flex_1().min_w_0().child(said))
            .child(button(
                "chat-room-notice-dismiss",
                words::DISMISS,
                ladder,
                theme,
                dismiss,
            )),
    )
}

fn confirmation(
    chat: &Conversation,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<impl IntoElement> {
    if chat.confirmation.is_empty() {
        return None;
    }
    let dismiss = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        chat.confirmation.clear();
        cx.notify();
    });
    Some(
        div()
            .id("chat-room-confirmation")
            .mx_3()
            .my_2()
            .px_2()
            .h(design::size::CONTROL)
            .border_1()
            .border_color(theme.border)
            .bg(theme.surface)
            .text_size(design::text::SECONDARY)
            .text_color(theme.muted)
            .flex()
            .items_center()
            .gap_2()
            .child(div().flex_1().child(chat.confirmation.clone()))
            .child(design::icon_button(
                "chat-room-confirmation-dismiss",
                "✕",
                words::DISMISS,
                ladder,
                theme,
                dismiss,
            )),
    )
}

fn compose(
    chat: &Conversation,
    room: &Room,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    if let Some(gate) = chat.write_gate() {
        return write_gate(gate, Pane::Timeline, cx, theme, ladder);
    }
    let target = Target::Post {
        channel: room.id.clone(),
        thread: None,
    };
    let editable = chat.session.connected;
    div()
        .id("chat-room-compose")
        .p_3()
        .block_mouse_except_scroll()
        .child(div().shadow_md().child(composer(
            chat,
            target,
            &chat.composer_hint(room),
            editable,
            cx,
        )))
        .into_any_element()
}

fn place_header(
    chat: &Conversation,
    room: &Room,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement {
    let title = div().flex().items_center().gap(design::space::SM).child(
        div()
            .id("chat-room-title")
            .min_w_0()
            .truncate()
            .text_type(ladder.body)
            .font_weight(view::FontWeight::MEDIUM)
            .role(Role::Heading)
            .aria_level(2)
            .child(chat.room_name(&room.id)),
    );
    let named = div().flex_1().min_w_0().flex().flex_col().child(title);
    design::section(theme)
        .id("chat-room-header")
        .child(design::section_bar(named, div()))
}

pub fn write_gate(
    gate: Gate,
    pane: Pane,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let why = words::gate(gate);
    let (refusal_id, unlock_id) = match pane {
        Pane::Timeline => ("chat-room-write-refusal", "chat-room-unlock"),
        Pane::Thread(_) => ("chat-thread-write-refusal", "chat-thread-unlock"),
    };
    let mut notice = div()
        .id(refusal_id)
        .mx_3()
        .my_2()
        .p_3()
        .bg(match gate {
            Gate::Closed | Gate::Sealed => theme.surface,
            Gate::NoAccount | Gate::Locked => theme.warning_soft,
        })
        .text_color(theme.muted)
        .flex()
        .items_center()
        .gap_2()
        .child(div().flex_1().min_w_0().child(why));
    if gate == Gate::Locked {
        let unlock = cx.listener(|_, _: &ClickEvent, _window, cx| {
            cx.host().notify::<HostShow>(Place::Account);
        });
        notice = notice.child(button(unlock_id, words::UNLOCK, ladder, theme, unlock));
    }
    notice.into_any_element()
}

pub fn composer(
    chat: &Conversation,
    target: Target,
    hint: &str,
    editable: bool,
    cx: &mut Context<Conversation>,
) -> impl IntoElement {
    let key = target.key();
    let draft = chat
        .drafts
        .get(&key)
        .expect("seated by `Chat::render` before the frame");
    let choices = draft.typed().map_or_else(Vec::new, |(sigil, typed)| {
        chat.naming_choices(sigil, &typed)
    });
    let (commit, cancel) = match target {
        Target::Post { .. } => (words::SEND, None),
        Target::Edit { .. } => (
            "Save",
            Some(Box::new(cx.listener(|chat, _: &ClickEvent, _, cx| {
                chat.close_menu();
                cx.notify();
            })) as crate::composer::Click),
        ),
    };
    let offers_channel = matches!(
        target,
        Target::Post {
            thread: Some(_),
            ..
        }
    );
    let label = match target {
        Target::Post { thread: None, .. } => words::NEW_MESSAGE,
        Target::Post {
            thread: Some(_), ..
        } => words::REPLY,
        Target::Edit { .. } => words::EDITED_MESSAGE,
    };
    crate::composer::view(
        draft,
        &key,
        label,
        hint,
        commit,
        cancel,
        editable,
        offers_channel,
        &choices,
        chat.room_place(),
        chat.layout.rem,
        cx,
        move |chat, event, window, cx| chat.composer(target.clone(), event, window, cx),
    )
}

pub fn selection_bar(
    chat: &Conversation,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement {
    let count = chat.copy_count();
    if count == 0 {
        return div().into_any_element();
    }
    let copy = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        cx.notify();
        chat.copy_range(cx)
    });
    div()
        .id("chat-selection-bar")
        .flex()
        .items_center()
        .gap_2()
        .p_2()
        .bg(theme.accent_soft)
        .occlude()
        .child(div().flex_1().child(format!(
            "{} selected",
            design::plural(count as u64, "message", "messages")
        )))
        .child(button("chat-selection-copy", "Copy", ladder, theme, copy))
        .into_any_element()
}
