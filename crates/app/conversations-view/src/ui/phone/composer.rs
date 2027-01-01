//! The composer band at a room's or a thread's foot (Expo `src/chat/Composer.tsx`): `@`'s people,
//! an edit's bar, the field and Send, a refusal's notice, the way back to a cut-off send; or the
//! strip that says why the reader may not write. Every key and press goes through the draft.
use std::rc::Rc;

use view::Rems;
use view::prelude::*;
use view::{Deferred, Div, Stateful};

use super::field::{self, Parts};
use super::parts::{self, NoticeKind};
use crate::composer::{
    Around, Click, Draft, Handle, MentionChoice, Presses, Target, attaches, chips, commits,
    dropped, editor, editor_id, field_box, matching_choices, note_goes, picks_a_name, press,
    presses, text_and_files, to_channel, under_what_was_refused, with_tokens,
};
use crate::threads_open::{ListFit, Share};
use crate::ui::{pill, voice};
use crate::words;
use crate::{Conversation, Pane};
use view::FontWeight;
use view::design::Ladder;

const FIELD_LINES: f32 = 5.;
const PENCIL: Rems = design::rem(18.);
const TALLEST_BAND: f32 = 0.7;
const HALF_THE_ROOM: f32 = 0.5;
const TALLEST_REFUSAL: f32 = 0.4;

/// What the one button at the end of the field does: it sends, or with nothing to send yet it begins
/// a voice.
enum Last {
    Send(Option<Click>),
    Voice(Option<Click>),
    Awaits(Click),
}

/// What the band of `pane` writes: the message edited there, else `post`.
pub(crate) fn written(chat: &Conversation, pane: Pane, post: Target) -> Target {
    let editing = chat
        .editing()
        .filter(|_| chat.menu.as_ref().is_some_and(|menu| menu.pane == pane));
    editing.unwrap_or(post)
}

pub(super) fn band(
    chat: &Conversation,
    pane: Pane,
    post: Target,
    placeholder: &str,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let row = |field: AnyElement, cx: &mut Context<Conversation>| match pane {
        Pane::Timeline => chat.with_close(field, cx, ladder),
        Pane::Thread(_) => field,
    };
    let target = written(chat, pane, post);
    let edits = matches!(target, Target::Edit { .. });
    if let Some(gate) = chat.write_gate_to(&target) {
        let notice = parts::gate_strip(&gate, cx, theme, ladder);
        let notice =
            crate::ui::room::over_what_is_written(chat, &target, notice, cx, theme, ladder);
        return row(notice, cx);
    }
    let key = target.key();
    if !chat.drafts.contains_key(&key) {
        return row(div().into_any_element(), cx);
    }
    let placeholder = placeholder.to_owned();
    let (theme, ladder) = (*theme, *ladder);
    let id = ElementId::Name(format!("{key}/drop").into());
    cx.part(id, move |chat, _, cx| {
        let of = (target.clone(), pane, edits);
        composed(chat, of, &placeholder, cx, &theme, &ladder)
    })
    .into_any_element()
}

// The band of one draft, kept until the conversation or that draft moves.
fn composed(
    chat: &Conversation,
    (target, pane, edits): (Target, Pane, bool),
    placeholder: &str,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let row = |field: AnyElement, cx: &mut Context<Conversation>| match pane {
        Pane::Timeline => chat.with_close(field, cx, ladder),
        Pane::Thread(_) => field,
    };
    let key = target.key();
    let original = edits.then(|| original(chat, pane)).flatten();
    let offers_channel = matches!(
        &target,
        Target::Post {
            thread: Some(_),
            ..
        }
    );
    let held_draft = chat.drafts.get(&key).expect("seated before the frame");
    let draft = &*held_draft;
    let label = match &target {
        Target::Post { thread: None, .. } => words::NEW_MESSAGE,
        Target::Post {
            thread: Some(_), ..
        } => words::REPLY,
        Target::Edit { .. } => words::EDITED_MESSAGE,
    };
    let speaks = (chat.offers_voices(&target) && !draft.holds_something()).then(|| {
        match draft.awaits_the_microphone() {
            true => Last::Awaits(voice::takes_back(&target, cx)),
            false => Last::Voice(voice::begins(chat, &target, cx)),
        }
    });
    let voices = voice::chips(chat, &target, draft, cx, theme, ladder);
    let strip = voice::strip(chat, &target, draft, cx, theme, ladder);
    let handle: Handle<Conversation> =
        Rc::new(move |chat, event, window, cx| chat.composer(target.clone(), event, window, cx));
    let editable = chat.session.connected;
    let editor_id = editor_id(&key);
    let choices = draft.typed().map_or_else(Vec::new, |(sigil, typed)| {
        chat.naming_choices(sigil, &typed)
    });
    let field = editor(
        draft,
        &editor_id,
        &label,
        placeholder,
        editable,
        &choices,
        true,
        &handle,
        cx,
    )
    .walks(mention_view::list(&key));
    let pills = pill::pills(chat, draft, theme, ladder);
    let line = (!pills.is_empty()).then(|| pill::tall(ladder.touch));
    let field = with_tokens(field, pills);
    let send = commits(draft, &key, editable, &editor_id, &handle, cx);
    let last = speaks.unwrap_or(Last::Send(send));
    let presses = presses(editable, &editor_id, &handle, cx);
    let attach = match edits {
        true => None,
        false => {
            let click = attaches(editable, &handle, cx);
            let attach = tool_button(
                &key,
                "attach",
                match chat.full_width {
                    true => "plus",
                    false => "paperclip",
                },
                words::ATTACH,
                click,
                theme,
                ladder,
            );
            Some(attach.into_any_element())
        }
    };
    let pictures = |file: &conversations_contract::message::Attachment| chat.files().picture(file);
    let shows = chat.shows_of(draft);
    let seen = chat.picture_up().map(|up| up.place());
    let chips = chips(
        draft,
        &key,
        editable,
        &handle,
        cx,
        ladder,
        &pictures,
        (shows, seen),
        voices,
    );
    let tick =
        offers_channel.then(|| to_channel(draft, &key, editable, &editor_id, &handle, cx, ladder));
    let restore = if draft.offers_what_was_not_sent() {
        press(editable, "restore".into(), &editor_id, &handle, cx)
    } else {
        None
    };
    let column = div()
        .relative()
        .flex()
        .flex_col()
        .when(!chat.hangs(pane), |column| {
            let column = column.when(!chat.floats, |column| column.bg(theme.background));
            column.when(!chat.full_width, |column| {
                column.border_t_1().border_color(theme.border)
            })
        })
        .children(mentions(
            chat, draft, &choices, &key, presses, theme, ladder,
        ));
    let full_width = chat.full_width.then(|| {
        let corners = ["left", "right"].map(|end| {
            let corner = div().id(ElementId::Name(format!("{key}/{end}").into()));
            crate::ui::dropped::takes_files(chat, corner, pane, cx)
        });
        let edge = super::full::edge(chat, pane);
        let stacks = chat.layout.narrow() && !chat.floats;
        (edge, stacks, corners, chat.floats)
    });
    let held = div()
        .id(ElementId::Name(format!("{key}/band").into()))
        .flex()
        .flex_col()
        .children(original.map(|original| {
            let has_room = !chat.layout.narrow();
            edit_bar(&key, original, has_room, cx, theme, ladder)
        }))
        .children(crate::composer::quote_preview(draft, &key, &handle, cx))
        .child(row(
            field_row(
                draft,
                &key,
                &label,
                (field, line),
                strip,
                chips,
                tick,
                attach,
                last,
                edits,
                full_width,
                chat.share(pane),
                theme,
                ladder,
            )
            .into_any_element(),
            cx,
        ))
        .children(restore.map(|restore| {
            let action =
                parts::notice_action(format!("{key}/restore"), words::RESTORE, ladder, restore);
            parts::notice(
                format!("{key}/failed"),
                NoticeKind::Danger,
                None,
                words::UNSENT,
                Some(action),
                theme,
                ladder,
            )
        }))
        .children(picks_here(chat, &key).then(|| {
            design::under_way(format!("{key}/picked"), words::GETTING_PICKED, theme)
                .px(design::space::MD)
                .py(design::space::SM)
        }));
    // In a room of definite height the composer stands directly below the timeline. Divide
    // that height between them, even before the host reports the new frame size.
    let fit = chat.list_fit(pane);
    let shares_room =
        chat.layout.narrow() && pane == Pane::Timeline && fit == ListFit::Fill && !chat.floats;
    let held = match chat.layout.narrow() && !shares_room && fit != ListFit::Boxed {
        true => fitted(held.overflow_y_scroll(), |screen, style| {
            style.max_h(screen.height * TALLEST_BAND)
        })
        .into_any_element(),
        false => held.into_any_element(),
    };
    let refused = (!draft.note.is_empty()).then(|| {
        let whole = press(true, "note-whole".into(), &editor_id, &handle, cx);
        let dismiss = press(true, "note-dismiss".into(), &editor_id, &handle, cx);
        let presses = (whole, dismiss);
        let shown = refusal(&key, draft, presses, chat.layout.narrow(), theme, ladder);
        match draft.note_whole {
            true => shown,
            false => {
                let goes = note_goes(&handle, cx);
                design::goes_once_read(draft.note.clone(), shown, goes).into_any_element()
            }
        }
    });
    let column = column
        .child(held)
        .id(ElementId::Name(format!("{key}/drop").into()))
        .children(crate::heard::told_of_the_draft(draft, &key, cx));
    let column = match edits {
        true => column,
        false => {
            let (edge, ground) = (theme.primary, theme.accent_soft);
            column
                .on_file_drop(dropped(&handle, cx))
                .file_drag_over(move |style| style.border_color(edge).bg(ground))
        }
    };
    under_what_was_refused(&key, refused)
        .when(chat.fits_frame(), |band| band.flex_none())
        .when(shares_room, |band| {
            band.max_h(view::relative(HALF_THE_ROOM))
                .overflow_y_scroll()
        })
        .child(column.when(shares_room, |column| column.flex_none()))
        .into_any_element()
}

fn picks_here(chat: &Conversation, key: &str) -> bool {
    chat.picks_for.as_deref() == Some(key)
}

fn original(chat: &Conversation, pane: Pane) -> Option<String> {
    let seq = chat.menu.as_ref()?.seq;
    let messages = chat.messages(pane);
    let message = messages.iter().find(|message| message.seq == seq)?;
    Some(message.body.clone())
}

fn mentions(
    chat: &Conversation,
    draft: &Draft,
    choices: &[MentionChoice],
    key: &str,
    presses: Option<Presses>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Deferred> {
    let (sigil, partial) = draft.typed()?;
    let matches: Rc<[MentionChoice]> = matching_choices(choices, sigil, &partial)
        .into_iter()
        .cloned()
        .collect();
    let selected = draft.highlight.picked(matches.len())?;
    let list = mention_view::offered(key, matches.clone(), selected, picks_a_name(presses?));
    let items = list.items();
    let row_key = key.to_owned();
    let (row_theme, row_ladder) = (*theme, *ladder);
    let faces = chat.faces().clone();
    let count = matches.len();
    let rows = uniform_list(
        ElementId::Name(format!("{key}/mentions").into()),
        count,
        move |range, _, _| {
            range
                .map(|index| {
                    let choice = &matches[index];
                    let account = crate::names::mentioned(&choice.token);
                    let wearer = account.map(|account| faces.of(account));
                    let row = mention_row(&row_key, choice, wearer, &row_theme, &row_ladder)
                        .aria_selected(index == selected);
                    items.item(index, row, Role::ListBoxOption)
                })
                .collect::<Vec<_>>()
        },
    )
    .track_scroll(draft.highlight.scroll());
    Some(mention_view::popup(list, rows, count, ladder.row, theme))
}

fn mention_row(
    key: &str,
    choice: &MentionChoice,
    wearer: Option<view::faces::Wearer>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let account = crate::names::mentioned(&choice.token);
    let name = match account {
        Some(_) => choice.label.clone(),
        None => choice.shown(),
    };
    let heard = match account {
        Some(account) => format!("{name}, {}", words::account(account)),
        None => name.clone(),
    };
    let row = div()
        .id(ElementId::Name(
            format!("{key}/mention/{}", choice.token).into(),
        ))
        .h(ladder.row)
        .flex()
        .items_center()
        .gap(design::space::LG)
        .px(design::space::BLOCK)
        .aria_label(heard)
        .children(wearer.map(|wearer| {
            let face = design::face(wearer, ladder.avatar_inline, theme);
            design::network_badge(face, choice.home(), ladder.avatar_inline.side, theme)
        }))
        .children(choice.picture.as_ref().map(|blob| {
            let height = crate::custom::height(ladder.body);
            crate::custom::picture(&choice.shown(), blob, height)
        }))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .truncate()
                .text_type(ladder.body)
                .child(name),
        )
        .children(account.map(|account| {
            div()
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(words::account(account))
        }));
    design::pressed_row(row, ladder)
}

fn edit_bar(
    key: &str,
    original: String,
    has_room: bool,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let stop = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        chat.close_menu();
        cx.notify();
    });
    div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .pl(match has_room {
            true => design::space::BLOCK,
            false => design::space::SM,
        })
        .pr(design::space::XS)
        .bg(theme.surface)
        .border_b_1()
        .border_color(theme.border)
        .children(has_room.then(|| design::icon("pencil", PENCIL).text_color(theme.muted)))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .py(design::space::XS)
                .child(
                    div()
                        .text_type(ladder.secondary)
                        .font_weight(FontWeight::MEDIUM)
                        .child(say!(editing_message)),
                )
                .child(
                    div()
                        .truncate()
                        .text_type(ladder.secondary)
                        .text_color(theme.muted)
                        .child(original),
                ),
        )
        .child(design::icon_button(
            ElementId::Name(format!("{key}/cancel").into()),
            design::icon("x", ladder.icon),
            say!(stop_editing),
            ladder,
            theme,
            stop,
        ))
}

/// The field's edges, whether its parts stack, the corners that take files, and whether the ground
/// under it is another's.
type FullWidth = (Rems, bool, [Stateful<Div>; 2], bool);

#[allow(clippy::too_many_arguments)]
fn field_row(
    draft: &Draft,
    key: &str,
    label: &str,
    (field, line): (Textarea, Option<Rems>),
    strip: Option<AnyElement>,
    chips: Option<Stateful<Div>>,
    tick: Option<Stateful<Div>>,
    attach: Option<AnyElement>,
    last: Last,
    editing: bool,
    full_width: Option<FullWidth>,
    share: Share,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let lines = ladder.body.line.map(|line| line * FIELD_LINES);
    let border = match draft.note.is_empty() {
        true => theme.faint,
        false => theme.danger,
    };
    let field = field.text_type(ladder.body);
    let field = field.when_some(line, |field, line| field.line_height(line));
    let is_awaited = matches!(last, Last::Awaits(_));
    let (sends, name, click) = match last {
        Last::Send(click) if editing => (true, crate::sentences::save_edit, click),
        Last::Send(click) => (true, words::SEND, click),
        Last::Voice(click) => (false, words::SAY_A_VOICE, click),
        Last::Awaits(click) => (false, words::AWAITING_MICROPHONE, Some(click)),
    };
    let glyph = match (editing, is_awaited) {
        (true, _) => design::icon("check", ladder.icon).into_any_element(),
        (false, true) => voice::awaited(ladder.icon, theme).into_any_element(),
        (false, false) => design::swapped_icon(
            design::icon("mic", ladder.icon),
            design::icon(design::SENDS, ladder.icon),
            sends,
            ladder.icon,
        )
        .into_any_element(),
    };
    let live = click.is_some();
    let woken = match sends {
        true => design::Woken::sends(live & draft.can_send()),
        false => design::Woken::Asleep,
    };
    let click: Click = click.unwrap_or_else(|| Box::new(|_, _, _| {}));
    let send = design::icon_button("send", glyph, name, ladder, theme, click)
        .filled(woken)
        .enabled(live);
    if let Some((edge, stacked, corners, is_bare)) = full_width {
        let parts = Parts {
            field,
            strip,
            files: chips,
            tick,
            attach,
            send: send.into_any_element(),
            share,
            stacked,
            corners,
            is_bare,
        };
        return field::soft(draft, key, label, parts, edge, theme, ladder);
    }
    let field = field.px(design::space::LG);
    let around = Around {
        over: design::space::LG,
        beside: design::space::LG,
    };
    let strip = strip.map(|strip| {
        let strip = div().flex_none().px(design::space::LG).child(strip);
        strip.into_any_element()
    });
    let Some(tick) = tick else {
        let tallest = lines.map(|lines| lines + design::space::MD * 2.);
        let field = field
            .min_h(ladder.control)
            .when_some(tallest, |field, tallest| field.max_h(tallest))
            .py(design::space::MD);
        let within = field_box(draft, key, label, border, theme)
            .flex_1()
            .min_w_0()
            .child(text_and_files(key, field, strip, chips, around, share));
        return div()
            .flex()
            .items_end()
            .gap(design::space::SM)
            .pl(design::space::BLOCK)
            .pr(design::space::LG)
            .py(design::space::SM)
            .children(attach)
            .child(within)
            .child(send);
    };
    let tallest = lines.map(|lines| lines + design::space::MD + design::space::XXS);
    let field = field
        .min_h(ladder.hit)
        .when_some(tallest, |field, tallest| field.max_h(tallest))
        .pt(design::space::MD)
        .pb(design::space::XXS);
    let actions = div()
        .flex()
        .items_center()
        .gap(design::space::XS)
        .px(design::space::XS)
        .children(attach)
        .child(
            tick.flex_1()
                .min_w_0()
                .text_type(ladder.body)
                .text_color(theme.muted),
        )
        .child(send);
    let card = field_box(draft, key, label, border, theme)
        .child(text_and_files(key, field, strip, chips, around, share))
        .child(actions);
    div()
        .px(design::space::LG)
        .py(design::space::XS)
        .child(card)
}

fn tool_button(
    key: &str,
    tag: &str,
    glyph: &str,
    label: Words,
    click: Option<Click>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let enabled = click.is_some();
    let click: Click = click.unwrap_or_else(|| Box::new(|_, _, _| {}));
    let glyph = design::icon(glyph, ladder.icon);
    let id = ElementId::Name(format!("{key}/{tag}").into());
    design::icon_button(id, glyph, label, ladder, theme, click)
        .enabled(enabled)
        .into_any_element()
}

fn refusal(
    key: &str,
    draft: &Draft,
    (whole, dismiss): (Option<Click>, Option<Click>),
    narrow: bool,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let said = div()
        .id(ElementId::Name(format!("{key}/note").into()))
        .when(!narrow, |said| said.flex_1())
        .min_w(px(0.))
        .py(design::space::XS)
        .role(Role::Button)
        .aria_label(draft.note.clone())
        .focusable()
        .when(!draft.note_whole, |said| said.truncate())
        .child(draft.note.clone());
    let said = match whole {
        Some(whole) => said.on_click(whole),
        None => said,
    };
    let said = match draft.note_whole {
        true => fitted(said.overflow_y_scroll(), |screen, style| {
            style.max_h(screen.height * TALLEST_REFUSAL)
        })
        .into_any_element(),
        false => said.into_any_element(),
    };
    let enabled = dismiss.is_some();
    let dismiss: Click = dismiss.unwrap_or_else(|| Box::new(|_, _, _| {}));
    let cross = design::icon_button(
        ElementId::Name(format!("{key}/note-dismiss").into()),
        design::icon("x", ladder.icon),
        words::DISMISS,
        ladder,
        theme,
        dismiss,
    )
    .enabled(enabled);
    let notice = div()
        .max_w_full()
        .min_w(px(0.))
        .flex()
        .map(|notice| match narrow {
            true => notice.w_full().flex_col().px(design::space::SM),
            false => (notice.items_center())
                .gap(design::space::SM)
                .pl(design::space::MD),
        })
        .border_1()
        .border_color(theme.danger)
        .bg(theme.danger_soft)
        .shadow_md()
        .text_type(ladder.secondary)
        .text_color(theme.danger)
        .child(said)
        .child(cross);
    div()
        .px(match narrow {
            true => design::space::SM,
            false => design::space::BLOCK,
        })
        .py(design::space::XS)
        .flex()
        .child(notice)
        .into_any_element()
}
