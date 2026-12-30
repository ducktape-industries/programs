//! A pane's messages (Expo `chat/[channel]/index.tsx` `Timeline`, `thread/[root].tsx`): the room's
//! newest at the foot, a day's separator, "New" over the first unread, "Latest"; a thread's root
//! over its reply count, then its replies. The first row in view pages older in (`listing::edged`).
use view::list as gpui_list;
use view::prelude::*;

use super::parts::{self, HAIRLINE, quiet};
use super::{lifted, message};
use crate::listing::{Listing, OverTheFirst, Stands, day_opened};
use crate::message::ChatMessage;
use crate::ui::columns::Head;
use crate::ui::dropped::keeps_the_pointer;
use crate::ui::{dust, floating, full};
use crate::words;
use crate::{Conversation, Pane};
use view::design::Ladder;
use view::{FontWeight, Rems};

// Kept until the conversation, or the thread it reads, moves.
pub(super) fn list(
    pane: Pane,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let (theme, ladder) = (*theme, *ladder);
    let id = match pane {
        Pane::Timeline => "chat-timeline",
        Pane::Thread(_) => "chat-thread-messages",
    };
    let list = cx.part(id, move |chat, _, cx| {
        drawn(chat, pane, id, cx, &theme, &ladder)
    });
    list.into_any_element()
}

fn drawn(
    chat: &Conversation,
    pane: Pane,
    id: &'static str,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let fits = chat.list_fit(pane).fits();
    let frame = div()
        .id(id)
        .relative()
        .when(fits, |el| el.flex_initial())
        .when(!fits, |el| el.flex_1())
        .min_h(px(0.))
        .flex()
        .flex_col()
        .children(crate::heard::told(chat, pane, cx));
    let Some(room) = &chat.room else {
        return frame.into_any_element();
    };
    let listing = chat.listing(pane);
    let is_away_over_rows = chat.game(pane).is_some() && listing.is_some();
    let nothing = match is_away_over_rows {
        true => None,
        false => nothing_yet(chat, pane, cx, theme, ladder),
    };
    if let Some(nothing) = nothing {
        return frame.child(nothing).into_any_element();
    }
    let timeline = pane == Pane::Timeline;
    let count = listing.as_ref().map_or(0, |listing| listing.messages.len());
    let list = frame.role(Role::Feed).aria_label(full::held_in(pane));
    chat.holding(pane, count, list)
        .when_some(
            room.older_failed
                .as_deref()
                .filter(|_| timeline && room.older.is_none()),
            |frame, why| {
                frame.child(quiet(
                    "chat-older-failed",
                    words::unreadable_room(why),
                    theme,
                    ladder,
                ))
            },
        )
        .children(listing.map(|listing| rows(chat, pane, listing, cx, theme, ladder)))
        .when(timeline && chat.floats, |frame| {
            frame.child(floating::fades_out(theme, ladder))
        })
        .when(timeline && chat.older_loading(), |frame| {
            let label = design::reading("chat-load-older", words::LOADING_OLDER, theme)
                .p(design::space::SM)
                .rounded_full()
                .bg(theme.background);
            frame.child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(label),
            )
        })
        .children(latest(chat, pane, cx, theme, ladder))
        .children(lifted::list_heard_after_its_rows(chat, pane, cx))
        .into_any_element()
}

fn nothing_yet(
    chat: &Conversation,
    pane: Pane,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let room = chat.room.as_ref()?;
    if let Some(state) = filtered_state(chat, pane, cx, theme, ladder) {
        return Some(state);
    }
    if let Some(game) = chat.game(pane) {
        return Some(crate::ui::timeline::away(game, ladder).into_any_element());
    }
    let thread = pane.root().and_then(|root| room.threads.get(root));
    let read = match pane {
        Pane::Timeline => Some(&room.messages),
        Pane::Thread(_) => thread.as_ref().map(|thread| &thread.replies),
    };
    let is_loading = read.is_some_and(|read| matches!(read, Loadable::Loading(_)));
    let has_nothing_to_show =
        is_loading || chat.has_yet_to_show_a_row(pane) || chat.opens_first(pane);
    let is_a_card = pane == Pane::Timeline && chat.inline_post().is_some();
    let is_a_card_of_nothing = is_a_card && has_nothing_to_show;
    if is_a_card_of_nothing {
        return Some(crate::ui::placeholders::card().into_any_element());
    }
    if has_nothing_to_show {
        let held = crate::ui::placeholders::phone_messages(chat, pane, theme, ladder);
        return Some(held.into_any_element());
    }
    if let Some(refusal) = read.and_then(Loadable::failed) {
        let retry = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
            cx.notify();
            chat.retry_read(pane, cx)
        });
        let refused = design::refused(
            "chat-messages",
            design::sentence(refusal),
            ladder,
            theme,
            retry,
        );
        return Some(refused.into_any_element());
    }
    let is_gone = is_a_card
        && chat
            .listing(pane)
            .is_none_or(|listing| listing.messages.is_empty());
    if is_gone {
        let gone = quiet("chat-message-gone", words::MESSAGE_DELETED, theme, ladder);
        return Some(gone.into_any_element());
    }
    crate::ui::unspoken::scene(chat, pane, theme, ladder)
}

fn filtered_state(
    chat: &Conversation,
    pane: Pane,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let filter = chat
        .filtered()
        .filter(|filter| pane == Pane::Timeline && filter.pages.rows().is_empty())?;
    if filter.pages.is_loading() {
        let held = crate::ui::placeholders::phone_messages(chat, pane, theme, ladder);
        return Some(held.into_any_element());
    }
    if let Some(refusal) = filter.pages.failed() {
        let retry = cx.listener(|chat, _: &ClickEvent, _window, cx| {
            cx.notify();
            chat.retry_filter(cx);
        });
        let refused = design::refused(
            "chat-filter",
            design::sentence(refusal),
            ladder,
            theme,
            retry,
        );
        return Some(refused.into_any_element());
    }
    let none = quiet(
        "chat-filter-empty",
        words::no_tagged(&filter.tag),
        theme,
        ladder,
    );
    Some(none.into_any_element())
}

fn rows(
    chat: &Conversation,
    pane: Pane,
    listing: Listing,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement {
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
        among_agents,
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
    let (theme, ladder) = (*theme, *ladder);
    let shared = crate::ui::message::Shared::of(chat);
    let list = gpui_list(
        shape.id(),
        state,
        cx.processor(move |chat, index: usize, _window, cx| {
            if let Some(first) = over_the_first.as_ref().filter(|_| index == 0) {
                return match first {
                    OverTheFirst::Intro(intro) => {
                        let id = "chat-timeline-intro";
                        quiet(id, intro.clone(), &theme, &ladder).into_any_element()
                    }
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
                    let drawn = dust::its_place(place).into_any_element();
                    return crate::listing::edged(chat, pane, stands, &closing.id, drawn, cx, look);
                }
                Some(Stands::Hosted(supplied)) => {
                    let drawn = crate::ui::hosted::line(chat, supplied, cx, &theme, &ladder);
                    let key = crate::hosted::key(supplied);
                    let day = day_opened(&places, &messages, row, chat.today).map(|day| {
                        separator(format!("chat-day-{key}"), day, false, &theme, &ladder)
                    });
                    let drawn = under_marks(day.into_iter().collect(), drawn, None);
                    return crate::listing::edged(chat, pane, stands, &key, drawn, cx, look);
                }
                None => messages.len() + row - places.len(),
            };
            let Some(message) = messages.get(at) else {
                let after = at - messages.len();
                if bare && after == 0 {
                    return quiet("chat-thread-no-replies", words::NO_REPLIES, &theme, &ladder)
                        .into_any_element();
                }
                if chat.floats {
                    return div().into_any_element();
                }
                let activity_at = activity.then_some(answering.len());
                return match answering.get(after - usize::from(bare)) {
                    Some(draft) => {
                        let seen: &Conversation = chat;
                        let held = held_draft.as_ref().filter(|h| h.principal == draft.author);
                        let held = held.map(|holder| {
                            crate::ui::answering::hold(seen, pane, holder, None, look, cx)
                        });
                        if seen.full_width {
                            return super::full::typing(seen, draft, pane, held, look);
                        }
                        let worn = Head::of(seen, pane, &ladder);
                        let face = message::still_face(seen, &draft.author, worn.face, &theme);
                        let head = crate::ui::answering::Head::beside_the_words(face, worn.name);
                        let frame = |row: view::Stateful<view::Div>| row.px(design::space::BLOCK);
                        crate::ui::answering::row(seen, draft, look, frame, head, held)
                    }
                    None if activity_at == Some(after - usize::from(bare)) => {
                        crate::working::draw_end(pane, &theme, &ladder, cx, |row| {
                            row.px(design::space::BLOCK)
                        })
                    }
                    None => match &busy {
                        Some(holder) => {
                            let frame =
                                |row: view::Stateful<view::Div>| row.px(design::space::BLOCK);
                            crate::ui::answering::busy(
                                chat,
                                pane,
                                holder,
                                (&theme, &ladder),
                                frame,
                                cx,
                            )
                        }
                        None => div().into_any_element(),
                    },
                };
            };
            let marks = match pane {
                _ if chat.floats => Vec::new(),
                Pane::Timeline => {
                    let day = day_opened(&places, &messages, row, chat.today);
                    marks(message, day, unread, &theme, &ladder)
                }
                Pane::Thread(_) if chat.hangs(pane) => {
                    let day = day_opened(&places, &messages, row, chat.today).map(|day| {
                        let day = crate::ui::below::day(chat, message, pane, day, &theme, &ladder);
                        let (key, bare) = ((message.id.as_str(), "day"), (Rems(0.), Rems(0.)));
                        crate::ui::message::taken(message.took.day, key, bare, day)
                    });
                    day.into_iter().collect()
                }
                Pane::Thread(_) => Vec::new(),
            };
            let over = match marks.is_empty() {
                true => full::parting(chat, message, pane, &theme)
                    .into_iter()
                    .collect(),
                false => marks,
            };
            let count =
                (pane.root() == Some(message.seq)).then(|| replies(message, &theme, &ladder));
            let mut original = || {
                let heard = crate::heard::line(chat, pane, message, Vec::new());
                let row = message::row(chat, message, pane, (at, heard), &shared, cx, look);
                let thread = (pane == Pane::Timeline)
                    .then(|| crate::ui::below::thread(chat, message.seq, true, cx, &theme, &ladder))
                    .flatten();
                let row = match thread {
                    Some(thread) => crate::ui::below::wrap(chat, message, row, thread),
                    None => row,
                };
                match among_agents.contains(&message.id) {
                    true => crate::ui::bursts::beside_the_line(chat, pane, row, &theme, &ladder),
                    false => row,
                }
            };
            let row = match groups.get(&message.id).cloned() {
                Some(burst) => {
                    let original = burst.expanded.then(original);
                    crate::ui::bursts::row(chat, pane, burst, original, cx, &theme, &ladder)
                }
                None => original(),
            };
            let row = under_marks(over, row, count);
            let place = crate::message::place_key(&message.id);
            let row = dust::in_its_place(place, row).into_any_element();
            crate::listing::edged(chat, pane, stands, &message.id, row, cx, look)
        }),
    )
    .map(|list| match pane {
        Pane::Timeline if chat.floats => list.pb(floating::UNDER),
        Pane::Timeline => list.py(design::space::SM),
        Pane::Thread(_) => list.pb(design::space::LG),
    })
    .with_sizing_behavior(sizing)
    .when(fits, |list| list.flex_initial())
    .when(!fits, |list| list.flex_1())
    .min_h(px(0.))
    .w_full();
    crate::threads_open::capped(list, cap)
}

fn under_marks(marks: Vec<AnyElement>, row: AnyElement, count: Option<AnyElement>) -> AnyElement {
    let stands_alone = marks.is_empty() && count.is_none();
    if stands_alone {
        return row;
    }
    div()
        .w_full()
        .flex()
        .flex_col()
        .children(marks)
        .child(row)
        .children(count)
        .into_any_element()
}

fn marks(
    message: &ChatMessage,
    day: Option<String>,
    unread: Option<u64>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let day = day.map(|label| {
        separator(
            format!("chat-day-{}", message.id),
            label,
            false,
            theme,
            ladder,
        )
    });
    let again = message.starts_again.then(|| {
        let line = separator(
            format!("chat-again-line-{}", message.id),
            words::STARTED_AGAIN.into(),
            false,
            theme,
            ladder,
        );
        div()
            .id(format!("chat-again-{}", message.id))
            .flex()
            .flex_col()
            .text_type(ladder.caption)
            .text_color(theme.muted)
            .text_center()
            .child(line)
            .child(words::STARTED_AGAIN_CAPTION)
            .into_any_element()
    });
    let new = (unread == Some(message.seq)).then(|| {
        separator(
            "chat-unread-marker".into(),
            say!(new_since_you_read).into(),
            true,
            theme,
            ladder,
        )
    });
    let took = message.took;
    let mark = |took, part, mark| {
        let bare = (Rems(0.), Rems(0.));
        crate::ui::message::taken(took, (&message.id, part), bare, mark)
    };
    let day = day.map(|day| mark(took.day, "day", day));
    let again = again.map(|again| mark(took.again, "again", again));
    let new = new.map(|new| mark(took.unread, "unread", new));
    day.into_iter().chain(again).chain(new).collect()
}

fn separator(
    id: String,
    label: String,
    danger: bool,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let tone = match danger {
        true => theme.danger,
        false => theme.muted,
    };
    let rule = || {
        div()
            .h(HAIRLINE)
            .flex_1()
            .bg(if danger { theme.danger } else { theme.border })
    };
    div()
        .id(id)
        .when(!danger, view::Stateful::detent)
        .flex()
        .items_center()
        .gap(design::space::LG)
        .px(design::space::BLOCK)
        .py(design::space::SM)
        .text_type(ladder.caption)
        .text_color(tone)
        .child(rule())
        .child(label)
        .child(rule())
        .into_any_element()
}

fn replies(root: &ChatMessage, theme: &Theme, ladder: &Ladder) -> AnyElement {
    div()
        .id(format!("chat-message-{}-reply-separator", root.id))
        .flex()
        .items_center()
        .px(design::space::BLOCK)
        .pt(design::space::LG)
        .pb(design::space::XS)
        .border_b_1()
        .border_color(theme.border)
        .text_type(ladder.caption)
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.muted)
        .child(words::replies(root.reply_count))
        .into_any_element()
}

fn latest(
    chat: &Conversation,
    pane: Pane,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let goes_to = chat.latest_at(pane)?;
    let press = cx.listener(move |chat, _: &ClickEvent, _window, cx| chat.press_latest(pane, cx));
    let [says, name] = words::latest(chat.new_to_the_reader(goes_to));
    let latest = div()
        .absolute()
        .left_0()
        .right_0()
        .bottom(design::space::LG)
        .flex()
        .justify_center()
        .child(
            keeps_the_pointer(chat, div().id("over-the-rows"), pane, cx).child(
                parts::small_button(
                    match pane {
                        Pane::Timeline => "chat-jump-latest-button",
                        Pane::Thread(_) => "chat-thread-jump-latest-button",
                    },
                    "arrow-down",
                    says,
                    name,
                    theme,
                    ladder,
                    press,
                ),
            ),
        );
    Some(latest.into_any_element())
}
