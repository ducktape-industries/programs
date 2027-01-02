//! Native GPUI message lists. The room and thread use native variable-height lists;
//! callbacks still call the root view's existing message operations.

use std::rc::Rc;

use view::list as gpui_list;
use view::prelude::*;

use crate::heard;
use crate::listing::{Listing, OverTheFirst, Stands, day_opened, row_of};
use crate::message::{Begins, ChatMessage};
use crate::shortcuts::{COPIES, DELETE, EDIT, TAKES_MORE, THREAD, takes_to};
use crate::state::{Cursor, Spot};
use crate::tagged::Filter;
use crate::ui::dropped::keeps_the_pointer;
use crate::ui::room::selection_bar;
use crate::ui::{floating, full, message, quiet};
use crate::words;
use crate::{Conversation, Mode, Pane};
use view::design::Ladder;
use view::{Div, Rems, Stateful};

use super::columns::Head;

pub(crate) const MESSAGE_LIST: &str = "chat-message-list";

/// A pane's messages: the room's timeline or the open thread. Around the
/// list: paging older, the copy range's bar, the way back to the latest
/// message, and the edit field, which a thread hung below its message holds under its replies instead.
/// Kept until the conversation, or the thread it reads, moves.
pub fn list(
    pane: Pane,
    beneath: Rems,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> view::Memo {
    let (theme, ladder) = (*theme, *ladder);
    cx.part(id(pane), move |chat, _, cx| {
        drawn(chat, pane, beneath, cx, &theme, &ladder)
    })
}

fn id(pane: Pane) -> &'static str {
    match pane {
        Pane::Timeline => "chat-timeline",
        Pane::Thread(_) => "chat-thread-messages",
    }
}

fn drawn(
    chat: &Conversation,
    pane: Pane,
    beneath: Rems,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> view::Stateful<Div> {
    let fits = chat.list_fit(pane).fits();
    let content = div()
        .id(id(pane))
        .relative()
        .children(heard::told(chat, pane, cx))
        .when(fits, |el| el.flex_initial())
        .when(!fits, |el| el.flex_1())
        .min_h(px(0.))
        .flex()
        .flex_col();
    let listing = chat.listing(pane);
    let nothing = match &listing {
        Some(_) => None,
        None => nothing_yet(chat, pane, cx, theme, ladder),
    };
    if let Some(nothing) = nothing {
        let is_told_elsewhere =
            super::strip::stands(chat) || crate::working::is_told_above(chat, pane);
        let end = match is_told_elsewhere {
            true => None,
            false => {
                let edge = design::space::LG;
                Some(crate::working::draw_end(pane, edge, theme, ladder, cx))
            }
        };
        return content.pb(beneath).child(nothing).children(end);
    }
    let timeline = pane == Pane::Timeline;
    let selecting = timeline && chat.takes(pane);
    let inset = match selecting {
        true => Rems(0.),
        false => beneath,
    };
    let edits_in_its_box = chat.hangs(pane);
    let unseen = chat.is_laid_unseen(pane);
    let over = unseen.then(|| super::placeholders::messages(chat, pane, theme, ladder));
    content
        .when(selecting, |el| el.pb(beneath))
        .when_some(listing, |el, listing| {
            el.child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .when(fits, |el| el.flex_initial())
                    .when(!fits, |el| el.flex_1())
                    .min_h(px(0.))
                    .child(rows(chat, pane, listing, inset, cx, theme, ladder))
                    .when(timeline && chat.floats, |el| {
                        el.child(floating::fades_out(theme, ladder))
                    })
                    .when_some(
                        jump_to_latest(chat, pane, inset, cx, theme, ladder),
                        |el, jump| el.child(jump),
                    )
                    .when(timeline, |el| el.children(older(chat, cx, theme, ladder))),
            )
        })
        .when(selecting, |el| {
            let bar = selection_bar(chat, cx, theme, ladder).into_any_element();
            el.child(in_their_column(chat, pane, bar, ladder))
        })
        .when(!edits_in_its_box, |el| {
            el.child(edited(chat, pane, inset, cx, theme, ladder))
        })
        .children(over.map(|over| over.pb(beneath)))
}

/// The field a message of `pane` is edited in, under its rows. It unfolds under rows that rest at their
/// end, which go up with it, and is there at once under others.
pub(super) fn edited(
    chat: &Conversation,
    pane: Pane,
    inset: Rems,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let editing = super::menu::editing(chat, pane, cx);
    let editing = editing.map(|field| in_their_column(chat, pane, field, ladder));
    let drawn = chat.drawn(pane);
    let goes_up_with_it = (drawn.borrow().listing.as_ref()).is_none_or(Listing::rests_at_its_end);
    let edited = div().id("edited").w_full();
    let edited = match (goes_up_with_it, editing) {
        (true, Some(field)) => edited.motion(design::folds()).child(field),
        (true, None) => edited.motion(design::stands_as_tall()),
        (false, editing) => edited.children(editing),
    };
    let edited = edited.flex_none().relative().bottom(inset);
    edited.when(!chat.floats, |edited| edited.bg(theme.background))
}

/// What stands under the rows of `pane`, in the column their words run down.
fn in_their_column(chat: &Conversation, pane: Pane, drawn: AnyElement, ladder: &Ladder) -> Div {
    full::beside_the_bar(chat, pane, ladder).child(full::in_column(chat, drawn))
}

fn nothing_yet(
    chat: &Conversation,
    pane: Pane,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let room = chat.room.as_ref()?;
    if let Some(filter) = room.filter.as_ref().filter(|_| pane == Pane::Timeline) {
        return Some(filtered_nothing(chat, filter, pane, theme, ladder));
    }
    if let Some(game) = chat.game(pane) {
        return Some(away(game, ladder).into_any_element());
    }
    let thread = pane.root().and_then(|root| room.threads.get(root));
    let rows = match pane {
        Pane::Timeline => Some(&room.messages),
        Pane::Thread(_) => thread.as_ref().map(|thread| &thread.replies),
    };
    let has_none = thread
        .as_ref()
        .is_some_and(|thread| thread.has_no_replies());
    let is_loading = !has_none && rows.is_some_and(|rows| matches!(rows, Loadable::Loading(_)));
    let is_on_its_way = is_loading || chat.has_yet_to_show_a_row(pane) || chat.opens_first(pane);
    let is_a_card = pane == Pane::Timeline && chat.inline_post().is_some();
    let is_a_card_of_nothing = is_a_card && is_on_its_way;
    if is_a_card_of_nothing {
        return Some(super::placeholders::card().into_any_element());
    }
    if is_on_its_way {
        return Some(super::placeholders::messages(chat, pane, theme, ladder).into_any_element());
    }
    if let Some(refusal) = rows.and_then(Loadable::failed) {
        let retry = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
            cx.notify();
            chat.retry_read(pane, cx)
        });
        let why = design::sentence(refusal);
        let refused = design::refused("chat-messages", why, ladder, theme, retry);
        return Some(refused.into_any_element());
    }
    match pane {
        Pane::Thread(_) => Some(no_replies(chat, pane, theme).into_any_element()),
        Pane::Timeline if is_a_card => Some(gone(theme).into_any_element()),
        Pane::Timeline => super::unspoken::scene(chat, pane, theme, ladder),
    }
}

pub(super) fn away(game: Entity<hurdle_view::Hurdles>, ladder: &Ladder) -> Stateful<Div> {
    let from_side_to_side = div()
        .id("chat-away-game")
        .mr(-design::bar_room(ladder.touch));
    div()
        .id("chat-away")
        .flex_1()
        .min_h(px(0.))
        .flex()
        .flex_col()
        .overflow_y_scroll()
        .child(from_side_to_side.flex_none().my_auto().child(game))
}

fn older(
    chat: &Conversation,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    if !chat.older_loading() {
        return older_unread(chat, cx, theme, ladder);
    }
    let label = div()
        .id("chat-load-older")
        .px(design::space::SM)
        .bg(theme.background)
        .text_color(theme.muted)
        .flex()
        .items_center()
        .child(design::reading("reading", words::LOADING_OLDER, theme));
    Some(at_the_head(label))
}

/// Why the messages before these were not read, where they would come in. It stays, since the way to
/// them ends there until they are asked for again.
fn older_unread(
    chat: &Conversation,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let why = heard::older_unread(chat)?;
    let again = cx.listener(|chat, _: &ClickEvent, _window, cx| chat.reads_older_again(cx));
    let again = design::button("chat-older-again", words::TRY_AGAIN, ladder, theme, again);
    let line = div()
        .id("chat-older-failed")
        .max_w_full()
        .pl(design::space::SM)
        .bg(theme.background)
        .text_color(theme.muted)
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(div().min_w_0().child(why))
        .child(again.small());
    Some(at_the_head(line))
}

fn at_the_head(line: Stateful<Div>) -> AnyElement {
    div()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .flex()
        .justify_center()
        .p(design::space::SM)
        .child(line)
        .into_any_element()
}

pub(crate) fn grid_id(chat: &Conversation, pane: Pane) -> ElementId {
    match pane {
        Pane::Timeline => MESSAGE_LIST.into(),
        Pane::Thread(root) if chat.hangs(pane) => {
            ElementId::Name(format!("chat-thread-list-{root}").into())
        }
        Pane::Thread(_) => "chat-thread-list".into(),
    }
}

pub(super) fn grid(
    chat: &Conversation,
    pane: Pane,
    messages: &Rc<[ChatMessage]>,
    groups: &std::collections::BTreeMap<String, crate::bursts::Burst>,
    reveal: impl Fn(usize) + 'static,
    cx: &mut Context<Conversation>,
) -> (Stateful<Div>, Option<String>, usize, design::Items) {
    let cursor = chat.cursor(pane);
    let at = cursor
        .id
        .as_ref()
        .and_then(|id| messages.iter().position(|message| &message.id == id))
        .unwrap_or(messages.len().saturating_sub(1));
    let active_id = messages.get(at).map(|message| message.id.clone());
    let cell = cursor.cell;
    let moved_to = messages.clone();
    let pressed = messages.clone();
    let cell_row = active_id.clone();
    let pressed_groups = groups.clone();
    let stepped = messages.clone();
    let stepped_groups = groups.clone();
    let pressed_row = active_id.clone();
    let reveal = Rc::new(reveal);
    let reaches = reveal.clone();
    let taken = messages.clone();
    let composite = design::composite(grid_id(chat, pane), Role::Grid, full::held_in(pane))
        .active(at, messages.len())
        .cells(cell)
        .on_move(cx.processor(move |chat, index: usize, _, cx| {
            chat.let_go();
            chat.set_cursor(pane, Cursor::on(moved_to[index].id.clone()));
            reveal(index);
            cx.notify();
        }))
        .on_move_cell(cx.processor(move |chat, step: design::CellStep, _, cx| {
            let cursor = chat.cursor(pane);
            let row = cursor.id.as_ref().or(cell_row.as_ref());
            let message = stepped.iter().find(|message| Some(&message.id) == row);
            let folded = |message: &&ChatMessage| {
                let burst = stepped_groups.get(&message.id);
                burst.is_some_and(|burst| !burst.expanded)
            };
            let last = message
                .filter(|message| !folded(message))
                .map_or(0, |message| message::controls(chat, message, pane).len());
            let cell = step.land(cursor.cell, last);
            chat.set_cursor(pane, Cursor { cell, ..cursor });
            cx.notify();
        }))
        .on_press(cx.listener(move |chat, press: &design::Press, window, cx| {
            let message = &pressed[press.index];
            let from = chat.layout.pressed_by(&press.click);
            if pressed_groups
                .get(&message.id)
                .is_some_and(|burst| !burst.expanded)
            {
                let opens = chat.toggle_burst(pane, &message.id, cx);
                chat.stands_as_it_opens(opens, from, window);
                return;
            }
            let (id, seq) = (message.id.clone(), message.seq);
            let control = match press.cell.unwrap_or(chat.cursor(pane).cell) {
                0 => None,
                cell if pressed_row.as_ref() == Some(&id) => {
                    let controls = message::controls(chat, message, pane);
                    Some(controls.get(cell - 1).cloned())
                }
                _ => Some(None),
            };
            cx.notify();
            match control {
                None => chat.press_message(pane, seq, &press.click),
                Some(Some(control)) => chat.act((pane, seq), control, from, window, cx),
                Some(None) => {}
            }
        }));
    let items = composite.items();
    let grid = (composite.build()).aria_description(words::SHOWS_ITS_ACTIONS);
    let grid = chat.holding(pane, messages.len(), grid);
    let asked = messages
        .get(at)
        .filter(|message| !message.pending && !message.deleted)
        .map(|message| message.seq);
    let active = messages.get(at).map(|message| message.seq);
    let thread_at = messages
        .get(at)
        .filter(|message| groups.get(&message.id).is_none_or(|burst| burst.expanded))
        .map(|message| message.seq);
    let keys = cx.listener(move |chat, event: &KeyDownEvent, window, cx| {
        if window.key_from_inside() {
            return;
        }
        let on = chat.cursor(pane).id;
        let from = on.and_then(|on| taken.iter().position(|message| message.id == on));
        let from = from.unwrap_or(at);
        if let Some(to) = takes_to(&event.keystroke, from, taken.len()) {
            chat.take_to(pane, taken[from].seq, taken[to].seq);
            chat.set_cursor(pane, Cursor::on(taken[to].id.clone()));
            reaches(to);
            cx.notify();
            return;
        }
        let copies = chat.takes(pane) && window.is_key(&event.keystroke, COPIES);
        if copies {
            chat.copy_range(cx);
            cx.notify();
            return;
        }
        let Some(seq) = asked.filter(|_| design::asks_for_menu(&event.keystroke)) else {
            return;
        };
        chat.open_menu(pane, seq, Mode::More, Spot::Keys, window, cx);
        cx.notify();
    });
    let own = |mode: Mode| {
        cx.listener(move |chat, _: &KeyDownEvent, window, cx| {
            let messages = chat.messages(pane);
            let own = chat
                .message_under_keys(pane, &messages, active)
                .and_then(|message| chat.own_message(pane, message));
            let Some(own) = own.filter(|own| own.offers(mode)) else {
                return;
            };
            chat.open_menu(pane, own.seq, mode, Spot::Keys, window, cx);
            cx.notify();
        })
    };
    let reply = cx.listener(move |chat, _: &KeyDownEvent, _, cx| {
        let messages = chat.messages(pane);
        if let Some(message) = chat.message_under_keys(pane, &messages, thread_at) {
            chat.reply_by_key(pane, message.seq, cx);
        }
    });
    let grid = grid.when(chat.editing().is_none(), |grid| {
        grid.on_own_shortcut(EDIT, own(Mode::Editing))
            .on_own_shortcut(DELETE, own(Mode::Delete))
            .when(pane == Pane::Timeline, |grid| {
                grid.on_own_shortcut(THREAD, reply)
            })
    });
    let copies = chat.takes(pane).then_some(COPIES);
    let grid = grid.consumes_own_keys(TAKES_MORE.into_iter().chain(copies));
    (grid.on_key_down(keys), active_id, cell, items)
}

fn rows(
    chat: &Conversation,
    pane: Pane,
    listing: Listing,
    inset: Rems,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement {
    let ladder = *ladder;
    let fit = chat.list_fit(pane);
    let (cap, fits) = (fit.cap(), fit.fits());
    let sizing = match fits {
        true => ListSizingBehavior::Infer,
        false => ListSizingBehavior::Auto,
    };
    chat.drawn(pane).borrow_mut().stands(cx);
    let lead = listing.lead();
    let Listing {
        messages,
        places,
        groups,
        shape,
        over_the_first,
        bare,
        state,
        unread,
        answering,
        activity,
        busy,
        held_draft,
    } = listing;
    let reveal = {
        let (state, places) = (state.clone(), places.clone());
        move |at: usize| {
            if let Some(row) = row_of(at, &places) {
                state.scroll_to_reveal_item(lead + row);
            }
        }
    };
    let (grid, active_id, cell, items) = grid(chat, pane, &messages, &groups, reveal, cx);
    let theme = *theme;
    let shared = message::Shared::of(chat);
    let item = move |chat: &mut Conversation,
                     index: usize,
                     cx: &mut Context<Conversation>|
          -> AnyElement {
        if let Some(first) = over_the_first.as_ref().filter(|_| index == 0) {
            return match first {
                OverTheFirst::Intro(text) => intro_row(text, &theme).into_any_element(),
                OverTheFirst::Clear => floating::over_the_oldest().into_any_element(),
            };
        }
        let row = index - lead;
        let look = (&theme, &ladder);
        let stands = (row, row + 1 == places.len());
        let at = match places.get(row) {
            Some(Stands::Message(at)) => *at,
            Some(Stands::Closing(closing)) => {
                let place = crate::message::place_key(&closing.id);
                let drawn = super::dust::its_place(place).into_any_element();
                return crate::listing::edged(chat, pane, stands, &closing.id, drawn, cx, look);
            }
            Some(Stands::Hosted(supplied)) => {
                let drawn = super::hosted::line(chat, supplied, cx, &theme, &ladder);
                let edge = full::edge_or(chat, pane, design::space::MD);
                let key = crate::hosted::key(supplied);
                let day = day_opened(&places, &messages, row, chat.today)
                    .map(|day| day_marker(&key, day, edge, &theme).into_any_element());
                let drawn = marked(drawn, day.into_iter().collect());
                return crate::listing::edged(chat, pane, stands, &key, drawn, cx, look);
            }
            None => messages.len() + row - places.len(),
        };
        let Some(message) = messages.get(at).cloned() else {
            let after = at - messages.len();
            if bare && after == 0 {
                return no_replies(chat, pane, &theme).into_any_element();
            }
            if chat.floats {
                return div().into_any_element();
            }
            let activity_at = activity.then_some(answering.len());
            return match answering.get(after - usize::from(bare)) {
                Some(draft) => {
                    let seen: &Conversation = chat;
                    let held = held_draft.as_ref().filter(|h| h.principal == draft.author);
                    let held = held.map(|_| super::answering::hold(seen, pane, None, look, cx));
                    let worn = Head::of(seen, pane, &ladder);
                    let face = message::still_face(seen, &draft.author, worn.face, &theme);
                    let (head, gap) = match seen.full_width {
                        true => {
                            let head = super::answering::Head {
                                face,
                                name: worn.name,
                                least_height: worn.height(&ladder),
                                told: worn.told,
                            };
                            (head, design::space::SM)
                        }
                        false => {
                            let head = super::answering::Head::beside_the_words(face, worn.name);
                            (head, design::space::MD)
                        }
                    };
                    let edge = full::edge_or(seen, pane, design::space::LG);
                    let frame = |row: Stateful<Div>| row.px(edge).gap(gap);
                    super::answering::row(seen, draft, look, frame, head, held)
                }
                None if activity_at == Some(after - usize::from(bare)) => {
                    crate::working::draw_end(pane, design::space::LG, &theme, &ladder, cx)
                }
                None => match &busy {
                    Some(holder) => {
                        let frame = |row: Stateful<Div>| row.px(design::space::LG);
                        super::answering::busy(chat, pane, holder, (&theme, &ladder), frame, cx)
                    }
                    None => div().into_any_element(),
                },
            };
        };
        let group = groups.get(&message.id).cloned();
        let day = day_opened(&places, &messages, row, chat.today);
        let unread = unread == Some(message.seq);
        let edge = full::edge_or(chat, pane, design::space::MD);
        let said_first = heard::over(&message, day.as_deref(), unread);
        let day = day.map(|day| match chat.hangs(pane) {
            true => super::below::day(chat, &message, pane, day, &theme, &ladder),
            false => day_marker(&message.id, day, edge, &theme).into_any_element(),
        });
        let marks = match chat.floats {
            true => Vec::new(),
            false => marks(&message, day, unread, edge, &theme),
        };
        let over = match marks.is_empty() {
            true => full::parting(chat, &message, pane, &theme)
                .into_iter()
                .collect(),
            false => marks,
        };
        let active = (active_id.as_ref() == Some(&message.id)).then_some(cell);
        if let Some(burst) = group.as_ref().filter(|burst| !burst.expanded) {
            let id = message.id.clone();
            let folded = super::bursts::said(burst);
            let row = super::bursts::row(pane, burst.clone(), None, cx, &theme, &ladder);
            let row = div()
                .id(format!("chat-message-{id}-row"))
                .role(Role::Row)
                .map(|row| chat.placed(pane, at, row))
                .w_full()
                .flex()
                .flex_col()
                .children(over)
                .child(
                    design::item(
                        div().id(format!("chat-message-{id}")).child(row),
                        Role::GridCell,
                        active.is_some(),
                    )
                    .aria_label(folded)
                    .aria_expanded(false)
                    .on_click(items.click(at)),
                )
                .into_any_element();
            return crate::listing::edged(chat, pane, stands, &id, row, cx, look);
        }
        let heard = heard::line(chat, pane, &message, said_first);
        let deps = message::RowDeps {
            seen: message::Seen::of(chat, pane, &message, cx),
            message: message.clone(),
            pane,
            active,
            shared: shared.clone(),
            ladder,
            works_elsewhere: crate::worn::works_elsewhere(chat, pane, &message),
            heard: Some(heard.clone()),
        };
        let id = message.id.clone();
        let shown = message.clone();
        let row = format!("chat-message-{id}-drawn");
        let body = cx.memo(row, deps, move |chat, _, cx| {
            let worn = crate::worn::worn(chat, pane, &message, cx);
            let of = (active, worn, heard.clone());
            message::card(chat, message.clone(), pane, of, cx, &theme, &ladder)
        });
        let body = body.by_deps_of(chat.files_held()).into_any_element();
        let row = message::row(chat, &shown, pane, at, body, cx);
        let seq = shown.seq;
        let unfolded_below = pane == Pane::Timeline;
        let thread = unfolded_below
            .then(|| super::below::thread(chat, seq, false, cx, &theme, &ladder))
            .flatten();
        let row = match thread {
            Some(thread) => super::below::wrap(chat, &shown, row, thread),
            None => row,
        };
        let row = match group {
            Some(burst) => super::bursts::row(pane, burst, Some(row), cx, &theme, &ladder),
            None => row,
        };
        let drawn = marked(row, over);
        let drawn = super::dust::in_its_place(crate::message::place_key(&id), drawn);
        let drawn = drawn.into_any_element();
        crate::listing::edged(chat, pane, stands, &id, drawn, cx, look)
    };
    let list = gpui_list(
        shape.id(),
        state,
        cx.processor(move |chat, index: usize, _window, cx| {
            let drawn = item(chat, index, cx);
            full::in_column(chat, drawn)
        }),
    )
    .with_sizing_behavior(sizing)
    .when(fits, |list| list.flex_initial())
    .when(!fits, |list| list.flex_1())
    .min_h(px(0.))
    .w_full()
    .pb(inset);
    let list = crate::threads_open::capped(list, cap);
    let grid = grid.flex().flex_col();
    let grid = match fits {
        true => grid.flex_initial(),
        false => grid.flex_1(),
    };
    grid.min_h(px(0.)).child(list)
}

fn marks(
    message: &ChatMessage,
    day: Option<AnyElement>,
    unread: bool,
    edge: Rems,
    theme: &Theme,
) -> Vec<AnyElement> {
    let (id, took) = (message.id.as_str(), message.took);
    let mark = |took, part, mark| message::taken(took, (id, part), (Rems(0.), Rems(0.)), mark);
    let begins = message.begins;
    let begins = begins.map(|begins| begins_marker(id, begins, edge, theme).into_any_element());
    let unread = unread.then(|| unread_marker(edge, theme).into_any_element());
    let day = day.map(|day| mark(took.day, "day", day));
    let begins = begins.map(|begins| mark(took.begins, "begins", begins));
    let unread = unread.map(|unread| mark(took.unread, "unread", unread));
    day.into_iter().chain(begins).chain(unread).collect()
}

fn marked(row: AnyElement, marks: Vec<AnyElement>) -> AnyElement {
    if marks.is_empty() {
        return row;
    }
    div()
        .w_full()
        .flex()
        .flex_col()
        .children(marks)
        .child(row)
        .into_any_element()
}

fn jump_to_latest(
    chat: &Conversation,
    pane: Pane,
    inset: Rems,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let goes_to = chat.latest_at(pane)?;
    let (id, button) = match pane {
        Pane::Timeline => ("chat-jump-latest", "chat-jump-latest-button"),
        Pane::Thread(_) => ("chat-thread-jump-latest", "chat-thread-jump-latest-button"),
    };
    let latest = cx.listener(move |chat, _: &ClickEvent, _, cx| chat.press_latest(pane, cx));
    let [says, name] = words::latest(chat.new_to_the_reader(goes_to));
    let jump = div()
        .id(id)
        .absolute()
        .left_0()
        .right_0()
        .bottom(inset)
        .pb(design::space::MD)
        .flex()
        .justify_center()
        .child(
            keeps_the_pointer(chat, div().id("over-the-rows"), pane, cx)
                .bg(theme.background)
                .shadow_lg()
                .child(super::button(button, says, ladder, theme, latest).named(name)),
        );
    Some(jump.into_any_element())
}

fn day_marker(id: &str, day: String, edge: Rems, theme: &Theme) -> impl IntoElement {
    let rule = || div().h(px(1.)).flex_1().bg(theme.border);
    div()
        .id(format!("chat-day-{id}"))
        .flex()
        .items_center()
        .gap(design::space::SM)
        .px(edge)
        .py(design::space::XXS)
        .text_type(design::text::SECONDARY)
        .text_color(theme.muted)
        .child(rule())
        .child(day)
        .child(rule())
}

fn begins_marker(id: &str, begins: Begins, edge: Rems, theme: &Theme) -> impl IntoElement {
    let rule = || div().h(px(1.)).flex_1().bg(theme.border);
    let line = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(rule())
        .child(begins.title())
        .child(rule());
    div()
        .id(format!("chat-{}-{id}", begins.key()))
        .flex()
        .flex_col()
        .px(edge)
        .py(design::space::XXS)
        .text_type(design::text::SECONDARY)
        .text_color(theme.muted)
        .text_center()
        .child(line)
        .child(begins.caption())
}

fn unread_marker(edge: Rems, theme: &Theme) -> impl IntoElement {
    div()
        .id("chat-unread-marker")
        .flex()
        .items_center()
        .gap(design::space::SM)
        .px(edge)
        .py(design::space::XXS)
        .text_type(design::text::SECONDARY)
        .text_color(theme.accent_foreground)
        .child(div().h(px(1.)).flex_1().bg(theme.accent))
        .child(words::NEW_MESSAGES)
}

fn intro_row(text: &str, theme: &Theme) -> impl IntoElement {
    div()
        .id("chat-timeline-intro")
        .px(design::space::XL)
        .pt(design::space::XL)
        .pb(design::space::MD)
        .text_type(design::text::SECONDARY)
        .text_color(theme.muted)
        .child(text.to_owned())
}

fn filtered_nothing(
    chat: &Conversation,
    filter: &Filter,
    pane: Pane,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    if filter.pages.is_loading() {
        return super::placeholders::messages(chat, pane, theme, ladder).into_any_element();
    }
    let said = match filter.pages.failed() {
        Some(refusal) => design::sentence(refusal),
        None => words::no_tagged(&filter.tag),
    };
    quiet(said, theme)
        .id("chat-filter-empty")
        .p(design::space::LG)
        .into_any_element()
}

fn gone(theme: &Theme) -> impl IntoElement {
    quiet(words::MESSAGE_DELETED, theme)
        .id("chat-message-gone")
        .p(design::space::LG)
}

fn no_replies(chat: &Conversation, pane: Pane, theme: &Theme) -> impl IntoElement {
    div()
        .id("chat-thread-no-replies")
        .px(full::edge_or(chat, pane, design::space::LG))
        .py(design::space::MD)
        .text_type(design::text::SECONDARY)
        .text_color(theme.muted)
        .child(words::NO_REPLIES)
}
