//! The page of one time a trigger was met: from when until when, what crossed it against which limits,
//! what it was found to be, and the way to its conversation.
use triggers_contract::{Crossing, Firing, Trigger};
use view::design::{self, Kind};
use view::prelude::*;

use super::Look;
use super::parts::{Listed, Row, column, facts_to_come, head, ink, pressed, up, verbs};
use crate::words::{self, Figures};
use crate::{Route, Triggers};

pub(super) fn page(
    view: &Triggers,
    trigger: &Trigger,
    firing: &Firing,
    look: Look,
    cx: &mut Context<Triggers>,
) -> AnyElement {
    let notified = firing.over.is_none().then(|| view.holder(firing));
    let of = firing.clone();
    let stood = cx.timed(move |now| words::time_stands(&of, now));
    let stood = stood.unwrap_or_default();
    let title = design::heading("trigger-time", stood.said, 1, look.theme);
    let time = (firing.trigger, firing.n);
    let talk = pressed(cx, move |view, cx| view.go(Route::Talk(time), cx));
    let talk = design::button(
        "trigger-talk-about",
        say!(open_conversation),
        look.ladder,
        look.theme,
        talk,
    );
    let of = &trigger.terms.words;
    let first = firing.since;
    let first = cx
        .timed(move |now| design::moment(first, now))
        .unwrap_or_default();
    column(look)
        .children(up(of, look, cx))
        .when(look.alone, |page| {
            page.child(design::quiet(of.clone(), look.theme))
        })
        .child(title.text_color(ink(stood.tone, look.theme)))
        .child(design::fact(
            say!(first_high_reading),
            first,
            look.ladder,
            look.theme,
        ))
        .children(
            notified.map(|who| design::fact(say!(last_notified), who, look.ladder, look.theme)),
        )
        .child(head("trigger-crossed", say!(what_crossed), look))
        .child(crossed(view, trigger, look, cx))
        .child(head("trigger-found", say!(what_it_was), look))
        .child(found(view, firing, look, cx))
        .child(verbs(look).child(talk.kind(Kind::Outline)))
        .into_any_element()
}

pub(super) fn crossed(
    view: &Triggers,
    trigger: &Trigger,
    look: Look,
    cx: &mut Context<Triggers>,
) -> AnyElement {
    if !view.open.knows_its_figures() {
        return facts_to_come("trigger-crossed-reading", design::placeholder::ROWS, look);
    }
    let list = Listed {
        id: "trigger-crossed-rows",
        more: "trigger-crossed-more",
        named: say!(what_crossed),
        held: |view| view.open.crossings.as_mut(),
        stands: |view| &mut view.open.crossed,
        refused: |why| say!(this_did_not_read, why),
    };
    let held = view.open.crossings.as_ref();
    // What is over its limit still stands first.
    let rows = |crossings: &[Crossing], cx: &mut Context<Triggers>| {
        let (over, back): (Vec<_>, Vec<_>) = crossings.iter().partition(|one| one.back.is_none());
        let crossings = over.into_iter().chain(back);
        crossings.map(|one| thing(view, trigger, one, cx)).collect()
    };
    list.drawn(held, &view.open.crossed, rows, look, cx)
}

fn thing(
    view: &Triggers,
    trigger: &Trigger,
    crossing: &Crossing,
    cx: &mut Context<Triggers>,
) -> Row {
    let first = trigger.terms.when.first();
    let of = first.and_then(|part| view.open.figure(&part.figure));
    let of = of.map(|figure| &figure.of);
    let stood = Figures(&view.open).stood(&trigger.terms, crossing);
    let since = crossing.since;
    let since = cx.timed(move |now| say!(crossing_since, since = design::moment(since, now)));
    let back = match crossing.back {
        Some(back) => cx
            .timed(move |now| words::back_since(back, now))
            .map(words::quiet),
        None => Some(words::quiet(words::not_back_yet(
            &view.open, trigger, crossing,
        ))),
    };
    Row {
        id: format!("crossed-{}", crossing.thing),
        title: words::thing(of, &crossing.thing, |account| view.named(account)),
        about: since
            .map(words::quiet)
            .into_iter()
            .chain(stood.into_iter().map(words::plain))
            .chain(back)
            .collect(),
        address: None,
        press: None,
    }
}

fn found(
    view: &Triggers,
    firing: &Firing,
    look: Look,
    cx: &mut Context<Triggers>,
) -> impl IntoElement + use<> {
    let part = div().flex().flex_col().gap(design::space::XS);
    let Some(found) = &firing.found else {
        let who = view.holder(firing);
        return part.child(design::quiet(say!(no_finding_yet, who), look.theme));
    };
    let (who, time) = (view.named(found.at.by), found.at.time);
    let by = cx.timed(move |now| words::written_by(&who, time, now));
    part.child(found.what.clone())
        .child(design::quiet(by.unwrap_or_default(), look.theme))
}
