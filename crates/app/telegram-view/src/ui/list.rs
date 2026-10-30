//! The chat list: the account and search on top, pinned chats, then the rest, newest first.
use super::{
    HEAD_HEIGHT, LIST_WIDTH, connect_button, face, lone_line, row_ground, strips, typing_line,
    unread_badges, when,
};
use crate::Telegram;
use crate::chats::{Dialog, Peer};
use crate::history::{Media, Message};
use crate::words;
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

const ROW_HEIGHT: f32 = 72.;
const PHONE_PREVIEW_LINES: usize = 3;
const PHONE_ROW_PADDING: f32 = 10.;
const NAME_GAP: f32 = 3.;

fn phone_row_height(ladder: &design::Ladder) -> f32 {
    let line = |role: design::Type| role.line.map_or(0., |line| line.0 * design::ROOT as f32);
    line(ladder.body)
        + NAME_GAP
        + PHONE_PREVIEW_LINES as f32 * line(ladder.caption)
        + 2. * PHONE_ROW_PADDING
}
const PHOTO: f32 = 50.;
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
        rows = rows.child(section(words::PINNED, ladder, theme));
        rows = rows.children(group(view, &pinned, open, touch, theme, cx));
        rows = rows.child(section(words::CHAT_LIST, ladder, theme));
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
        false => pane.flex_1().min_w_0(),
    };
    pane.child(head(view, touch, theme, cx))
        .child(
            div()
                .px(design::space::BLOCK)
                .pb(design::space::SM)
                .child(search_field(view, ladder, theme)),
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
            Some(me) => face(view, me, px(32.), theme.background, theme),
            None => div().size(px(32.)),
        });
    let head = div()
        .h(HEAD_HEIGHT)
        .flex_none()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .px(design::space::BLOCK)
        .child(account)
        .child(design::heading("chats-title", words::CHAT_LIST, 1, theme));
    match touch {
        true => head.pr(design::CAPSULE_CLEARANCE),
        false => head,
    }
}

fn search_field(view: &Telegram, ladder: &design::Ladder, theme: &Theme) -> impl IntoElement {
    design::field(
        Input::new("search", &view.search, words::SEARCH).placeholder(words::SEARCH),
        ladder,
        theme,
    )
    .lead("search")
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

fn section(label: &'static str, ladder: &design::Ladder, theme: &Theme) -> Stateful<Div> {
    design::section_head(label, label, ladder, theme)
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
    let ladder = design::ladder(touch);
    let photo = match touch {
        true => ladder.avatar_sheet,
        false => design::Face::of(PHOTO),
    };
    let (ground, ink, quiet) = (row_ground(selected, theme), theme.foreground, theme.muted);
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
            .text_type(ladder.body)
            .font_weight(FontWeight::MEDIUM)
            .child(view.peer_name(peer)),
    );
    if verified {
        name_line = name_line.child(design::icon("check", ladder.icon_row).text_color(theme.faint));
    }
    if muted {
        name_line =
            name_line.child(design::icon("bell-off", ladder.icon_row).text_color(theme.faint));
    }
    let time = div()
        .flex_none()
        .flex()
        .items_center()
        .gap(design::space::XXS)
        .font_family(design::fonts::FAMILY_MONO)
        .text_size(design::text::MONO)
        .text_color(quiet)
        .children(ticks.map(|ticks| design::icon(ticks, ladder.icon_row)))
        .child(when(view, dialog.date));
    let badges = unread_badges(
        &format!("chat-{}", peer.key()),
        state.mentions > 0,
        state.unread.max(0) as u64,
        muted,
        &ladder,
        theme,
    );
    let preview_lines = match touch {
        true => PHONE_PREVIEW_LINES,
        false => 1,
    };
    let row = div()
        .id(format!("chat-{}", peer.key()))
        .h(px(match touch {
            true => phone_row_height(&ladder),
            false => ROW_HEIGHT,
        }))
        .flex_none()
        .px(design::space::BLOCK)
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
            .gap(px(NAME_GAP))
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
                            .text_type(ladder.caption)
                            .text_color(quiet)
                            .child(preview(view, dialog, ink, preview_lines)),
                    )
                    .child(badges),
            ),
    )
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
        Some(Media::Sticker(sticker)) => (
            None,
            caption.unwrap_or(format!(
                "{} {}",
                sticker.alt,
                words::capitalised(words::STICKER)
            )),
        ),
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
