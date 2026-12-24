//! What a pressed message offers (Expo `Actions.tsx`, design §4.4): who wrote it, quick reactions,
//! Reply in thread, Copy text, link and image, each link opened separately, Attach again, Who can edit,
//! Edit or Delete where the reader may, Report and Block on someone else's; the `Dialog` a delete asks
//! first; and who chose a reaction.
use view::Rems;
use view::prelude::*;
use view::{Div, Stateful};

use super::picker::{self, Cell};
use crate::message::ChatMessage;
use crate::words;
use crate::{CANCEL_DELETE, CONFIRM_DELETE, Conversation, Mode, Pane};
use view::FontWeight;
use view::design::Ladder;

const QUICK: usize = 6;
const ALL_REACTIONS_ICON: Rems = design::rem(20.);
const SCRIM_LIGHT: f32 = 0.4;
const SCRIM_DARK: f32 = 0.55;

pub(super) fn sheet(
    chat: &Conversation,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let menu = chat
        .menu
        .as_ref()
        .filter(|menu| matches!(menu.mode, Mode::Toolbar | Mode::More))?;
    let pane = menu.pane;
    let messages = chat.messages(pane);
    let message = messages.iter().find(|message| message.seq == menu.seq)?;
    let close = cx.listener(|chat, _: &(), _window, cx| {
        chat.close_menu();
        cx.notify();
    });
    let has_no_name_to_press = chat.full_width && !message.show_author;
    let about = has_no_name_to_press
        .then(|| crate::post_debug::about(chat, message, theme, ladder))
        .flatten();
    let body = div()
        .id("chat-actions")
        .flex()
        .flex_col()
        .child(head(chat, message, theme, ladder))
        .children(about)
        .children(
            chat.offered(pane, message.seq)
                .react
                .then(|| quick(chat, message, pane, cx, theme)),
        )
        .children(rows(chat, message, pane, cx, theme, ladder));
    Some(
        design::sheet("chat-actions-sheet", words::MESSAGE_ACTIONS, ladder, theme)
            .on_dismiss(close)
            .child(body)
            .into_any_element(),
    )
}

pub(super) fn reactors(
    chat: &Conversation,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let menu = chat
        .menu
        .as_ref()
        .filter(|menu| menu.mode == Mode::Reactors)?;
    let messages = chat.messages(menu.pane);
    let message = messages.iter().find(|message| message.seq == menu.seq)?;
    let emoji = &chat.reactors_of;
    let reaction = message
        .reactions
        .iter()
        .find(|reaction| &reaction.emoji == emoji)?;
    let close = cx.listener(|chat, _: &(), _window, cx| {
        chat.close_menu();
        cx.notify();
    });
    let head = design::sheet_head("chat-reactors-head", theme).child(
        div()
            .text_type(ladder.body)
            .child(format!("{emoji} {}", reaction.count)),
    );
    let shown = chat.reactors_shown.as_ref()?;
    let row = |id: String, text: String| {
        div()
            .id(id)
            .px(design::space::BLOCK)
            .py(design::space::MD)
            .border_b_1()
            .border_color(theme.border)
            .truncate()
            .text_type(ladder.body)
            .child(text)
    };
    let names = shown.rows().iter().map(|by| chat.names().author(by));
    let names = names.enumerate();
    let names = names.map(|(at, name)| row(format!("chat-reactors-{at}"), name));
    let unread = shown.failed().or(shown.refused());
    let unread =
        unread.map(|refusal| row("chat-reactors-unread".into(), design::sentence(refusal)));
    let press = cx.listener(|chat, _: &ClickEvent, _window, cx| chat.more_reactors(cx));
    let more = (shown.goes_on())
        .then(|| design::button("chat-reactors-more", words::SHOW_MORE, ladder, theme, press));
    let body = div()
        .id("chat-reactors")
        .flex()
        .flex_col()
        .child(head)
        .children(names)
        .children(unread)
        .children(more);
    Some(
        design::sheet("chat-reactors-sheet", words::WHO_REACTED, ladder, theme)
            .on_dismiss(close)
            .child(body)
            .into_any_element(),
    )
}

fn head(
    chat: &Conversation,
    message: &ChatMessage,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let when = message.time.map(design::clock);
    let block = chat.post_debug.block(message.height);
    let about = [
        Some(message.author.clone()),
        when,
        block.map(|height| format!("block {height}")),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ");
    design::sheet_head("chat-actions-head", theme)
        .child(
            div()
                .truncate()
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(about),
        )
        .child(
            div()
                .truncate()
                .text_type(ladder.body)
                .child(message.body.clone()),
        )
}

fn quick(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    cx: &mut Context<Conversation>,
    theme: &Theme,
) -> Stateful<Div> {
    let (seq, rev) = (message.seq, message.rev);
    let cells: Vec<AnyElement> = chat
        .frequent_reactions()
        .into_iter()
        .take(QUICK)
        .map(|emoji| {
            let mine = message.reacted(&emoji);
            let react = emoji.clone();
            let press = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
                cx.notify();
                chat.close_menu();
                chat.react(seq, react.clone(), !mine, cx)
            });
            let glyph = chat.custom.glyph(&emoji, picker::CELL_EMOJI);
            picker::cell(
                Cell {
                    id: format!("chat-actions-react-{emoji}").into(),
                    emoji,
                    glyph,
                    mine,
                },
                press,
                theme,
            )
        })
        .collect();
    let all = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
        cx.notify();
        chat.show_menu(pane, seq, rev, Mode::Reactions, chat.layout.pressed(), cx);
    });
    let all = div()
        .id("chat-actions-all-reactions")
        .size(picker::CELL)
        .flex()
        .items_center()
        .justify_center()
        .border_1()
        .border_color(theme.border_strong)
        .role(Role::Button)
        .aria_label("All reactions")
        .focusable()
        .on_click(all)
        .child(design::icon("plus", ALL_REACTIONS_ICON).text_color(theme.muted));
    div()
        .id("chat-actions-quick")
        .flex()
        .justify_between()
        .px(design::space::BLOCK)
        .py(design::space::MD)
        .border_b_1()
        .border_color(theme.border)
        .children(cells)
        .child(all)
}

fn rows(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let (seq, rev, deleted) = (message.seq, message.rev, message.deleted);
    let in_thread = matches!(pane, Pane::Thread(_)) || message.thread.is_some();
    let offered = chat.offered(pane, seq);
    let link = chat.message_link(seq);
    let row =
        |id: &'static str, icon: &'static str, label: &'static str, danger: bool, click: Press| {
            design::sheet_row(id, label, ladder, theme, click)
                .icon(icon)
                .when(danger, |row| row.danger())
                .into_any_element()
        };
    let mut rows = Vec::new();
    if chat.may_quote(pane, seq) {
        let quote = cx.listener(move |chat, _: &ClickEvent, window, cx| {
            chat.quote_message(pane, seq, window, cx);
            cx.notify();
        });
        rows.push(row(
            "chat-actions-quote",
            "corner-up-right",
            "Quote message",
            false,
            Box::new(quote),
        ));
        let copy = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
            chat.copy_quote(seq, cx);
        });
        rows.push(row(
            "chat-actions-copy-quote",
            "copy",
            "Copy quote",
            false,
            Box::new(copy),
        ));
    }
    if offered.thread && !in_thread {
        let at = message.in_thread();
        let reply = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
            cx.notify();
            chat.reply_in_thread(at, cx);
        });
        rows.push(row(
            "chat-actions-reply",
            "corner-up-left",
            words::REPLY_IN_THREAD,
            false,
            Box::new(reply),
        ));
    }
    if chat.may_save(pane, seq) {
        let (icon, label) = match chat.is_saved(seq) {
            true => ("bookmark-minus", words::REMOVE_FROM_SAVED),
            false => ("bookmark", words::SAVE_MESSAGE),
        };
        let save = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
            cx.notify();
            chat.close_menu();
            chat.toggle_saved(seq, cx);
        });
        rows.push(row("chat-actions-save", icon, label, false, Box::new(save)));
    }
    if !deleted {
        let text = message.body.clone();
        let copy = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
            cx.notify();
            chat.close_menu();
            chat.copy_text(text.clone(), "message text", cx);
        });
        rows.push(row(
            "chat-actions-copy",
            "copy",
            "Copy text",
            false,
            Box::new(copy),
        ));
    }
    if let Some(link) = link {
        let copy = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
            cx.notify();
            chat.close_menu();
            chat.copy_text(link.clone(), words::MESSAGE_LINK, cx);
        });
        rows.push(row(
            "chat-actions-copy-link",
            "link-2",
            words::COPY_LINK,
            false,
            Box::new(copy),
        ));
    }
    if chat.opens_panes {
        for (at, (label, link)) in chat.message_links(message).into_iter().enumerate() {
            let open = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
                cx.notify();
                chat.open_in_pane(link.clone(), cx);
            });
            let id = format!("chat-actions-open-pane-{at}");
            rows.push(
                design::sheet_row(id, words::OPEN_SEPARATELY, ladder, theme, open)
                    .icon("panel-right")
                    .hint(label)
                    .into_any_element(),
            );
        }
    }
    if let Some(file) = chat.picture_to_copy(pane, seq) {
        let copy = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
            cx.notify();
            chat.copy_picture(file.clone(), cx);
        });
        rows.push(row(
            "chat-actions-copy-image",
            "image",
            words::COPY_IMAGE,
            false,
            Box::new(copy),
        ));
    }
    let files = chat.files_to_attach(pane, seq).len();
    if files > 0 {
        let attach = cx.listener(move |chat, _: &ClickEvent, window, cx| {
            chat.attach_from(pane, seq, window, cx);
        });
        let label = words::attach_files_again(files);
        rows.push(
            design::sheet_row("chat-actions-attach-again", label, ladder, theme, attach)
                .icon("paperclip")
                .into_any_element(),
        );
    }
    let reopen = |mode: Mode, cx: &mut Context<Conversation>| -> Press {
        Box::new(cx.listener(move |chat, _: &ClickEvent, window, cx| {
            cx.notify();
            open(chat, pane, seq, rev, mode, window, cx)
        }))
    };
    if chat.is_sealed(pane, seq) {
        let proof = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
            chat.show_menu(pane, seq, rev, Mode::Proof, chat.layout.pressed(), cx);
            cx.notify();
        });
        rows.push(row(
            "chat-actions-encryption",
            "lock",
            words::ENCRYPTION,
            false,
            Box::new(proof),
        ));
    }
    let who = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
        cx.notify();
        chat.who_can_edit(pane, seq, cx);
    });
    rows.push(row(
        "chat-actions-who-can-edit",
        "shield",
        policy_view::item::WHO,
        false,
        Box::new(who),
    ));
    if offered.edit {
        rows.push(row(
            "chat-actions-edit",
            "pencil",
            words::EDIT_MESSAGE,
            false,
            reopen(Mode::Editing, cx),
        ));
    }
    if offered.delete {
        rows.push(row(
            "chat-actions-delete",
            "trash",
            words::DELETE_MESSAGE,
            true,
            reopen(Mode::Delete, cx),
        ));
    }
    if chat.reported(pane, seq).is_some() {
        let report = cx.listener(move |chat, _: &ClickEvent, window, cx| {
            chat.report(pane, seq, window, cx);
        });
        rows.push(row(
            "chat-actions-report",
            "flag",
            trust_view::words::REPORT_MESSAGE,
            false,
            Box::new(report),
        ));
    }
    if let Some(who) = chat.blockable(pane, seq) {
        let block = cx.listener(move |chat, _: &ClickEvent, window, cx| {
            chat.block(pane, seq, window, cx);
        });
        let label = trust_view::words::block(&who.name);
        rows.push(
            design::sheet_row("chat-actions-block", label, ladder, theme, block)
                .icon("ban")
                .into_any_element(),
        );
    }
    rows
}

pub(super) fn open(
    chat: &mut Conversation,
    pane: Pane,
    seq: u64,
    rev: u32,
    mode: Mode,
    window: &mut Window,
    cx: &mut Context<Conversation>,
) {
    if !chat.show_menu(pane, seq, rev, mode, chat.layout.pressed(), cx) {
        return;
    }
    match chat.editing() {
        Some(target) => crate::composer::focus(window, &target.key()),
        None => window.focus(CANCEL_DELETE),
    }
}

type Press = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

pub(super) fn confirm(
    chat: &Conversation,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Stateful<Div>> {
    chat.menu
        .as_ref()
        .filter(|menu| menu.mode == Mode::Delete)
        .map(|_| delete_dialog(cx, theme, ladder))
}

pub(super) fn with_confirm(
    chat: &Conversation,
    screen: AnyElement,
    dialog: Option<Stateful<Div>>,
    cx: &mut Context<Conversation>,
    theme: &Theme,
) -> AnyElement {
    let cancel = cx.listener(|chat, _: &(), _window, cx| {
        chat.close_menu();
        cx.notify();
    });
    let scrim = match theme.dark {
        true => SCRIM_DARK,
        false => SCRIM_LIGHT,
    };
    modal_overlay(
        "chat-delete-overlay",
        words::DELETE_QUESTION,
        screen,
        dialog,
    )
    .fit_base(chat.fits_frame())
    .flex()
    .flex_col()
    .justify_center()
    .px(design::space::XL)
    .backdrop(hsla(0., 0., 0., scrim))
    .on_dismiss(cancel)
    .into_any_element()
}

fn delete_dialog(cx: &mut Context<Conversation>, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let cancel = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        chat.close_menu();
        cx.notify();
    });
    let delete = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        cx.notify();
        chat.delete_armed(cx)
    });
    let delete = div()
        .id(CONFIRM_DELETE)
        .h(ladder.control)
        .px(design::space::BLOCK)
        .flex()
        .items_center()
        .border_1()
        .border_color(theme.danger)
        .text_color(theme.danger)
        .text_type(ladder.label)
        .font_weight(FontWeight::MEDIUM)
        .role(Role::Button)
        .focusable()
        .on_click(delete)
        .child(words::DELETE);
    let delete = design::pressed(delete, ladder);
    div()
        .id("chat-delete-dialog")
        .w_full()
        .flex()
        .flex_col()
        .pt(design::SHEET_INSET)
        .px(design::SHEET_INSET)
        .pb(design::space::LG)
        .border_1()
        .border_color(theme.border_strong)
        .bg(theme.background)
        .role(Role::AlertDialog)
        .aria_label(words::DELETE_QUESTION)
        .occlude()
        .child(
            div()
                .mb(design::space::SM)
                .text_type(ladder.title)
                .font_weight(FontWeight::MEDIUM)
                .child(words::DELETE_QUESTION),
        )
        .child(
            div()
                .text_type(ladder.small)
                .text_color(theme.muted)
                .child("It leaves the room for everyone. What stays is its place in the timeline."),
        )
        .child(
            div()
                .flex()
                .justify_end()
                .gap(design::space::XXS)
                .mt(design::space::BLOCK)
                .child(
                    design::button(CANCEL_DELETE, words::CANCEL, ladder, theme, cancel)
                        .kind(design::Kind::Quiet),
                )
                .child(delete),
        )
}
