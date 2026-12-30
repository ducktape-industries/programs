//! One entry whole: how it stands and when it takes place where its source says so, what it says as plain
//! text, whose words it is and since when, and the way to where it was published.
use feeds_contract::{Entry, Headline};
use view::design::{self, Kind};
use view::prelude::*;

use super::Look;
use super::parts::{column, pressed, verbs};
use crate::{Feeds, when, words};

pub(super) fn page(view: &Feeds, entry: &Entry, look: Look, cx: &mut Context<Feeds>) -> AnyElement {
    let (ladder, theme) = (look.ladder, look.theme);
    let head = &entry.head;
    let up = pressed(cx, |view, cx| view.step_back(cx));
    let up = view.route.name().filter(|_| !look.alone).map(|name| {
        let name = name.to_owned();
        design::back_to("entry-up", name, ladder, theme, up)
    });
    let of = head.clone();
    let facts = cx.timed(move |now| facts(&of, now)).unwrap_or_default();
    let facts = facts.into_iter().map(|fact| design::quiet(fact, theme));
    let opens = words::host_of(&head.link).map(|host| {
        let named = say!(open_on_host, host);
        let opens = design::open_button("entry-open", named, head.link.clone(), ladder, theme);
        verbs(look).child(opens.kind(Kind::Outline))
    });
    let is_only_shown = opens.is_none() && !head.link.is_empty();
    let shown = is_only_shown.then(|| design::quiet(head.link.clone(), theme));
    column(look)
        .children(up)
        .child(design::heading("entry-title", head.title.clone(), 1, theme))
        .children(facts)
        .when(!entry.text.is_empty(), |page| {
            page.child(div().child(entry.text.clone()))
        })
        .children(opens)
        .children(shown)
        .into_any_element()
}

/// What is known of it beside what it says, a line each.
fn facts(head: &Headline, now: u64) -> Vec<String> {
    let at = head.stands.0.as_ref().and_then(|stands| stands.at.as_ref());
    let lines = [
        words::how_it_stands(head, now),
        at.map(|at| when::takes_place(at, now)),
        at.and_then(|at| when::not_on(at, now)),
        Some(words::from_whom(head, now).said),
    ];
    lines.into_iter().flatten().collect()
}
