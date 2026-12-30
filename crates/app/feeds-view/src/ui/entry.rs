//! One entry whole: what it says as plain text, whose words it is and since when, and the way to where
//! it was published.
use feeds_contract::Entry;
use view::design::{self, Kind};
use view::prelude::*;

use super::Look;
use super::feed::from_whom;
use super::parts::{column, pressed, verbs};
use crate::{Feeds, words};

pub(super) fn page(view: &Feeds, entry: &Entry, look: Look, cx: &mut Context<Feeds>) -> AnyElement {
    let (ladder, theme) = (look.ladder, look.theme);
    let head = &entry.head;
    let up = pressed(cx, |view, cx| view.step_back(cx));
    let up = view.route.name().filter(|_| !look.alone).map(|name| {
        let name = name.to_owned();
        design::back_to("entry-up", name, ladder, theme, up)
    });
    let from_whom = from_whom(head, cx).said;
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
        .child(design::quiet(from_whom, theme))
        .when(!entry.text.is_empty(), |page| {
            page.child(div().child(entry.text.clone()))
        })
        .children(opens)
        .children(shown)
        .into_any_element()
}
