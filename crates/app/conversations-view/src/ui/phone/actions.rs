//! What a pressed message offers where it lifts (`lifted`): quick reactions, what is done with it
//! most, and the rest under More, each where the reader may; the `Dialog` a delete asks first; and who
//! chose a reaction.
use view::Rems;
use view::motion::{Motion, Timing};
use view::prelude::*;
use view::{Div, Stateful, relative};

use super::picker::{self, Cell};
use crate::message::ChatMessage;
use crate::words;
use crate::{CANCEL_DELETE, Conversation, Mode, Pane};
use view::FontWeight;
use view::design::Ladder;

const QUICK: usize = 6;
const ALL_REACTIONS_ICON: Rems = design::rem(20.);
const CELL_ICON: Rems = design::rem(20.);
const CELL_LEAST: Rems = design::rem(52.);
const LIT: f32 = 0.05;
const POPS: Timing = design::sprung(380, 120, 0.62);
const POP_AFTER_POP_MS: u32 = 28;
const SCRIM_LIGHT: f32 = 0.4;
const SCRIM_DARK: f32 = 0.55;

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
    let count = format!("{emoji} {}", reaction.count);
    let head = design::sheet_title("chat-reactors-head", count, ladder, theme);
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

pub(super) struct Rows {
    pub(super) drawn: Stateful<Div>,
    pub(super) count: usize,
}

fn across(wide: f32, least: f32) -> usize {
    (wide / least).floor().max(1.) as usize
}

pub(super) fn quick(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    wide: f32,
    cx: &mut Context<Conversation>,
    theme: &Theme,
) -> Rows {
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
        .role(Role::Button)
        .aria_label("All reactions")
        .aria_has_popup(view::accesskit::HasPopup::Dialog)
        .focusable()
        .on_click(all)
        .child(design::icon("plus", ALL_REACTIONS_ICON).text_color(theme.muted));
    let room = wide - 2. * chat.layout.pixels(design::space::XS);
    let count = (cells.len() + 1).div_ceil(across(room, f32::from(picker::CELL)));
    let drawn = div()
        .id("chat-actions-quick")
        .relative()
        .flex()
        .items_center()
        .map(|row| match count {
            1 => row.justify_between(),
            _ => row.flex_wrap().content_around(),
        })
        .px(design::space::XS)
        .border_b_1()
        .border_color(theme.border)
        .children(
            cells
                .into_iter()
                .chain([all.into_any_element()])
                .enumerate()
                .map(|(turn, cell)| {
                    div()
                        .id(("chat-actions-pops", turn))
                        .motion(pops(turn))
                        .child(cell)
                }),
        );
    Rows { drawn, count }
}

fn pops(turn: usize) -> Motion {
    let mut pops = design::swells();
    if let Some(enter) = pops.enter.as_mut() {
        enter.timing = POPS;
        enter.timing.delay_ms = POPS.delay_ms + POP_AFTER_POP_MS * turn as u32;
    }
    pops
}

struct Cells<'a> {
    theme: &'a Theme,
    ladder: &'a Ladder,
    drawn: Vec<Stateful<Div>>,
}

impl Cells<'_> {
    fn push(&mut self, id: &'static str, icon: &str, word: &'static str, name: &str, click: Press) {
        let (theme, ladder) = (self.theme, self.ladder);
        let cell = div()
            .id(id)
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(design::space::XS)
            .role(Role::Button)
            .aria_label(name.to_owned())
            .focusable()
            .on_click(click)
            .motion(design::comes_after(self.drawn.len()))
            .child(design::icon(icon, CELL_ICON))
            .child(
                div()
                    .text_type(ladder.caption)
                    .text_color(theme.muted)
                    .child(word),
            );
        self.drawn.push(design::pressed(cell, ladder));
    }
}

pub(super) fn cells(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    (unfolded, wide): (bool, f32),
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Rows {
    let (seq, rev) = (message.seq, message.rev);
    let in_thread = matches!(pane, Pane::Thread(_)) || message.thread.is_some();
    let offered = chat.offered(pane, seq);
    let mut cells = Cells {
        theme,
        ladder,
        drawn: Vec::new(),
    };
    if offered.thread && !in_thread {
        let at = message.in_thread();
        let reply = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
            cx.notify();
            chat.reply_in_thread(at, cx);
        });
        cells.push(
            "chat-actions-reply",
            "corner-up-left",
            words::REPLY,
            words::REPLY_IN_THREAD,
            Box::new(reply),
        );
    }
    if chat.may_quote(pane, seq) {
        let quote = cx.listener(move |chat, _: &ClickEvent, window, cx| {
            chat.quote_message(pane, seq, window, cx);
            cx.notify();
        });
        cells.push(
            "chat-actions-quote",
            "quote",
            words::QUOTE,
            words::QUOTE_MESSAGE,
            Box::new(quote),
        );
    }
    let pressed_picture = (chat.picture_to_copy(pane, seq)).filter(|_| chat.pressed_a_picture());
    match pressed_picture {
        Some(file) => {
            let copy = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
                cx.notify();
                chat.copy_picture(file.clone(), cx);
            });
            cells.push(
                "chat-actions-copy",
                "copy",
                words::COPY,
                words::COPY_IMAGE,
                Box::new(copy),
            );
        }
        None if !message.deleted => {
            let text = chat.text_of(message);
            let copy = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
                cx.notify();
                chat.close_menu();
                chat.copy_text(text.clone(), "message text", cx);
            });
            cells.push(
                "chat-actions-copy",
                "copy",
                words::COPY,
                words::COPY_TEXT,
                Box::new(copy),
            );
        }
        None => {}
    }
    if offered.edit {
        cells.push(
            "chat-actions-edit",
            "pencil",
            words::EDIT,
            words::EDIT_MESSAGE,
            reopen(pane, seq, rev, Mode::Editing, cx),
        );
    }
    let more = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        chat.unfold_menu();
        cx.notify();
    });
    cells.push(
        "chat-actions-more",
        "ellipsis",
        words::MORE,
        words::MORE,
        Box::new(more),
    );
    let mut drawn = cells.drawn;
    if let Some(more) = drawn.pop() {
        let ground = theme.foreground.opacity(LIT);
        drawn.push(
            more.aria_expanded(unfolded)
                .when(unfolded, |more| more.bg(ground)),
        );
    }
    let across = across(wide, chat.layout.pixels(CELL_LEAST)).min(drawn.len());
    let count = drawn.len().div_ceil(across);
    let drawn = (drawn.into_iter()).map(|cell| match count {
        1 => cell,
        _ => (cell.flex_none())
            .w(relative(1. / across as f32))
            .h(relative(1. / count as f32)),
    });
    let drawn = div()
        .id("chat-actions-cells")
        .relative()
        .flex()
        .when(count > 1, |cells| cells.flex_wrap())
        .border_t_1()
        .border_color(theme.border)
        .children(drawn);
    Rows { drawn, count }
}

pub(super) fn about(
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
    ];
    let about = about.into_iter().flatten().collect::<Vec<_>>().join(" · ");
    let line = div()
        .truncate()
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .child(about);
    div()
        .id("chat-actions-about")
        .flex()
        .items_center()
        .px(design::space::BLOCK)
        .motion(design::appears_in_turn(Some(0), design::stands()))
        .child(line)
}

pub(super) fn more(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let (seq, rev) = (message.seq, message.rev);
    let mut rows = Vec::new();
    let mut row = |id: String, icon: &str, label: &str, hint: Option<String>, click: Press| {
        let row = design::sheet_row(id.clone(), label.to_owned(), ladder, theme, click)
            .icon(icon.to_owned())
            .when_some(hint, |row, hint| row.hint(hint))
            .when(icon == "trash", |row| row.danger());
        let turn = rows.len();
        let row = div()
            .id(format!("{id}-comes"))
            .motion(design::appears_in_turn(Some(turn), design::stands()))
            .child(row);
        rows.push(row.into_any_element());
    };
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
        row(
            "chat-actions-save".into(),
            icon,
            label,
            None,
            Box::new(save),
        );
    }
    if let Some(link) = chat.message_link(seq) {
        let copy = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
            cx.notify();
            chat.close_menu();
            chat.copy_text(link.clone(), words::MESSAGE_LINK, cx);
        });
        row(
            "chat-actions-copy-link".into(),
            "link-2",
            words::COPY_LINK,
            None,
            Box::new(copy),
        );
    }
    if chat.may_quote(pane, seq) {
        let copy = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
            chat.copy_quote(seq, cx);
        });
        row(
            "chat-actions-copy-quote".into(),
            "copy",
            words::COPY_QUOTE,
            None,
            Box::new(copy),
        );
    }
    if let Some(file) = chat.picture_to_copy(pane, seq) {
        let copy = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
            cx.notify();
            chat.copy_picture(file.clone(), cx);
        });
        row(
            "chat-actions-copy-image".into(),
            "image",
            words::COPY_IMAGE,
            None,
            Box::new(copy),
        );
    }
    let files = chat.files_to_attach(pane, seq).len();
    if files > 0 {
        let attach = cx.listener(move |chat, _: &ClickEvent, window, cx| {
            chat.attach_from(pane, seq, window, cx);
        });
        row(
            "chat-actions-attach-again".into(),
            "paperclip",
            &words::attach_files_again(files),
            None,
            Box::new(attach),
        );
    }
    if chat.is_sealed(pane, seq) {
        let proof = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
            chat.show_menu(pane, seq, rev, Mode::Proof, chat.layout.pressed(), cx);
            cx.notify();
        });
        row(
            "chat-actions-encryption".into(),
            "lock",
            words::ENCRYPTION,
            None,
            Box::new(proof),
        );
    }
    if chat.opens_panes {
        for (at, (label, link)) in chat.message_links(message).into_iter().enumerate() {
            let open = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
                cx.notify();
                chat.open_in_pane(link.clone(), cx);
            });
            row(
                format!("chat-actions-open-pane-{at}"),
                "panel-right",
                words::OPEN_SEPARATELY,
                Some(label),
                Box::new(open),
            );
        }
    }
    let who = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
        cx.notify();
        chat.who_can_edit(pane, seq, cx);
    });
    row(
        "chat-actions-who-can-edit".into(),
        "shield",
        policy_view::item::WHO,
        None,
        Box::new(who),
    );
    if chat.offered(pane, seq).delete {
        row(
            "chat-actions-delete".into(),
            "trash",
            words::DELETE_MESSAGE,
            None,
            reopen(pane, seq, rev, Mode::Delete, cx),
        );
    }
    if chat.reported(pane, seq).is_some() {
        let report = cx.listener(move |chat, _: &ClickEvent, window, cx| {
            chat.report(pane, seq, window, cx);
        });
        row(
            "chat-actions-report".into(),
            "flag",
            trust_view::words::REPORT_MESSAGE,
            None,
            Box::new(report),
        );
    }
    if let Some(who) = chat.blockable(pane, seq) {
        let block = cx.listener(move |chat, _: &ClickEvent, window, cx| {
            chat.block(pane, seq, window, cx);
        });
        row(
            "chat-actions-block".into(),
            "ban",
            &trust_view::words::block(&who.name),
            None,
            Box::new(block),
        );
    }
    rows
}

fn reopen(pane: Pane, seq: u64, rev: u32, mode: Mode, cx: &mut Context<Conversation>) -> Press {
    Box::new(cx.listener(move |chat, _: &ClickEvent, window, cx| {
        cx.notify();
        open(chat, pane, seq, rev, mode, window, cx)
    }))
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
        .map(|_| delete_dialog(chat, cx, theme, ladder))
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
    modal_overlay("chat-delete-overlay", words::DELETE_ASKED, screen, dialog)
        .fit_base(chat.fits_frame())
        .flex()
        .flex_col()
        .justify_center()
        .px(match chat.layout.narrow() {
            true => design::space::SM,
            false => design::space::XL,
        })
        .backdrop(hsla(0., 0., 0., scrim))
        .on_dismiss(cancel)
        .into_any_element()
}

fn delete_dialog(
    chat: &Conversation,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let cancel = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        chat.close_menu();
        cx.notify();
    });
    let track = crate::ui::menu::delete_asked(chat, cx, theme, ladder);
    let cancel = design::button(CANCEL_DELETE, words::CANCEL, ladder, theme, cancel)
        .kind(design::Kind::Quiet);
    div()
        .id("chat-delete-dialog")
        .w_full()
        .max_h_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .pt(design::space::BLOCK)
        .px(design::space::BLOCK)
        .pb(design::space::LG)
        .border_1()
        .border_color(theme.border_strong)
        .bg(theme.background)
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
        .child(design::slide_verbs(track, cancel, ladder).mt(design::space::BLOCK))
}
