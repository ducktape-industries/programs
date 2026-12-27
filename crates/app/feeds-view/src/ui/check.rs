//! Each part of what a new feed lists, on one real thing at a time, for a person to say that it is
//! right, with how often it is read and the room that is told.
use feeds_contract::Feed;
use view::design::{self, Kind};
use view::prelude::*;

use super::parts::{pressed, refused, title, verbs};
use super::picker::{Shown, line};
use super::{Look, parts};
use crate::check::Draft;
use crate::pick::{EVERY, What};
use crate::{Feeds, words};

pub(super) const NAME: &str = "feeds-name";

pub(super) fn page(
    view: &Feeds,
    feed: &Feed,
    draft: &Draft,
    look: Look,
    cx: &mut Context<Feeds>,
) -> AnyElement {
    let again = (!view.open.is_new()).then(|| {
        design::quiet(
            format!("{}. {}", feed.name, words::FOLLOWED_AGAIN),
            look.theme,
        )
    });
    let mut lines = Vec::new();
    for part in draft.asked() {
        let picked = draft.parts.at(part);
        let from = draft.read_from(part, look.year);
        let active = from.iter().position(|one| one.path == picked);
        let shown = match draft.says(part, look.year) {
            None => Shown::Nothing(words::IT_HAS_NONE),
            Some(said) if said.is_empty() => Shown::Nothing(words::NOT_IN_THIS_ONE),
            Some(said) => Shown::Value(said),
        };
        let shown = (shown, active.unwrap_or_default());
        lines.push(line(view, What::Part(part), part.said(), shown, look, cx));
    }
    let name = Input::new(NAME, &draft.name, words::CALLED).required(true);
    let name = design::field(name, look.ladder, look.theme).label(words::CALLED);
    let is_named = !draft.name.text().trim().is_empty();
    let follow = pressed(cx, |view, cx| view.follow(cx));
    let follow = design::button(
        "feeds-follow",
        words::FOLLOW,
        look.ladder,
        look.theme,
        follow,
    )
    .kind(Kind::Primary)
    .enabled(is_named & view.account.is_some())
    .busy(view.is_busy());
    parts::column(look)
        .children(title("feeds-check-title", words::IS_IT_RIGHT, look))
        .children(again)
        .child(walk(draft, look, cx))
        .child(div().flex().flex_col().children(lines))
        .child(name)
        .child(
            div()
                .flex()
                .flex_col()
                .child(reads(view, look, cx))
                .children(tells(view, draft, look, cx)),
        )
        .children(refused(view, look))
        .child(
            verbs(look)
                .child(follow)
                .child(super::feed::leaves(view, look, cx)),
        )
        .into_any_element()
}

fn walk(draft: &Draft, look: Look, cx: &mut Context<Feeds>) -> impl IntoElement + use<> {
    let steps = [
        ("feeds-before", "chevron-left", words::BEFORE, false),
        ("feeds-after", "chevron-right", words::AFTER, true),
    ];
    let may = [draft.has_before(), draft.has_after()];
    let has_others = draft.sample.things.len() > 1;
    let steps = steps.into_iter().zip(may).filter(|_| has_others);
    let mut walked = Vec::new();
    for ((id, icon, said, further), may) in steps {
        let step = pressed(cx, move |view, cx| view.show_sampled(further, cx));
        let icon = design::icon(icon, look.ladder.icon);
        let step = design::icon_button(id, icon, said, look.ladder, look.theme, step);
        walked.push(step.enabled(may));
    }
    let place = design::announced(div().id("feeds-place")).flex_1();
    div()
        .flex()
        .items_center()
        .child(place.text_color(look.theme.muted).child(draft.place()))
        .children(walked)
}

pub(super) fn reads(view: &Feeds, look: Look, cx: &mut Context<Feeds>) -> impl IntoElement + use<> {
    let every = view.read_every_now().unwrap_or(15);
    let active = EVERY.iter().position(|one| *one == every);
    let shown = (
        Shown::Value(words::every(every)),
        active.unwrap_or_default(),
    );
    line(view, What::Reads, words::READS, shown, look, cx)
}

/// The room told of a new feed. One that was followed before goes on telling those it told.
fn tells(
    view: &Feeds,
    draft: &Draft,
    look: Look,
    cx: &mut Context<Feeds>,
) -> Option<impl IntoElement + use<>> {
    let may = view.chat.runs() & view.open.is_new();
    let shown = match &draft.tells {
        Some(room) => Shown::Value(format!("#{}", room.name)),
        None => Shown::Nothing(words::NO_ROOM),
    };
    may.then(|| line(view, What::Tells, words::TELLS, (shown, 0), look, cx))
}
