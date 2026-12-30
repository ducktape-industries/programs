//! Shared desktop and phone discovery without media pieces.
use crate::call::Room;
use crate::entry::{Held, Intent};
use crate::{Huddle, Screen, words};
use huddle_contract::{Listed, PublicRoom};
use view::Paged;
use view::design::{Further, Kind, Ladder, Nav, PageHeader};
use view::motion::Motion;
use view::prelude::*;
use view::{AnyElement, Div, Stateful};

pub(super) fn screen(
    view: &Huddle,
    cx: &mut Context<Huddle>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    if !view.session_heard {
        return div().into_any_element();
    }
    if view.arriving.is_some() {
        return arriving(cx, ladder, theme);
    }
    let body = div()
        .id("huddle-entry-body")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .children((!view.reads_only()).then(|| start(view, cx, ladder, theme)))
        .children(active(view, cx, ladder, theme))
        .child(public(view, cx, ladder, theme))
        .children(invitations(view, cx, ladder, theme));
    match ladder.touch {
        true => design::page("huddle-entry", say!(huddles), Nav::Child, ladder, theme)
            .child(body)
            .into_any_element(),
        false => div()
            .id("huddle-entry")
            .size_full()
            .flex()
            .flex_col()
            .child(design::page_header(
                "huddle-entry-head",
                say!(huddles),
                ladder,
                theme,
            ))
            .child(body)
            .into_any_element(),
    }
}

/// On the way into a call by its link, under the header the check or the door it leads to has:
/// the huddles to browse are not what was asked for.
fn arriving(cx: &mut Context<Huddle>, ladder: &Ladder, theme: &Theme) -> AnyElement {
    let line = design::under_way("huddle-arriving-line", say!(opening_huddle), theme)
        .p(design::space::BLOCK)
        .motion(once_it_is_a_wait());
    match ladder.touch {
        true => design::page("huddle-arriving", say!(huddle), nav(cx), ladder, theme)
            .child(line)
            .into_any_element(),
        false => div()
            .id("huddle-arriving")
            .size_full()
            .flex()
            .flex_col()
            .child(header(say!(huddle), cx, theme))
            .child(line)
            .into_any_element(),
    }
}

fn once_it_is_a_wait() -> Motion {
    let mut comes = design::arrives();
    if let Some(enter) = comes.enter.as_mut() {
        enter.timing.delay_ms = WAIT_MS;
    }
    comes
}

fn prepare(
    view: &mut Huddle,
    intent: Intent,
    touch: bool,
    window: &mut Window,
    cx: &mut Context<Huddle>,
) {
    view.prepare_entry(intent, cx);
    let is_there = view.screen == Screen::Check;
    if !touch & is_there {
        window.focus(super::JOIN);
    }
}

fn start(view: &Huddle, cx: &mut Context<Huddle>, ladder: &Ladder, theme: &Theme) -> Div {
    let signed_in = view.session.account.is_some();
    let touch = ladder.touch;
    let open = cx.listener(move |view: &mut Huddle, _: &ClickEvent, window, cx| {
        prepare(view, Intent::NewPublic, touch, window, cx);
    });
    let check = cx.listener(move |view: &mut Huddle, _: &ClickEvent, window, cx| {
        prepare(view, Intent::Private, touch, window, cx);
    });
    let verbs = div()
        .flex()
        .gap(design::space::SM)
        .when(ladder.touch, Div::flex_col)
        .child(
            design::button(
                "huddle-create-public",
                say!(start_public_huddle),
                ladder,
                theme,
                open,
            )
            .kind(Kind::Primary)
            .enabled(signed_in),
        )
        .child(design::button(
            "huddle-check-private",
            say!(check_devices_for_private_huddle),
            ladder,
            theme,
            check,
        ));
    let note = view.note().map(|note| {
        div()
            .id("huddle-entry-note")
            .text_type(ladder.secondary)
            .child(note)
    });
    design::section(theme)
        .child(said(
            say!(browse_this_network_without_turning),
            ladder,
            theme,
        ))
        .child(verbs)
        .children((view.before_joining()).map(|first| said(first, ladder, theme)))
        .children(note)
}

fn active(view: &Huddle, cx: &mut Context<Huddle>, ladder: &Ladder, theme: &Theme) -> Option<Div> {
    let calls = view.entry.active();
    if calls.is_empty() {
        return None;
    }
    let head = design::section_head(
        "huddle-active-head",
        say!(your_active_huddles),
        ladder,
        theme,
    );
    let rows = calls.into_iter().map(|listed| {
        let id = listed.id.clone();
        let caller = listed.call.caller;
        let words = view.return_to(caller);
        let touch = ladder.touch;
        let back = cx.listener(move |view: &mut Huddle, _: &ClickEvent, window, cx| {
            let (id, held) = (id.clone(), Held::By(caller));
            prepare(view, Intent::Join { id, held }, touch, window, cx);
        });
        let row = design::row(format!("huddle-return-{}", listed.id), ladder, theme);
        design::pressed_row(row, ladder)
            .role(Role::Button)
            .aria_label(words.clone())
            .focusable()
            .on_click(back)
            .child(design::row_words(
                view.once_named(design::row_title(words, ladder, theme), caller),
            ))
            .child(design::chevron(ladder, theme))
    });
    Some(div().child(head).children(rows))
}

fn public(view: &Huddle, cx: &mut Context<Huddle>, ladder: &Ladder, theme: &Theme) -> Div {
    let head = design::section_head("huddle-public-head", say!(public_huddles), ladder, theme);
    let to_join = view.entry.to_join().into_iter();
    let rows: Vec<_> = to_join
        .map(|room| room_row(view, room, cx, ladder, theme))
        .collect();
    div()
        .child(head)
        .children(rows)
        .children(standing(view, cx, ladder, theme))
        .children(more(view, cx, ladder, theme))
}

fn room_row(
    view: &Huddle,
    room: &PublicRoom,
    cx: &mut Context<Huddle>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let id = room.id.clone();
    let creator = view.name(room.creator);
    let title = (room.title.clone()).unwrap_or_else(|| words::room_title(None, &creator));
    let caption = say!(
        creator_participants_joined,
        creator,
        participants = room.participants
    );
    let touch = ladder.touch;
    let held = Held::Public(room.clone());
    let join = cx.listener(move |view: &mut Huddle, _: &ClickEvent, window, cx| {
        let (id, held) = (id.clone(), held.clone());
        prepare(view, Intent::Join { id, held }, touch, window, cx);
    });
    let id = format!("huddle-public-join-{}", room.id);
    let name = words::join_room(&title);
    design::row(format!("huddle-public-{}", room.id), ladder, theme)
        .min_h(ladder.row_tall)
        .child(
            view.once_named(
                design::row_words(design::row_title(title, ladder, theme)),
                room.creator,
            )
            .child(design::row_caption(caption, ladder, theme)),
        )
        .children((!view.reads_only()).then(|| {
            design::button(id, say!(join), ladder, theme, join)
                .named(name)
                .enabled(view.session.account.is_some())
        }))
}

fn standing(
    view: &Huddle,
    cx: &mut Context<Huddle>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<Stateful<Div>> {
    let rooms = view.entry.rooms.as_ref();
    let id = "huddle-public-status";
    let comes_after_a_leave = view.session.connected & rooms.is_none();
    let is_on_its_way = comes_after_a_leave | reading(rooms) | view.entry.still_reads_yours();
    if is_on_its_way {
        let rooms = design::coming(id, say!(reading_public_huddles), ladder, theme);
        let rooms = rooms.rows(design::Lead::Nothing, design::placeholder::PAGE);
        return Some(rooms.build());
    }
    let is_whole = |rooms: &Paged<PublicRoom, Huddle>| matches!(rooms.further(), Further::Ended);
    let none_to_join = rooms.is_some_and(is_whole) & view.entry.to_join().is_empty();
    let line = match rooms {
        None => say!(connect_to_browse_public_huddles).to_owned(),
        Some(rooms) if matches!(rooms.further(), Further::Refused(_)) => return None,
        Some(rooms) => match rooms.failed().or(rooms.refused()) {
            Some(refusal) => {
                let again =
                    cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| view.more_public(cx));
                let why = design::sentence(refusal);
                return Some(design::refused("huddle-public", why, ladder, theme, again));
            }
            None if none_to_join => view.entry.public_said(),
            None => return None,
        },
    };
    let line = said(line, ladder, theme).id(id);
    Some(line.px(design::space::BLOCK).py(design::space::SM))
}

fn more(
    view: &Huddle,
    cx: &mut Context<Huddle>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<Stateful<Div>> {
    let next = cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| view.more_public(cx));
    let further = view.entry.rooms.as_ref()?.further();
    design::show_more(
        further,
        ("huddle-public-more", say!(huddles_in_text)),
        ladder,
        theme,
        next,
    )
}

fn reading(rooms: Option<&Paged<PublicRoom, Huddle>>) -> bool {
    rooms.is_some_and(Paged::is_loading)
}

fn invitations(
    view: &Huddle,
    cx: &mut Context<Huddle>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<Div> {
    let rings = view.rings();
    let head = design::section_head(
        "huddle-rings-head",
        say!(private_invitations),
        ladder,
        theme,
    );
    let rows: Vec<_> = (rings.into_iter())
        .map(|listed| invitation(view, listed, cx, ladder, theme))
        .collect();
    (!rows.is_empty()).then(|| div().child(head).children(rows))
}

fn invitation(
    view: &Huddle,
    listed: &Listed,
    cx: &mut Context<Huddle>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let (answered, declined) = (listed.clone(), listed.id.clone());
    let touch = ladder.touch;
    let room = match touch {
        true => Room::InPlace,
        false => Room::Floated,
    };
    let answer = cx.listener(move |view: &mut Huddle, _: &ClickEvent, window, cx| {
        view.answer(answered.clone(), room, cx);
        if !touch {
            window.focus(super::ROOM);
        }
    });
    let decline = cx.listener(move |view: &mut Huddle, _: &ClickEvent, _, cx| {
        view.decline(declined.clone(), cx);
    });
    let caller = view.name(listed.call.caller);
    let id = &listed.id;
    design::row(format!("huddle-ring-{id}"), ladder, theme)
        .min_h(ladder.row_tall)
        .child(design::row_words(design::row_title(
            words::calling(&caller),
            ladder,
            theme,
        )))
        .child(
            div()
                .flex()
                .flex_none()
                .gap(design::space::SM)
                .child(
                    design::button(
                        format!("huddle-decline-{id}"),
                        say!(decline),
                        ladder,
                        theme,
                        decline,
                    )
                    .named(words::decline(&caller)),
                )
                .child(
                    design::button(
                        format!("huddle-answer-{id}"),
                        say!(answer),
                        ladder,
                        theme,
                        answer,
                    )
                    .named(words::answer(&caller))
                    .kind(Kind::Primary),
                ),
        )
}

pub(super) fn said(words: impl IntoElement, ladder: &Ladder, theme: &Theme) -> Div {
    div()
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(words)
}

pub(super) fn header(
    title: impl Into<SharedString>,
    cx: &mut Context<Huddle>,
    theme: &Theme,
) -> PageHeader {
    design::page_header("huddle-head", title, &design::POINTER, theme)
        .back_to(say!(huddles), leave(cx))
}

pub(super) fn nav(cx: &mut Context<Huddle>) -> Nav {
    Nav::back(1, leave(cx))
}

fn leave(cx: &mut Context<Huddle>) -> impl Fn(&ClickEvent, &mut Window, &mut App) + use<> {
    cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| view.leave_room(cx))
}

/// How long an arrival takes before it is said to be one.
const WAIT_MS: u32 = 400;
