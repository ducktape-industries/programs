//! The open conversation, its notices (names that were not read; over the messages, for as long as
//! they take to read, what was refused and what was copied), and its composer.

use view::prelude::*;
use view::{Div, Rems, Stateful};

use super::dropped::{keeps_the_pointer, lit, takes_files};
use super::{floating, timeline};
use crate::actions::COPIED;
use crate::composer::{Commit, Target};
use crate::session::Gate;
use crate::ui::button;
use crate::words;
use crate::{Conversation, Pane, Room};
use view::design::Ladder;
use view::methods::{HostShow, Place};

const WRITTEN_AT_MOST: Rems = design::rem(160.);
/// What stands clear over a room's field, where the rows run on behind it as far as the field.
const OVER_THE_FIELD: Rems = design::space::MD;

pub fn render(
    chat: &Conversation,
    room: &Room,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement {
    let pane = div()
        .id("chat-room")
        .map(|pane| match chat.fits_frame() {
            true => chat.frame_box(pane),
            false => pane.flex_1().h_full(),
        })
        .relative()
        .min_w(px(0.))
        .flex()
        .flex_col()
        .when(!chat.floats, |pane| pane.bg(theme.background))
        .text_color(theme.foreground);
    if chat.inline_post().is_some() {
        let post = timeline::list(Pane::Timeline, Rems(0.), cx, theme, ladder);
        return pane.child(post);
    }
    if let Some(root) = chat.alone() {
        let alone = super::below::alone(chat, room, root, false, cx, theme, ladder);
        let thread = Pane::Thread(root);
        return takes_files(chat, pane, thread, cx)
            .children(above(chat, cx, theme, ladder))
            .children(alone)
            .children(lit(chat, thread, theme));
    }
    let fits = chat.list_fit(Pane::Timeline).fits();
    let runs_to_the_field = !fits && !chat.linear() && chat.writes_here();
    let beneath = match runs_to_the_field {
        true => OVER_THE_FIELD,
        false if chat.floats => floating::UNDER,
        false => Rems(0.),
    };
    let find = super::find::bar(chat, cx, theme, ladder).map(IntoElement::into_any_element);
    let over_the_words = find.into_iter().chain(above(chat, cx, theme, ladder));
    let body = timeline::list(Pane::Timeline, beneath, cx, theme, ladder);
    if chat.floats {
        let words = over_the_words
            .chain([body.into_any_element()])
            .chain(super::standstill::lines(
                chat,
                Pane::Timeline,
                cx,
                theme,
                ladder,
            ))
            .chain(super::strip::strip(chat, Pane::Timeline, cx, theme, ladder));
        let words: Vec<AnyElement> = words.collect();
        let field = compose(chat, room, false, cx, theme, ladder);
        return takes_files(chat, pane, Pane::Timeline, cx)
            .children(words)
            .child(field)
            .children(lit(chat, Pane::Timeline, theme));
    }
    let foot = super::full::beside_the_bar(chat, Pane::Timeline, ladder)
        .id("chat-room-composer")
        .flex_none()
        .scrolls(chat.list_of(Pane::Timeline))
        .when(runs_to_the_field, |under| {
            under.mt(-OVER_THE_FIELD).mr(design::bar_room(ladder.touch))
        })
        .child(foot(chat, room, cx, theme, ladder));
    let above = div().flex().flex_col().children(over_the_words);
    let pane = takes_files(chat, pane, Pane::Timeline, cx)
        .when(!chat.framed, |pane| {
            pane.child(place_header(chat, room, theme, ladder))
        })
        .child(above)
        .child(body)
        .child(foot);
    let comes =
        (room.is_first_read()).then(|| design::comes_whole("chat-room-comes", theme.background));
    pane.children(lit(chat, Pane::Timeline, theme))
        .children(comes)
}

fn above(
    chat: &Conversation,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let session = session_unread(chat, theme).map(IntoElement::into_any_element);
    let names = names_unread(chat, cx, theme, ladder).map(IntoElement::into_any_element);
    let notice = notice(chat, cx, theme, ladder).map(IntoElement::into_any_element);
    let copied = copied(chat, cx, theme).map(IntoElement::into_any_element);
    let stand = session.into_iter().chain(names);
    stand.chain(notice).chain(copied).collect()
}

fn names_unread(
    chat: &Conversation,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<impl IntoElement> {
    let unread = crate::heard::names_unread(chat)?;
    let again = cx.listener(|chat, _: &ClickEvent, _window, cx| chat.read_names_again(cx));
    let again = button("chat-names-again", words::TRY_AGAIN, ladder, theme, again);
    Some(stands("chat-names-unread", unread, theme).child(again))
}

fn session_unread(chat: &Conversation, theme: &Theme) -> Option<Stateful<Div>> {
    let why = chat.session_unread.as_deref()?;
    let said = words::unreadable_session(why);
    Some(stands("chat-session-unread", said, theme))
}

/// A line that takes its own room for as long as what it says is so.
fn stands(id: &'static str, said: String, theme: &Theme) -> Stateful<Div> {
    div()
        .id(id)
        .mx(design::space::MD)
        .my(design::space::SM)
        .p(design::space::SM)
        .bg(theme.warning_soft)
        .text_color(theme.warning)
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(div().flex_1().min_w_0().child(said))
}

fn notice(
    chat: &Conversation,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<impl IntoElement> {
    if chat.notice.is_empty() {
        return None;
    }
    let dismiss = cx.listener(|chat, _: &(), _window, cx| {
        chat.notice.clear();
        cx.notify();
    });
    let said = chat.notice.clone();
    let line = |put_away: design::PutAway| {
        div()
            .mx(design::space::MD)
            .my(design::space::SM)
            .p(design::space::SM)
            .bg(theme.danger_soft)
            .text_color(theme.danger)
            .flex()
            .items_center()
            .gap(design::space::SM)
            .child(div().flex_1().min_w_0().child(chat.notice.clone()))
            .child(button(
                "chat-room-notice-dismiss",
                words::DISMISS,
                ladder,
                theme,
                put_away,
            ))
    };
    let over = design::goes_over_content("chat-room-notice", said, theme, dismiss, line);
    Some(over)
}

fn copied(chat: &Conversation, cx: &App, theme: &Theme) -> Option<impl IntoElement> {
    let answered = chat.answers.of(COPIED, cx)?;
    let line = div()
        .id("chat-room-copied")
        .mx(design::space::MD)
        .my(design::space::SM)
        .px(design::space::SM)
        .h(design::size::CONTROL)
        .border_1()
        .border_color(theme.border)
        .bg(theme.surface)
        .text_type(design::text::SECONDARY)
        .text_color(theme.muted)
        .flex()
        .items_center()
        .child(chat.copied.clone());
    design::done_line(chat.copied.clone(), answered, line, theme)
}

fn foot(
    chat: &Conversation,
    room: &Room,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let unanswered = super::standstill::lines(chat, Pane::Timeline, cx, theme, ladder);
    let under_way = super::strip::strip(chat, Pane::Timeline, cx, theme, ladder);
    if chat.inline {
        let foot = div().children(unanswered).children(under_way);
        return super::full::in_column(chat, foot.into_any_element());
    }
    let compose = compose(chat, room, under_way.is_some(), cx, theme, ladder);
    let foot = div().id("chat-room-foot").children(unanswered);
    let foot = match under_way {
        Some(under_way) => {
            let foot = foot.bg(theme.background);
            keeps_the_pointer(chat, foot, Pane::Timeline, cx).child(under_way)
        }
        None => foot,
    };
    super::full::in_column(chat, foot.child(compose).into_any_element())
}

fn compose(
    chat: &Conversation,
    room: &Room,
    is_under_a_line: bool,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let target = Target::to(room, None);
    if let Some(gate) = chat.write_gate_to(&target) {
        let notice = write_gate(&gate, Pane::Timeline, cx, theme, ladder);
        let notice = over_what_is_written(chat, &target, notice, cx, theme, ladder);
        let notice = chat.with_close(notice, cx, ladder);
        return match chat.floats {
            true => floating::notices_row(chat, notice, theme).into_any_element(),
            false => notice,
        };
    }
    let editable = chat.session.connected;
    let field = composer(target, &chat.composer_hint(room), editable, cx);
    if chat.floats {
        let field = chat.with_close(field, cx, ladder);
        let around = (design::size::CONTROL, Some(floating::CLEAR));
        let row = floating::fields_row(chat, field, around, theme);
        let row = div().id("chat-room-compose").flex_none().child(row);
        return keeps_the_pointer(chat, row, Pane::Timeline, cx).into_any_element();
    }
    let field = div().shadow_md().bg(theme.background).child(field);
    let compose = div()
        .id("chat-room-compose")
        .pt(OVER_THE_FIELD)
        .pb(design::space::MD)
        .px(super::full::edge_or(
            chat,
            Pane::Timeline,
            design::space::MD,
        ))
        .when(is_under_a_line, |compose| compose.pt(design::space::HAIR));
    keeps_the_pointer(chat, compose, Pane::Timeline, cx)
        .child(chat.with_close(field, cx, ladder))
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
    gate: &Gate,
    pane: Pane,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    if gate.is_silent() {
        return div().into_any_element();
    }
    let why = words::gate(gate);
    let (refusal_id, unlock_id) = match pane {
        Pane::Timeline => ("chat-room-write-refusal", "chat-room-unlock"),
        Pane::Thread(_) => ("chat-thread-write-refusal", "chat-thread-unlock"),
    };
    let mut notice = div()
        .id(refusal_id)
        .mx(design::space::MD)
        .my(design::space::SM)
        .p(design::space::MD)
        .bg(match gate {
            Gate::Closed | Gate::Sealed | Gate::NoThreads => theme.surface,
            Gate::Nobody(_) | Gate::Opening => theme.warning_soft,
        })
        .text_color(theme.muted)
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(div().flex_1().min_w_0().child(why));
    if let Some(said) = gate.way(cx) {
        let open = cx.listener(|_, _: &ClickEvent, _window, cx| {
            cx.host().notify::<HostShow>(Place::Account);
        });
        notice = notice.child(button(unlock_id, said, ladder, theme, open));
    }
    notice.into_any_element()
}

pub(super) fn over_what_is_written(
    chat: &Conversation,
    target: &Target,
    notice: AnyElement,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let key = target.key();
    let gate = chat.write_gate_to(target);
    let takes_no_more = matches!(gate, Some(Gate::Closed | Gate::NoThreads));
    let draft = chat.drafts.get(&key).filter(|_| takes_no_more);
    let written = draft.map(|draft| draft.field.text());
    let Some(written) = written.filter(|written| !written.trim().is_empty()) else {
        return notice;
    };
    let copied = written.clone();
    let copy_id = format!("{key}/copy-written");
    let answer = chat.answers.of(&copy_id, cx);
    let control = copy_id.clone();
    let copy = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
        chat.copy_code(copied.clone(), &control, cx);
    });
    let written = div()
        .id(ElementId::Name(format!("{key}/written").into()))
        .mx(design::space::MD)
        .mb(design::space::SM)
        .p(design::space::MD)
        .border_1()
        .border_color(theme.border)
        .flex()
        .items_end()
        .gap(design::space::SM)
        .child(
            div()
                .id(ElementId::Name(format!("{key}/written-words").into()))
                .flex_1()
                .min_w_0()
                .max_h(WRITTEN_AT_MOST)
                .overflow_y_scroll()
                .child(written),
        )
        .child(
            button(copy_id, words::COPY, ladder, theme, copy).result(words::WRITTEN_COPIED, answer),
        );
    div()
        .flex_none()
        .child(notice)
        .child(written)
        .into_any_element()
}

/// The composer of `target`, kept until the conversation or its draft moves: a key press draws it
/// again and nothing beside it.
pub fn composer(
    target: Target,
    hint: &str,
    editable: bool,
    cx: &mut Context<Conversation>,
) -> view::Memo {
    let hint = hint.to_owned();
    let id = ElementId::Name(format!("{}/box", target.key()).into());
    cx.part(id, move |chat, _, cx| {
        composed(chat, target.clone(), &hint, editable, cx)
    })
}

fn composed(
    chat: &Conversation,
    target: Target,
    hint: &str,
    editable: bool,
    cx: &mut Context<Conversation>,
) -> AnyElement {
    let key = target.key();
    let held_draft = chat.drafts.get(&key).expect("seated before the frame");
    let draft = &*held_draft;
    let choices = draft.typed().map_or_else(Vec::new, |(sigil, typed)| {
        chat.naming_choices(sigil, &typed)
    });
    let commit = match target {
        Target::Post { .. } => Commit::Send,
        Target::Edit { .. } => Commit::Save {
            cancel: Box::new(cx.listener(|chat, _: &ClickEvent, _, cx| {
                chat.close_menu();
                cx.notify();
            })),
        },
    };
    let offers_channel = matches!(
        target,
        Target::Post {
            thread: Some(_),
            ..
        }
    );
    let (theme, ladder) = (*cx.global::<Theme>(), &chat.layout.ladder);
    let mic = super::voice::tool(chat, &target, draft, cx, &theme);
    let pieces = crate::composer::Pieces {
        ladder: *ladder,
        share: chat.share(chat.written_in(&target)),
        up_to_messages: editable && chat.up_to_messages(&target, draft),
        shows: chat.shows_of(draft),
        chips: super::voice::chips(chat, &target, draft, cx, &theme, ladder),
        strip: super::voice::strip(chat, &target, draft, cx, &theme, ladder),
        tools: mic.into_iter().collect(),
        tokens: super::pill::pills(chat, draft, &theme, ladder),
        seen: chat.picture_up().map(|up| up.place()),
        is_bare: chat.floats,
    };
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
        &label,
        hint,
        commit,
        editable,
        offers_channel,
        &choices,
        &|file| chat.files().picture(file),
        pieces,
        cx,
        move |chat, event, window, cx| chat.composer(target.clone(), event, window, cx),
    )
    .into_any_element()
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
    let bar = div()
        .id("chat-selection-bar")
        .flex()
        .items_center()
        .gap(design::space::SM)
        .p(design::space::SM)
        .bg(theme.accent_soft);
    keeps_the_pointer(chat, bar, Pane::Timeline, cx)
        .child(div().flex_1().child(say!(messages_selected, count)))
        .child(button(
            "chat-selection-copy",
            say!(copy),
            ladder,
            theme,
            copy,
        ))
        .into_any_element()
}
