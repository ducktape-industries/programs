//! Thread and channel-details panes.

use view::prelude::*;
use view::{Div, Stateful};

use super::timeline;
use crate::Chat;
use crate::ui::{button, empty_state};
use crate::ui::{notices, room};
use crate::words;
use view::design::Ladder;

pub fn thread(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let close = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        chat.close_thread_beside(cx);
        cx.notify();
    });
    let shown = chat.thread_beside();
    let huddle = shown.filter(|_| chat.huddles.runs()).map(|thread| {
        let root = thread.root;
        let open = cx.listener(move |chat, _: &ClickEvent, _, cx| chat.open_huddle(Some(root), cx));
        let label = crate::huddles::label(chat.huddles.threads.get(&root));
        button("chat-thread-huddle", label, ladder, theme, open)
    });
    let pane = div()
        .id("chat-thread-pane")
        .w(px(chat.layout.clamped().thread))
        .h_full()
        .flex()
        .flex_col()
        .bg(theme.background)
        .child(
            design::section(theme)
                .id("chat-thread-header")
                .child(design::section_bar(
                    div()
                        .id("chat-thread-title")
                        .text_type(ladder.body)
                        .font_weight(view::FontWeight::MEDIUM)
                        .role(Role::Heading)
                        .aria_level(2)
                        .child(words::THREAD),
                    div()
                        .flex()
                        .items_center()
                        .gap(design::space::SM)
                        .children(huddle)
                        .child(button(
                            "chat-thread-close",
                            "Close thread",
                            ladder,
                            theme,
                            close,
                        )),
                )),
        );
    match chat.room.as_ref().zip(shown) {
        Some((room, thread_state)) => {
            pane.children(body(chat, room, thread_state, cx, theme, ladder))
        }
        None => pane.child(empty_state(
            "chat-thread-empty",
            "messages-square",
            "No thread open",
            "Choose a reply from the room.",
            ladder,
            theme,
        )),
    }
}

pub(super) fn body(
    chat: &Chat,
    room: &crate::Room,
    thread_state: &crate::Thread,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let pane = crate::Pane::Thread(thread_state.root);
    let mut body = vec![timeline::list(chat, pane, px(0.), cx, theme, ladder).into_any_element()];
    if thread_state.replies.is_loading() {
        let loading = div()
            .px(design::space::BLOCK)
            .py(design::space::SM)
            .text_size(design::text::SECONDARY)
            .text_color(theme.muted)
            .child("Loading replies…");
        body.push(loading.into_any_element());
    }
    if chat.inline_post().is_some() {
        return body;
    }
    let field = match chat.write_gate() {
        Some(gate) => {
            let failure = chat.key_failure().to_owned();
            room::write_gate(gate, &failure, pane, cx, theme, ladder).into_any_element()
        }
        None => {
            let target = crate::composer::Target::Post {
                channel: room.id.clone(),
                thread: Some(thread_state.root),
            };
            let above = super::join::above(chat, &target, cx, theme, ladder);
            div()
                .p(design::space::BLOCK)
                .children(above)
                .child(room::composer(
                    chat,
                    target,
                    words::REPLY_IN_THREAD,
                    chat.session.connected && !thread_state.replies.is_loading(),
                    cx,
                ))
                .into_any_element()
        }
    };
    body.push(field);
    body
}

/// The open channel's details: its name, archiving, and its members. A
/// dm seats its two peers for good: it lists them, with no way to add or
/// remove one.
pub fn details(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let (Some(details), Some(info)) = (chat.details.as_ref(), chat.room_info()) else {
        return div().id("chat-details-pane");
    };
    let dm = chat::is_direct(&info.channel.id);
    let title = match dm {
        true => words::CONVERSATION_DETAILS,
        false => words::CHANNEL_DETAILS,
    };
    let pane = div()
        .id("chat-details-pane")
        .w(px(chat.layout.clamped().details))
        .h_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .bg(theme.background)
        .child(design::section(theme).child(details_header(title, cx, theme, ladder)));
    let notices = design::section(theme)
        .child(section(words::NOTIFICATIONS, theme))
        .child(notices::choices(
            chat,
            &info.channel.id,
            dm,
            cx,
            theme,
            ladder,
        ))
        .children(agents_section(chat, dm, cx, theme, ladder));
    match dm {
        true => pane.child(notices).child(
            design::section(theme)
                .child(section(words::PEOPLE, theme))
                .children(members(chat, false, cx, theme)),
        ),
        false => pane
            .children(crate::policies::room_row(chat, cx, ladder, theme))
            .children(crate::ui::channel_meta::sections(chat, cx, theme, ladder))
            .child(notices)
            .children(seal_section(chat, cx, theme, ladder))
            .child(design::section(theme).children(name_section(
                &details.name_draft,
                info.channel.archived,
                cx,
                theme,
                ladder,
            )))
            .child(
                design::section(theme)
                    .child(section(words::MEMBERS, theme))
                    .children(member_adder(&details.member_draft, cx, theme, ladder))
                    .children(members(chat, true, cx, theme))
                    .children(leave(chat, cx, theme, ladder)),
            ),
    }
}

fn seal_section(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let id = chat.room_id();
    let caption = |said: &'static str| {
        div()
            .text_size(design::text::CAPTION)
            .text_color(theme.faint)
            .child(said)
    };
    if chat.sealed(&id) {
        let sealed = design::section(theme)
            .child(section(words::SEALING, theme))
            .child(caption(words::SEALED_GROUP));
        return Some(sealed.into_any_element());
    }
    if !chat.sealable_group(&id) {
        return None;
    }
    let seal = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        cx.notify();
        chat.seal_group(cx)
    });
    let button = button(
        "chat-details-seal",
        words::SEAL_CHANNEL,
        ladder,
        theme,
        seal,
    );
    let offer = design::section(theme)
        .child(section(words::SEALING, theme))
        .child(caption(words::SEAL_CHANNEL_CAPTION))
        .child(div().pt_2().child(button));
    Some(offer.into_any_element())
}

fn leave(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    if !chat.joined_here() {
        return None;
    }
    let leave = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        cx.notify();
        chat.join_room(false, cx)
    });
    let button = design::button(
        "chat-details-leave",
        words::LEAVE_CHANNEL,
        ladder,
        theme,
        leave,
    );
    Some(div().pt_2().child(button).into_any_element())
}

fn agents_section(
    chat: &Chat,
    dm: bool,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let agents = notices::agents(chat, dm, false, cx, theme, ladder);
    if agents.is_empty() {
        return Vec::new();
    }
    vec![
        section(words::AGENTS_NOTICES, theme).into_any_element(),
        div().flex().flex_col().children(agents).into_any_element(),
    ]
}

fn details_header(
    title: &'static str,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement {
    let close = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        chat.toggle_details(cx);
        cx.notify();
    });
    div()
        .id("chat-details-header")
        .flex()
        .items_center()
        .child(
            div()
                .id("chat-details-title")
                .flex_1()
                .text_type(ladder.body)
                .font_weight(view::FontWeight::MEDIUM)
                .role(Role::Heading)
                .aria_level(2)
                .child(title),
        )
        .child(button("chat-details-close", "Close", ladder, theme, close))
}

fn name_section(
    draft: &TextField,
    archived: bool,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let rename = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        cx.notify();
        chat.rename(cx)
    });
    let archive = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
        cx.notify();
        chat.set_archived(!archived, cx);
    });
    let archive_label = match archived {
        true => words::UNARCHIVE_CHANNEL,
        false => words::ARCHIVE_CHANNEL,
    };
    vec![
        section(words::NAME, theme).into_any_element(),
        field("chat-details-name-input", draft, "Channel name", theme).into_any_element(),
        button(
            "chat-details-rename-button",
            words::RENAME,
            ladder,
            theme,
            rename,
        )
        .into_any_element(),
        button(
            "chat-details-archive",
            archive_label,
            ladder,
            theme,
            archive,
        )
        .into_any_element(),
    ]
}

fn member_adder(
    draft: &TextField,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let add_member = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        cx.notify();
        chat.add_member(cx);
    });
    vec![
        field("chat-details-member-input", draft, "Add member", theme).into_any_element(),
        button(
            "chat-details-add-member",
            "Add member",
            ladder,
            theme,
            add_member,
        )
        .into_any_element(),
        div()
            .text_size(design::text::CAPTION)
            .text_color(theme.faint)
            .child("Select a member below to remove it from this channel.")
            .into_any_element(),
    ]
}

fn section(name: &'static str, theme: &Theme) -> impl IntoElement {
    design::row_title(name, &design::POINTER, theme)
}

fn field(id: &'static str, value: &TextField, label: &'static str, theme: &Theme) -> Input {
    Input::new(id, value, label)
        .h(design::size::CONTROL)
        .px(design::space::SM)
        .border_1()
        .border_color(theme.border_strong)
        .bg(theme.background)
}

fn members(chat: &Chat, removable: bool, cx: &mut Context<Chat>, theme: &Theme) -> Vec<AnyElement> {
    let roster = chat.roster();
    if roster.is_empty() {
        let none = div()
            .id("chat-details-no-members")
            .text_size(design::text::CAPTION)
            .text_color(theme.faint)
            .child(words::NO_MEMBERS);
        return vec![none.into_any_element()];
    }
    let mut rows = Vec::new();
    for (index, (principal, label)) in roster.into_iter().enumerate() {
        let name = format!("Remove {label}");
        let remove = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
            cx.notify();
            chat.set_member(principal.clone(), false, cx);
        });
        let remove = div()
            .id(ElementId::named_usize("chat-details-remove", index))
            .px(design::space::SM)
            .py(design::space::XXS)
            .bg(theme.surface)
            .cursor_pointer()
            .hover(|s| s.bg(theme.surface_raised))
            .role(Role::Button)
            .aria_label(name)
            .focusable()
            .child("Remove")
            .on_click(remove);
        let row = design::table_row(
            ElementId::named_usize("chat-details-member", index),
            &design::POINTER,
            theme,
        )
        .child(design::cell(design::Column::Share(1.), label))
        .when(removable, |row| row.child(remove));
        rows.push(row.into_any_element());
    }
    rows
}
