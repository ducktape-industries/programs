//! One thing of a feed: what it is, what became of it, and the way to it at its service.
use feeds_contract::{Feed, Held, Part, host_of};
use view::design::{self, Kind};
use view::prelude::*;

use super::parts::{column, pressed, verbs};
use super::{Look, empty, parts, picker};
use crate::{Feeds, words};

const SAID: [(&str, Part); 5] = [
    ("feeds-fact-date", Part::At),
    ("feeds-fact-state", Part::State),
    ("feeds-fact-who", Part::Who),
    ("feeds-fact-created", Part::Created),
    ("feeds-fact-changed", Part::Changed),
];

pub(super) fn page(view: &Feeds, feed: &Feed, look: Look, cx: &mut Context<Feeds>) -> AnyElement {
    let thing = &view.open.thing;
    match (thing.ready(), thing.failed()) {
        (Some(Some(held)), _) => whole(held, feed, look, cx),
        (Some(None), _) => empty(
            "thing-gone",
            say!(nothing_is_here),
            say!(it_is_no_longer_kept),
            look,
        ),
        (None, Some(refusal)) => {
            let why = words::unread(say!(this_did_not_read), &design::sentence(refusal));
            let retry = pressed(cx, |view, cx| view.read_open(cx));
            design::refused("thing", why, look.ladder, look.theme, retry).into_any_element()
        }
        (None, None) => parts::page_to_come(look),
    }
}

fn whole(held: &Held, feed: &Feed, look: Look, cx: &mut Context<Feeds>) -> AnyElement {
    let thing = &held.thing;
    let up = pressed(cx, |view, cx| view.step_back(cx));
    let up = (!look.alone)
        .then(|| design::back_to("thing-back", feed.name.clone(), look.ladder, look.theme, up));
    let moved = held.was.as_ref().map(|_| {
        let said = words::about(held, look.year);
        design::quiet(said, look.theme)
    });
    let facts = SAID.into_iter().filter_map(|(id, part)| {
        let said = words::part(thing, part, look.year);
        (!said.is_empty()).then(|| picker::fact(id, words::part_name(part), said, look))
    });
    let words = (!thing.words.is_empty()).then(|| div().child(thing.words.clone()));
    let opens = (!thing.link.is_empty()).then(|| {
        let named = words::open_on(&host_of(&thing.link));
        let link = thing.link.clone();
        let opens = design::open_button("thing-open", named, link, look.ladder, look.theme);
        verbs(look).child(opens.kind(Kind::Outline))
    });
    column(look)
        .children(up)
        .child(design::heading(
            "thing-title",
            thing.called().to_owned(),
            1,
            look.theme,
        ))
        .children(moved)
        .child(div().flex().flex_col().children(facts))
        .children(words)
        .children(opens)
        .into_any_element()
}
