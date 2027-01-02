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
const COPY: &str = "chat-actions-copy";
const MORE: &str = "chat-actions-more";
const SELECT: &str = "chat-actions-select";
const SELECT_ICON: &str = "text-cursor";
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
    let press = cx.listener(|chat, _: &ClickEvent, _window, cx| chat.more_reactors(cx));
    let further = crate::ui::further(shown);
    let more = design::show_more(
        further,
        ("chat-reactors-more", say!(names)),
        ladder,
        theme,
        press,
    );
    let body = div()
        .id("chat-reactors")
        .flex()
        .flex_col()
        .child(head)
        .children(names)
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
    let seq = message.seq;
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
        chat.show_menu(pane, seq, Mode::Reactions, chat.layout.pressed(), cx);
    });
    let all = div()
        .id("chat-actions-all-reactions")
        .size(picker::CELL)
        .flex()
        .items_center()
        .justify_center()
        .role(Role::Button)
        .aria_label(say!(all_reactions))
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

struct Act {
    id: &'static str,
    icon: &'static str,
    word: Words,
    name: Words,
    click: Press,
}

impl Act {
    fn drawn(self, turn: usize, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
        let cell = div()
            .id(self.id)
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(design::space::XS)
            .role(Role::Button)
            .aria_label(self.name)
            .focusable()
            .on_click(self.click)
            .motion(design::comes_after(turn))
            .child(design::icon(self.icon, CELL_ICON))
            .child(
                div()
                    .text_type(ladder.secondary)
                    .text_color(theme.muted)
                    .child(self.word),
            );
        design::pressed(cell, ladder)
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
) -> (Rows, bool) {
    let seq = message.seq;
    let in_thread = matches!(pane, Pane::Thread(_)) || message.thread.is_some();
    let offered = chat.offered(pane, seq);
    let mut acts: Vec<Act> = Vec::new();
    let mut add = |id, icon, word, name, click| {
        acts.push(Act {
            id,
            icon,
            word,
            name,
            click,
        })
    };
    if offered.thread && !in_thread {
        let at = message.in_thread();
        let reply = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
            cx.notify();
            chat.reply_in_thread(at, cx);
        });
        add(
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
        add(
            "chat-actions-quote",
            "quote",
            words::QUOTE,
            words::QUOTE_MESSAGE,
            Box::new(quote),
        );
    }
    let pressed_picture =
        (chat.picture_to_copy(pane, seq)).filter(|_| chat.menu_picture().is_some());
    match pressed_picture {
        Some(file) => {
            let copy = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
                cx.notify();
                chat.copy_picture(file.clone(), cx);
            });
            add(COPY, "copy", words::COPY, words::COPY_IMAGE, Box::new(copy));
        }
        None if !message.deleted => {
            let text = chat.text_of(message);
            let copy = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
                cx.notify();
                chat.close_menu();
                chat.copy_text(text.clone(), say!(message_text), cx);
            });
            add(COPY, "copy", words::COPY, words::COPY_TEXT, Box::new(copy));
        }
        None => {}
    }
    if let Some(link) = chat.menu_link().cloned() {
        let copy = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
            chat.copy_link(link.clone(), cx);
        });
        add(
            "chat-actions-copy-pressed-link",
            "link",
            words::COPY_LINK,
            words::COPY_LINK_ADDRESS,
            Box::new(copy),
        );
    }
    if offered.edit {
        add(
            "chat-actions-edit",
            "pencil",
            words::EDIT,
            words::EDIT_MESSAGE,
            reopen(pane, seq, Mode::Editing, cx),
        );
    }
    let more = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        chat.unfold_menu();
        cx.notify();
    });
    add(MORE, "ellipsis", words::MORE, words::MORE, Box::new(more));
    let across = across(wide, chat.layout.pixels(CELL_LEAST));
    let selects = chat.is_selectable(message) && acts.len() < across;
    if selects {
        let after_copy = acts.iter().position(|act| act.id == COPY);
        let select = Act {
            id: SELECT,
            icon: SELECT_ICON,
            word: words::SELECT,
            name: words::SELECT_TEXT,
            click: reopen(pane, seq, Mode::Selecting, cx),
        };
        acts.insert(after_copy.map_or(0, |copy| copy + 1), select);
    }
    let across = across.min(acts.len());
    let count = acts.len().div_ceil(across);
    let ground = theme.foreground.opacity(LIT);
    let drawn = acts.into_iter().enumerate().map(|(turn, act)| {
        let is_more = act.id == MORE;
        let cell = act.drawn(turn, theme, ladder);
        let cell = cell.when(is_more, |more| {
            more.aria_expanded(unfolded)
                .when(unfolded, |more| more.bg(ground))
        });
        match count {
            1 => cell,
            _ => (cell.flex_none())
                .w(relative(1. / across as f32))
                .h(relative(1. / count as f32)),
        }
    });
    let drawn = div()
        .id("chat-actions-cells")
        .relative()
        .flex()
        .when(count > 1, |cells| cells.flex_wrap())
        .children(drawn);
    (Rows { drawn, count }, selects)
}

pub(super) fn about(message: &ChatMessage, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let when = message.time.map(design::clock);
    let about = [Some(message.author.clone()), when];
    let about = about.into_iter().flatten().collect::<Vec<_>>().join(" · ");
    let line = div()
        .truncate()
        .text_type(ladder.secondary)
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
    selects_above: bool,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let seq = message.seq;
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
    if chat.is_selectable(message) && !selects_above {
        let select = reopen(pane, seq, Mode::Selecting, cx);
        row(
            SELECT.into(),
            SELECT_ICON,
            &words::SELECT_TEXT,
            None,
            select,
        );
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
        row(
            "chat-actions-save".into(),
            icon,
            &label,
            None,
            Box::new(save),
        );
    }
    if let Some(link) = chat.link_to_copy(pane, seq) {
        let copy = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
            chat.copy_link(link.clone(), cx);
        });
        row(
            "chat-actions-copy-link-address".into(),
            "link",
            &words::COPY_LINK_ADDRESS,
            None,
            Box::new(copy),
        );
    }
    if let Some(link) = chat.message_link(seq) {
        let copy = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
            cx.notify();
            chat.close_menu();
            chat.copy_text(link.clone(), &words::MESSAGE_LINK, cx);
        });
        row(
            "chat-actions-copy-link".into(),
            "message-square-share",
            &words::COPY_MESSAGE_LINK,
            None,
            Box::new(copy),
        );
    }
    if chat.is_quotable(pane, seq) {
        let copy = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
            chat.copy_quote(seq, cx);
        });
        row(
            "chat-actions-copy-quote".into(),
            "copy",
            &words::COPY_QUOTE,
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
            &words::COPY_IMAGE,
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
            chat.show_menu(pane, seq, Mode::Proof, chat.layout.pressed(), cx);
            cx.notify();
        });
        row(
            "chat-actions-encryption".into(),
            "lock",
            &proof_view::ENCRYPTION_DETAILS,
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
                &words::OPEN_SEPARATELY,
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
        &policy_view::item::WHO,
        None,
        Box::new(who),
    );
    if chat.offered(pane, seq).delete {
        row(
            "chat-actions-delete".into(),
            "trash",
            &words::DELETE_MESSAGE,
            None,
            reopen(pane, seq, Mode::Delete, cx),
        );
    }
    if chat.reported(pane, seq).is_some() {
        let report = cx.listener(move |chat, _: &ClickEvent, window, cx| {
            chat.report(pane, seq, window, cx);
        });
        row(
            "chat-actions-report".into(),
            "flag",
            &trust_view::words::REPORT_MESSAGE,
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

fn reopen(pane: Pane, seq: u64, mode: Mode, cx: &mut Context<Conversation>) -> Press {
    Box::new(cx.listener(move |chat, _: &ClickEvent, window, cx| {
        cx.notify();
        open(chat, pane, seq, mode, window, cx)
    }))
}

pub(super) fn open(
    chat: &mut Conversation,
    pane: Pane,
    seq: u64,
    mode: Mode,
    window: &mut Window,
    cx: &mut Context<Conversation>,
) {
    if !chat.show_menu(pane, seq, mode, chat.layout.pressed(), cx) {
        return;
    }
    match chat.editing() {
        Some(target) => crate::composer::focus(window, &target.key()),
        None if mode == Mode::Selecting => window.focus(super::select::WORDS),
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
                .text_type(ladder.body)
                .text_color(theme.muted)
                .child(say!(it_leaves_room_and_its_place_stays)),
        )
        .child(design::slide_verbs(track, cancel, ladder).mt(design::space::BLOCK))
}
