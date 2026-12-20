//! Shared desktop and phone discovery without media pieces.
use crate::Huddle;
use crate::entry::{DirectoryStatus, Intent};
use view::prelude::*;

pub(super) fn screen(
    view: &Huddle,
    cx: &mut Context<Huddle>,
    theme: &Theme,
    touch: bool,
) -> impl IntoElement {
    let ladder = if touch {
        &design::TOUCH
    } else {
        &design::POINTER
    };
    let signed_in = view.session.account.is_some();
    let mut root = div()
        .id("huddle-entry")
        .size_full()
        .flex()
        .flex_col()
        .gap(design::space::MD)
        .p(design::space::MD)
        .overflow_y_scroll()
        .child(div().child("Huddles"))
        .child(div().child("Browse this network without turning on your camera or microphone."))
        .child(
            design::button(
                "huddle-create-public",
                "Start a public huddle",
                ladder,
                theme,
                cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| {
                    view.prepare_entry(Intent::NewPublic, cx);
                }),
            )
            .enabled(signed_in),
        )
        .child(design::button(
            "huddle-check-private",
            "Check devices for a private huddle",
            ladder,
            theme,
            cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| {
                view.prepare_entry(Intent::Private, cx);
            }),
        ));
    if !signed_in {
        root = root.child(div().child("Sign in to start or join a huddle."));
    }
    if let Some(note) = &view.call_note {
        root = root.child(
            div()
                .id("huddle-entry-note")
                .role(Role::Status)
                .aria_live(view::accesskit::Live::Polite)
                .child(note.clone()),
        );
    }
    if !view.entry.active.is_empty() {
        root = root.child(div().child("Your active huddles"));
    }
    for listed in &view.entry.active {
        let id = listed.id.clone();
        root = root.child(design::button(
            format!("huddle-return-{id}"),
            format!("Return to {}'s huddle", view.name(listed.call.caller)),
            ladder,
            theme,
            cx.listener(move |view: &mut Huddle, _: &ClickEvent, _, cx| {
                view.prepare_entry(Intent::Join(id.clone()), cx);
            }),
        ));
    }
    root = root.child(div().child("Public huddles"));
    for room in &view.entry.rooms {
        let id = room.id.clone();
        let creator = view.name(room.creator);
        let title = room
            .title
            .clone()
            .unwrap_or_else(|| format!("{creator}'s huddle"));
        root = root.child(
            div()
                .id(SharedString::from(format!("huddle-public-{id}")))
                .flex()
                .flex_col()
                .gap(design::space::SM)
                .child(div().child(title))
                .child(div().child(format!("{creator} · {} joined", room.participants)))
                .child(
                    design::button(
                        format!("huddle-public-join-{id}"),
                        "Join",
                        ladder,
                        theme,
                        cx.listener(move |view: &mut Huddle, _: &ClickEvent, _, cx| {
                            view.prepare_entry(Intent::Join(id.clone()), cx);
                        }),
                    )
                    .enabled(signed_in),
                ),
        );
    }
    let no_rooms = view.entry.rooms.is_empty() && view.entry.next.is_none();
    let message = match &view.entry.status {
        DirectoryStatus::Idle => Some("Connect to browse public huddles.".to_owned()),
        DirectoryStatus::Loading => Some(LOADING.to_owned()),
        DirectoryStatus::Failed(message) => Some(message.clone()),
        DirectoryStatus::Ready if no_rooms => Some("No public huddles right now.".to_owned()),
        DirectoryStatus::Ready => None,
    };
    if let Some(message) = message {
        root = root.child(
            div()
                .id("huddle-public-status")
                .role(Role::Status)
                .aria_live(view::accesskit::Live::Polite)
                .child(message)
                .when(
                    matches!(view.entry.status, DirectoryStatus::Loading),
                    |line| design::in_progress_after(line, LOADING, theme),
                ),
        );
    }
    if view.entry.next.is_some() {
        root = root.child(
            design::button(
                "huddle-public-more",
                "More public huddles",
                ladder,
                theme,
                cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| view.read_public(false, cx)),
            )
            .enabled(!matches!(view.entry.status, DirectoryStatus::Loading)),
        );
    }
    root = root.child(design::button(
        "huddle-public-refresh",
        "Refresh public huddles",
        ladder,
        theme,
        cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| view.read_public(true, cx)),
    ));
    let rings = view.rings();
    if !rings.is_empty() {
        root = root.child(div().child("Private invitations"));
    }
    for listed in rings {
        let id = listed.id.clone();
        let decline = id.clone();
        root = root.child(
            div()
                .flex()
                .flex_col()
                .gap(design::space::SM)
                .child(div().child(format!("{} is calling", view.name(listed.call.caller))))
                .child(design::button(
                    format!("huddle-answer-{id}"),
                    "Answer",
                    ladder,
                    theme,
                    cx.listener(move |view: &mut Huddle, _: &ClickEvent, _, cx| {
                        view.answer(id.clone(), touch, cx);
                    }),
                ))
                .child(design::button(
                    format!("huddle-decline-{decline}"),
                    "Decline",
                    ladder,
                    theme,
                    cx.listener(move |view: &mut Huddle, _: &ClickEvent, _, cx| {
                        view.decline(decline.clone(), cx);
                    }),
                )),
        );
    }
    root
}

pub(super) fn back(cx: &mut Context<Huddle>, theme: &Theme, touch: bool) -> impl IntoElement {
    let ladder = if touch {
        &design::TOUCH
    } else {
        &design::POINTER
    };
    design::button(
        "huddle-back-entry",
        "Back to huddles",
        ladder,
        theme,
        cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| view.leave_room(cx)),
    )
}

const LOADING: &str = "Loading public huddles";
