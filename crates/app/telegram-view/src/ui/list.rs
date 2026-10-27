//! The chat list: the account and search on top, pinned chats, then the rest, newest first.
use super::{HEAD_HEIGHT, LIST_WIDTH, connect_button, face, lone_line, strips, typing_line, when};
use crate::Telegram;
use crate::chats::{Dialog, Peer};
use crate::history::{Media, Message};
use crate::words;
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

const ROW_HEIGHT: f32 = 72.;
const PHONE_ROW_HEIGHT: f32 = 78.;
const PHOTO: f32 = 50.;
const PHONE_PHOTO: f32 = 58.;
const ROW_INSET: f32 = 8.;
const ROW_PADDING: f32 = 12.;
const PHOTO_GAP: f32 = 12.;

pub(super) fn pane(
    view: &Telegram,
    beside_chat: bool,
    touch: bool,
    ladder: &design::Ladder,
    theme: &Theme,
    cx: &mut Context<Telegram>,
) -> Div {
    let open = view.history.as_ref().map(|history| history.peer);
    let wanted = view.search.text().to_lowercase();
    let matches = |dialog: &&Dialog| {
        wanted.is_empty() || view.peer_name(dialog.peer).to_lowercase().contains(&wanted)
    };
    let pinned: Vec<&Dialog> = view
        .chats
        .dialogs
        .iter()
        .filter(|dialog| dialog.state.pinned)
        .filter(matches)
        .collect();
    let rest: Vec<&Dialog> = view
        .chats
        .dialogs
        .iter()
        .filter(|dialog| !dialog.state.pinned)
        .filter(matches)
        .collect();
    let mut rows = div().flex().flex_col().pb(px(8.));
    if !pinned.is_empty() {
        rows = rows.child(section(words::PINNED, Some("pin"), theme));
        rows = rows.children(group(view, &pinned, open, touch, theme, cx));
        rows = rows.child(section(words::CHAT_LIST, None, theme));
    }
    rows = rows.children(group(view, &rest, open, touch, theme, cx));
    let nothing_matches = pinned.is_empty() && rest.is_empty() && !wanted.is_empty();
    if nothing_matches {
        rows = rows.child(div().p(px(16.)).child(lone_line(words::NO_MATCH, theme)));
    }
    if !view.chats.loaded {
        rows = rows.child(
            div()
                .p(px(16.))
                .child(lone_line(words::READING_CHATS, theme)),
        );
    }
    let loaded_chats_are_empty = view.chats.loaded && view.chats.dialogs.is_empty();
    if loaded_chats_are_empty {
        rows = rows.child(design::empty_state(
            "empty-chats",
            "message-circle",
            words::NO_CHATS,
            words::NO_CHATS_DETAIL,
            ladder,
            theme,
        ));
    }
    let list = div()
        .id("dialogs")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .on_scroll_wheel(
            cx.listener(|view: &mut Telegram, event: &ScrollWheelEvent, _, cx| {
                let scrolling_down = event.delta.pixel_delta(px(1.)).y < px(0.);
                let more_chats_on_scroll = scrolling_down && view.chats.more;
                if more_chats_on_scroll {
                    view.read_dialogs(true, cx);
                }
            }),
        )
        .child(rows);
    let pane = div().h_full().flex().flex_col();
    let pane = match beside_chat {
        true => pane
            .w(px(LIST_WIDTH))
            .flex_none()
            .border_r_1()
            .border_color(theme.border),
        false => pane.flex_1(),
    };
    pane.child(head(view, touch, theme, cx))
        .child(
            div()
                .px(px(16.))
                .pb(px(14.))
                .child(search_field(view, theme)),
        )
        .children(
            strips(view, theme)
                .into_iter()
                .filter(|_| view.history.is_none()),
        )
        .children(
            connect_button(view, ladder, theme, cx)
                .filter(|_| view.history.is_none())
                .map(|button| div().mx(px(16.)).mb(px(8.)).child(button)),
        )
        .children(keys_again(view, ladder, theme, cx))
        .child(list)
}

fn head(view: &Telegram, touch: bool, theme: &Theme, cx: &mut Context<Telegram>) -> Div {
    let me = view.live.session.user.map(Peer::User);
    let account = div()
        .id("account")
        .flex_none()
        .rounded_full()
        .cursor_pointer()
        .role(Role::Button)
        .aria_label(words::ACCOUNT)
        .focusable()
        .on_click(
            cx.listener(|view: &mut Telegram, event: &ClickEvent, _, cx| {
                view.account_menu = Some(event.position());
                cx.notify();
            }),
        )
        .child(match me {
            Some(me) => face(view, me, 32., theme.background, theme),
            None => div().size(px(32.)),
        });
    let head = div()
        .h(HEAD_HEIGHT)
        .flex_none()
        .flex()
        .items_center()
        .gap(px(12.))
        .px(px(20.))
        .child(account)
        .child(
            div()
                .text_size(px(20.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(words::CHAT_LIST),
        );
    match touch {
        true => head.pr(design::CAPSULE_CLEARANCE),
        false => head,
    }
}

fn search_field(view: &Telegram, theme: &Theme) -> Div {
    div()
        .relative()
        .child(
            Input::new("search", &view.search, words::SEARCH)
                .placeholder(words::SEARCH)
                .w_full()
                .h(px(38.))
                .pl(px(39.))
                .pr(px(14.))
                .rounded(px(12.))
                .border_1()
                .border_color(theme.surface)
                .bg(theme.surface)
                .text_size(px(14.5))
                .text_color(theme.foreground),
        )
        .child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(px(14.))
                .flex()
                .items_center()
                .child(design::icon("search", design::rem(15.)).text_color(theme.muted)),
        )
}

fn keys_again(
    view: &Telegram,
    ladder: &design::Ladder,
    theme: &Theme,
    cx: &mut Context<Telegram>,
) -> Option<Div> {
    let refused = view
        .live
        .unconfirmed_keys_removal
        .as_ref()
        .is_some_and(|removal| removal.refused);
    refused.then(|| {
        div().px(px(16.)).pb(px(8.)).child(design::button(
            "remove-keys-again",
            words::REMOVE_KEYS_AGAIN,
            ladder,
            theme,
            cx.listener(|view: &mut Telegram, _, _, cx| view.remove_keys_from_key_store(cx)),
        ))
    })
}

fn section(label: &'static str, icon: Option<&str>, theme: &Theme) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .px(px(20.))
        .pt(px(10.))
        .pb(px(6.))
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.muted)
        .children(icon.map(|icon| design::icon(icon, design::rem(12.))))
        .child(label)
}

fn group(
    view: &Telegram,
    dialogs: &[&Dialog],
    open: Option<Peer>,
    touch: bool,
    theme: &Theme,
    cx: &mut Context<Telegram>,
) -> Vec<Stateful<Div>> {
    dialogs
        .iter()
        .enumerate()
        .map(|(index, dialog)| {
            let selected = open == Some(dialog.peer);
            let next_selected = dialogs
                .get(index + 1)
                .is_some_and(|next| open == Some(next.peer));
            let last = index + 1 == dialogs.len();
            let ruled = !(selected || next_selected || last);
            row(view, dialog, selected, ruled, touch, theme, cx)
        })
        .collect()
}

fn row(
    view: &Telegram,
    dialog: &Dialog,
    selected: bool,
    ruled: bool,
    touch: bool,
    theme: &Theme,
    cx: &mut Context<Telegram>,
) -> Stateful<Div> {
    let peer = dialog.peer;
    let (height, photo) = match touch {
        true => (PHONE_ROW_HEIGHT, PHONE_PHOTO),
        false => (ROW_HEIGHT, PHOTO),
    };
    let (ground, ink, quiet) = match (selected, theme.dark) {
        (true, false) => (
            theme.foreground,
            theme.background,
            theme.background.opacity(0.72),
        ),
        (true, true) => (theme.surface_raised, theme.foreground, theme.muted),
        (false, _) => (theme.background, theme.foreground, theme.muted),
    };
    let profile = view.chats.profiles.get(&peer);
    let verified = profile.is_some_and(|profile| profile.verified);
    let muted = dialog.state.muted_until > super::now(view);
    let state = &dialog.state;
    let mine_last = dialog.last.as_ref().filter(|last| last.out);
    let ticks = mine_last.map(|last| match last.id <= state.read_outbox {
        true => "check-check",
        false => "check",
    });
    let mut name_line = div().flex().items_center().gap(px(6.)).child(
        div()
            .min_w_0()
            .truncate()
            .text_size(px(14.5))
            .font_weight(FontWeight::SEMIBOLD)
            .child(view.peer_name(peer)),
    );
    if verified {
        name_line = name_line.child(
            div()
                .size(px(15.))
                .flex_none()
                .rounded_full()
                .bg(ink)
                .flex()
                .items_center()
                .justify_center()
                .child(design::icon("check", design::rem(10.)).text_color(ground)),
        );
    }
    if muted {
        name_line = name_line.child(design::icon("bell-off", design::rem(13.)).text_color(quiet));
    }
    let time = div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(4.))
        .text_size(px(12.))
        .text_color(quiet)
        .children(ticks.map(|ticks| design::icon(ticks, design::rem(14.))))
        .child(when(view, dialog.date));
    let mut badges = div().flex_none().flex().items_center().gap(px(6.));
    if state.mentions > 0 {
        badges = badges.child(pill("@".into(), ground, ink, theme, false));
    }
    if state.unread > 0 {
        badges = badges.child(pill(
            design::grouped(state.unread as u64),
            ground,
            ink,
            theme,
            muted,
        ));
    }
    let preview_lines = match touch {
        true => 2,
        false => 1,
    };
    let row = div()
        .id(format!("chat-{}", peer.key()))
        .h(px(height))
        .flex_none()
        .mx(px(ROW_INSET))
        .px(px(ROW_PADDING))
        .rounded(px(12.))
        .bg(ground)
        .text_color(ink)
        .flex()
        .items_center()
        .gap(px(PHOTO_GAP))
        .cursor_pointer()
        .role(Role::Button)
        .focusable()
        .on_click(cx.listener(move |view: &mut Telegram, _, _, cx| view.open_chat(peer, cx)));
    let row = match selected {
        true => row,
        false => {
            let hover = theme.hover;
            row.hover(move |style| style.bg(hover))
        }
    };
    row.child(face(view, peer, photo, ground, theme)).child(
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(3.))
            .when(ruled, |text| text.border_b_1().border_color(theme.border))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(div().flex_1().min_w_0().child(name_line))
                    .child(time),
            )
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(13.5))
                            .line_height(px(19.))
                            .text_color(quiet)
                            .child(preview(view, dialog, ink, preview_lines)),
                    )
                    .child(badges),
            ),
    )
}

fn pill(text: String, ground: Hsla, ink: Hsla, theme: &Theme, muted: bool) -> Div {
    let (fill, letters) = match muted {
        true => (theme.surface_raised, theme.muted),
        false => (ink, ground),
    };
    div()
        .min_w(px(20.))
        .h(px(20.))
        .px(px(6.))
        .rounded_full()
        .bg(fill)
        .text_color(letters)
        .text_size(px(11.5))
        .font_weight(FontWeight::SEMIBOLD)
        .flex()
        .items_center()
        .justify_center()
        .child(text)
}

fn preview(view: &Telegram, dialog: &Dialog, ink: Hsla, lines: usize) -> Div {
    let line = div().flex().items_start().gap(px(5.));
    let clamped = |text: String| {
        div()
            .min_w_0()
            .line_clamp(lines)
            .text_ellipsis()
            .child(text)
    };
    if let Some(typing) = typing_line(view, dialog.peer, false) {
        return line.child(typing);
    }
    let unread = dialog.state.unread > 0;
    if let Some(draft) = &dialog.state.draft {
        return line
            .child(div().text_color(ink).child(words::DRAFT))
            .child(clamped(draft.clone()));
    }
    let Some(last) = &dialog.last else {
        return line;
    };
    let someone_in_a_group = !matches!(dialog.peer, Peer::User(_)) && last.sender != dialog.peer;
    let speaker = match (last.out, someone_in_a_group) {
        (true, _) => Some(words::YOU.to_owned()),
        (false, true) => last.service.is_none().then(|| view.peer_name(last.sender)),
        (false, false) => None,
    };
    let (icon, words) = gist(view, last);
    line.children(speaker.map(|speaker| div().text_color(ink).child(words::speaker(&speaker))))
        .children(icon.map(|icon| {
            div()
                .h(px(19.))
                .flex()
                .items_center()
                .child(design::icon(icon, design::rem(14.)))
        }))
        .child(clamped(words).when(unread, |text| text.text_color(ink)))
}

pub(super) fn gist(view: &Telegram, message: &Message) -> (Option<&'static str>, String) {
    if let Some(service) = &message.service {
        return (
            None,
            super::bubble::service_words(view, message.sender, service),
        );
    }
    let caption = (!message.text.is_empty()).then(|| message.text.replace('\n', " "));
    match &message.media {
        Some(Media::Voice { .. }) => (Some("mic"), words::VOICE.into()),
        Some(Media::Photo(_)) => (Some("image"), caption.unwrap_or(words::PHOTO_WORD.into())),
        Some(Media::File { name, .. }) => (Some("file-text"), caption.unwrap_or(name.clone())),
        Some(Media::Other(kind)) => (None, caption.unwrap_or(words::capitalised(kind))),
        Some(Media::Link { .. }) | None => (None, caption.unwrap_or_default()),
    }
}

pub(super) fn with_account_menu(
    view: &Telegram,
    page: AnyElement,
    at: view::Point<Pixels>,
    ladder: &design::Ladder,
    theme: &Theme,
    cx: &mut Context<Telegram>,
) -> AnyElement {
    let dismiss = cx.listener(|view: &mut Telegram, _: &(), _, cx| {
        view.account_menu = None;
        cx.notify();
    });
    let mut menu = design::menu("account-menu", words::ACCOUNT, at, theme).item(
        design::menu_item(
            "account-menu/logout",
            words::LOGOUT,
            ladder,
            theme,
            cx.listener(|view: &mut Telegram, _, _, cx| {
                view.account_menu = None;
                view.logout(cx);
            }),
        )
        .icon("log-out"),
    );
    if view.live.unconfirmed_keys_removal.is_some() {
        menu = menu.item(
            design::menu_item(
                "account-menu/remove-keys",
                words::REMOVE_KEYS_AGAIN,
                ladder,
                theme,
                cx.listener(|view: &mut Telegram, _, _, cx| {
                    view.account_menu = None;
                    view.remove_keys_from_key_store(cx);
                }),
            )
            .icon("key-round"),
        );
    }
    modal_overlay("account-menu-overlay", words::ACCOUNT, page, Some(menu))
        .on_dismiss(dismiss)
        .into_any_element()
}
