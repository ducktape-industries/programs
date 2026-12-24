//! Shared desktop and phone discovery without media pieces.
use crate::Huddle;
use crate::entry::Intent;
use huddle_contract::{Listed, PublicRoom};
use view::Paged;
use view::design::{Kind, Ladder, Nav, PageHeader};
use view::prelude::*;
use view::{AnyElement, Div, Stateful};

pub(super) fn screen(
    view: &Huddle,
    cx: &mut Context<Huddle>,
    theme: &Theme,
    touch: bool,
) -> AnyElement {
    let ladder = &design::ladder(touch);
    let body = div()
        .id("huddle-entry-body")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .child(start(view, cx, ladder, theme))
        .children(active(view, cx, ladder, theme))
        .child(public(view, cx, ladder, theme))
        .children(invitations(view, cx, ladder, theme));
    match touch {
        true => design::page("huddle-entry", HUDDLES, Nav::Child, ladder, theme)
            .child(body)
            .into_any_element(),
        false => div()
            .id("huddle-entry")
            .size_full()
            .flex()
            .flex_col()
            .child(design::page_header(
                "huddle-entry-head",
                HUDDLES,
                ladder,
                theme,
            ))
            .child(body)
            .into_any_element(),
    }
}

fn start(view: &Huddle, cx: &mut Context<Huddle>, ladder: &Ladder, theme: &Theme) -> Div {
    let signed_in = view.session.account.is_some();
    let open = cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| {
        view.prepare_entry(Intent::NewPublic, cx);
    });
    let check = cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| {
        view.prepare_entry(Intent::Private, cx);
    });
    let verbs = div()
        .flex()
        .gap(design::space::SM)
        .when(ladder.touch, Div::flex_col)
        .child(
            design::button(
                "huddle-create-public",
                "Start a public huddle",
                ladder,
                theme,
                open,
            )
            .kind(Kind::Primary)
            .enabled(signed_in),
        )
        .child(design::button(
            "huddle-check-private",
            "Check devices for a private huddle",
            ladder,
            theme,
            check,
        ));
    let note = view.note().map(|note| {
        div()
            .id("huddle-entry-note")
            .role(Role::Status)
            .aria_live(view::accesskit::Live::Polite)
            .text_type(ladder.secondary)
            .child(note)
    });
    design::section(theme)
        .child(said(
            "Browse this network without turning on your camera or microphone.",
            ladder,
            theme,
        ))
        .child(verbs)
        .children((!signed_in).then(|| said("Sign in to start or join a huddle.", ladder, theme)))
        .children(note)
}

fn active(view: &Huddle, cx: &mut Context<Huddle>, ladder: &Ladder, theme: &Theme) -> Option<Div> {
    let calls = view
        .entry
        .active
        .ready()
        .filter(|calls| !calls.is_empty())?;
    let head = design::section_head("huddle-active-head", "Your active huddles", ladder, theme);
    let rows = calls.iter().map(|listed| {
        let id = listed.id.clone();
        let words = format!("Return to {}'s huddle", view.name(listed.call.caller));
        let back = cx.listener(move |view: &mut Huddle, _: &ClickEvent, _, cx| {
            view.prepare_entry(Intent::Join(id.clone()), cx);
        });
        let row = design::row(format!("huddle-return-{}", listed.id), ladder, theme);
        design::pressed_row(row, ladder)
            .role(Role::Button)
            .aria_label(words.clone())
            .focusable()
            .cursor_pointer()
            .on_click(back)
            .child(design::row_words(design::row_title(words, ladder, theme)))
            .child(design::chevron(ladder, theme))
    });
    Some(div().child(head).children(rows))
}

fn public(view: &Huddle, cx: &mut Context<Huddle>, ladder: &Ladder, theme: &Theme) -> Div {
    let refresh = cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| view.refresh_public(cx));
    let head = design::section_head("huddle-public-head", "Public huddles", ladder, theme).child(
        design::button("huddle-public-refresh", "Refresh", ladder, theme, refresh)
            .kind(Kind::Quiet)
            .small(),
    );
    let rows: Vec<_> = (view.entry.rooms.iter().flat_map(Paged::rows))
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
    let title = (room.title.clone()).unwrap_or_else(|| format!("{creator}'s huddle"));
    let caption = format!("{creator} · {} joined", room.participants);
    let join = cx.listener(move |view: &mut Huddle, _: &ClickEvent, _, cx| {
        view.prepare_entry(Intent::Join(id.clone()), cx);
    });
    let id = format!("huddle-public-join-{}", room.id);
    design::row(format!("huddle-public-{}", room.id), ladder, theme)
        .min_h(ladder.row_tall)
        .child(
            design::row_words(design::row_title(title, ladder, theme))
                .child(design::row_caption(caption, ladder, theme)),
        )
        .child(
            design::button(id, "Join", ladder, theme, join).enabled(view.session.account.is_some()),
        )
}

fn standing(
    view: &Huddle,
    cx: &mut Context<Huddle>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<Stateful<Div>> {
    let rooms = view.entry.rooms.as_ref();
    let loading = reading(rooms);
    let words = match rooms {
        None => "Connect to browse public huddles.",
        Some(_) if loading => LOADING,
        Some(rooms) => match rooms.failed().or(rooms.refused()) {
            Some(refusal) => {
                let again =
                    cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| view.more_public(cx));
                let why = design::sentence(refusal);
                return Some(design::refused("huddle-public", why, ladder, theme, again));
            }
            None if rooms.count() == 0 => "No public huddles right now.",
            None => return None,
        },
    };
    let line = said(words, ladder, theme)
        .id("huddle-public-status")
        .px(design::space::BLOCK)
        .py(design::space::SM)
        .role(Role::Status)
        .aria_live(view::accesskit::Live::Polite);
    Some(match loading {
        true => design::spinner_after(line, LOADING, theme),
        false => line,
    })
}

fn more(view: &Huddle, cx: &mut Context<Huddle>, ladder: &Ladder, theme: &Theme) -> Option<Div> {
    let rooms = view.entry.rooms.as_ref();
    let next = cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| view.more_public(cx));
    rooms.is_some_and(Paged::goes_on).then(|| {
        div().flex().p(design::space::BLOCK).child(
            design::button("huddle-public-more", "Show more", ladder, theme, next)
                .small()
                .enabled(!reading(rooms)),
        )
    })
}

fn reading(rooms: Option<&Paged<PublicRoom, Huddle>>) -> bool {
    rooms.is_some_and(|rooms| rooms.is_loading() || rooms.is_reading_more())
}

fn invitations(
    view: &Huddle,
    cx: &mut Context<Huddle>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<Div> {
    let rings = view.rings();
    let head = design::section_head("huddle-rings-head", "Private invitations", ladder, theme);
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
    let (answered, declined) = (listed.id.clone(), listed.id.clone());
    let touch = ladder.touch;
    let answer = cx.listener(move |view: &mut Huddle, _: &ClickEvent, _, cx| {
        view.answer(answered.clone(), touch, cx);
    });
    let decline = cx.listener(move |view: &mut Huddle, _: &ClickEvent, _, cx| {
        view.decline(declined.clone(), cx);
    });
    let words = format!("{} is calling", view.name(listed.call.caller));
    let id = &listed.id;
    design::row(format!("huddle-ring-{id}"), ladder, theme)
        .min_h(ladder.row_tall)
        .child(design::row_words(design::row_title(words, ladder, theme)))
        .child(
            div()
                .flex()
                .flex_none()
                .gap(design::space::SM)
                .child(design::button(
                    format!("huddle-decline-{id}"),
                    "Decline",
                    ladder,
                    theme,
                    decline,
                ))
                .child(
                    design::button(
                        format!("huddle-answer-{id}"),
                        "Answer",
                        ladder,
                        theme,
                        answer,
                    )
                    .kind(Kind::Primary),
                ),
        )
}

fn said(words: &'static str, ladder: &Ladder, theme: &Theme) -> Div {
    div()
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(words)
}

pub(super) fn header(cx: &mut Context<Huddle>, theme: &Theme) -> PageHeader {
    design::page_header("huddle-head", crate::words::HUDDLE, &design::POINTER, theme)
        .back_to(HUDDLES, leave(cx))
}

pub(super) fn nav(cx: &mut Context<Huddle>) -> Nav {
    Nav::back(1, leave(cx))
}

fn leave(cx: &mut Context<Huddle>) -> impl Fn(&ClickEvent, &mut Window, &mut App) + use<> {
    cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| view.leave_room(cx))
}

const HUDDLES: &str = "Huddles";
const LOADING: &str = "Reading public huddles";
