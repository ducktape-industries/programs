//! A trigger's page: how it stands, what it is held against, whom it wakes, each time it was met, and
//! the way to end it.
use triggers_contract::{Card, Firing, Trigger};
use view::design::{self, Kind};
use view::prelude::*;

use super::Look;
use super::firing;
use super::parts::{Listed, Row, column, facts_to_come, head, ink, pressed, refused, verbs};
use crate::words::{self, Figures};
use crate::{Route, Triggers};

pub(super) fn page(
    view: &Triggers,
    card: &Card,
    look: Look,
    cx: &mut Context<Triggers>,
) -> AnyElement {
    let trigger = &card.trigger;
    // When it began and who was asked last are two facts: somebody else may be asked later.
    let notified = words::met(card)
        .filter(|_| trigger.ended.is_none())
        .map(|met| view.holder(met));
    let ender = trigger
        .ended
        .map(|ended| view.named(ended.at.by))
        .unwrap_or_default();
    let watch = card.clone();
    let stood = cx
        .timed(move |now| words::stands(&watch, &ender, now))
        .unwrap_or_default();
    let stood = design::announced(div().id("trigger-stands"))
        .text_color(ink(stood.tone, look.theme))
        .child(stood.said);
    let silent = card.silent.as_ref();
    let silent = silent.map(|silent| Figures(&view.open).why_silent(silent));
    let silent = silent.map(|why| div().text_color(look.theme.danger).child(why));
    let watched = card.clone();
    let judged = cx.timed(move |now| words::judged(&watched, now)).flatten();
    let judged = judged.map(|judged| design::quiet(judged, look.theme));
    let question = card.question.0.map(words::question);
    let group = card.filed.0.as_ref().and_then(|filed| filed.group.clone());
    let fact = |label, value| design::fact(label, value, look.ladder, look.theme);
    let why = trigger.terms.why.clone();
    let who = view.named(trigger.set.by);
    let set = trigger.set.time;
    let set = cx.timed(move |now| words::set_by(&who, set, now));
    column(look)
        .child(design::heading(
            "trigger-title",
            trigger.terms.words.clone(),
            1,
            look.theme,
        ))
        .child(stood)
        .children(silent)
        .children(judged)
        .children(notified.map(|who| fact(say!(last_notified), who)))
        .when(look.alone, |page| {
            page.child(fact(
                say!(group),
                group.unwrap_or_else(|| say!(ungrouped).to_owned()),
            ))
        })
        .when(!why.is_empty(), |page| page.child(why))
        .child(head("trigger-limits", say!(met_when), look))
        .child(limits(view, trigger, look))
        .children(trigger.open.map(|_| {
            div()
                .child(head("trigger-at-alert", say!(at_alert), look))
                .child(firing::crossed(view, trigger, look, cx))
        }))
        .child(head("trigger-wakes", say!(whom_it_wakes), look))
        .child(wakes(view, trigger, look))
        .child(head("trigger-times", say!(each_time_it_was_met), look))
        .child(times(view, trigger, look, cx))
        .child(design::quiet(set.unwrap_or_default(), look.theme))
        .children(question.map(|question| design::quiet(question, look.theme)))
        .children(in_its_place(view, trigger, look, cx))
        .children(refused(view, look))
        .children(ends(view, look, cx))
        .into_any_element()
}

/// Each limit in words, for how many readings it has to be so, and of what.
fn limits(view: &Triggers, trigger: &Trigger, look: Look) -> AnyElement {
    let terms = &trigger.terms;
    if !view.open.knows_its_figures() {
        return facts_to_come("trigger-limits-reading", terms.when.len(), look);
    }
    let limits = terms.when.iter().map(|part| {
        let (figure, limit) = words::test(part, true, |id| view.open.figure(id));
        div()
            .flex()
            .flex_wrap()
            .justify_between()
            .gap_x(design::space::BLOCK)
            .py(design::space::XS)
            .border_b_1()
            .border_color(look.theme.border)
            .child(design::mono(figure))
            .child(design::mono(limit))
    });
    let first = terms.when.first();
    let of = first.and_then(|part| view.open.figure(&part.figure));
    let of = of.map(|figure| &figure.of);
    let spelled = |things: &[String]| -> Vec<String> {
        let things = things.iter();
        let things = things.map(|thing| words::thing(of, thing, |account| view.named(account)));
        things.collect()
    };
    let about = words::about(of, &spelled(&terms.things), &spelled(&terms.except));
    let in_a_row = words::in_a_row(terms.readings);
    let absent = (!trigger.absent.is_empty()).then(|| {
        let things = spelled(&trigger.absent).join(", ");
        design::quiet(say!(no_value_now, things), look.theme)
    });
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .children(limits)
        .child(design::fact(
            say!(required),
            in_a_row,
            look.ladder,
            look.theme,
        ))
        .child(design::fact(
            say!(interval),
            say!(
                each_check,
                minutes = metrics_contract::EVERY / metrics_contract::MINUTE
            ),
            look.ladder,
            look.theme,
        ))
        .children(about.map(|about| design::quiet(about, look.theme)))
        .children(absent)
        .into_any_element()
}

fn wakes(view: &Triggers, trigger: &Trigger, look: Look) -> impl IntoElement + use<> {
    let wake = &trigger.terms.wake;
    let names: Vec<String> = wake.iter().map(|account| view.named(*account)).collect();
    let faces = wake.iter().map(|account| {
        let face = view.accounts.faces().of(*account);
        design::face(face, look.ladder.avatar_inline, look.theme)
    });
    let line = div()
        .flex()
        .items_center()
        .flex_wrap()
        .gap(design::space::SM)
        .children(faces)
        .child(names.join(" → "));
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .child(line)
        .child(design::quiet(say!(next_recipient), look.theme))
}

fn times(view: &Triggers, trigger: &Trigger, look: Look, cx: &mut Context<Triggers>) -> AnyElement {
    if trigger.firings == 0 {
        return design::quiet(say!(it_was_never_met), look.theme).into_any_element();
    }
    let list = Listed {
        id: "trigger-times-rows",
        more: "trigger-times-more",
        named: say!(each_time_it_was_met),
        held: |view| view.open.times.as_mut(),
        stands: |view| &mut view.open.stand,
        refused: |why| say!(this_did_not_read, why),
    };
    let held = view.open.times.as_ref();
    let rows = |times: &[Firing], cx: &mut Context<Triggers>| {
        let times = times.iter();
        times.map(|firing| time(view, firing, cx)).collect()
    };
    list.drawn(held, &view.open.stand, rows, look, cx)
}

fn time(view: &Triggers, firing: &Firing, cx: &mut Context<Triggers>) -> Row {
    let route = Route::Firing((firing.trigger, firing.n));
    let came = words::came_of_it(firing, &view.holder(firing));
    let firing = firing.clone();
    let id = format!("time-{}", firing.n);
    let when = cx.timed(move |now| words::from_to(&firing, now));
    Row {
        id,
        title: when.unwrap_or_default(),
        about: vec![came],
        address: view.link_to(route),
        press: Some(pressed(cx, move |view, cx| view.go(route, cx))),
    }
}

/// The trigger that stands in the place of this one, or the one it stands in the place of.
fn in_its_place(
    view: &Triggers,
    trigger: &Trigger,
    look: Look,
    cx: &mut Context<Triggers>,
) -> Option<impl IntoElement + use<>> {
    let other = view.open.other.ready()?.as_ref()?.trigger.id;
    let named = match trigger.in_place_of == Some(other) {
        true => say!(see_old_one),
        false => say!(see_what_replaced_it),
    };
    let open = pressed(cx, move |view, cx| view.go(Route::Trigger(other), cx));
    let open = design::button("trigger-other", named, look.ladder, look.theme, open);
    Some(verbs(look).child(open.kind(Kind::Quiet)))
}

/// It wakes nobody once it is ended, so it is asked twice.
fn ends(view: &Triggers, look: Look, cx: &mut Context<Triggers>) -> Option<AnyElement> {
    let (ladder, theme) = (look.ladder, look.theme);
    if !view.may_end() {
        return None;
    }
    if !view.open.is_ending {
        let end = pressed(cx, |view, cx| view.asks_to_end(true, cx));
        let end = design::button("trigger-end", say!(end_this_trigger), ladder, theme, end);
        let end = verbs(look).child(end.kind(Kind::Quiet));
        return Some(end.into_any_element());
    }
    let end = pressed(cx, |view, cx| view.end(cx));
    let end = design::button("trigger-end-yes", say!(end_trigger), ladder, theme, end)
        .kind(Kind::Danger)
        .busy(view.is_busy());
    let keep = pressed(cx, |view, cx| view.asks_to_end(false, cx));
    let keep = design::button(
        "trigger-end-no",
        say!(leave_it_as_it_is),
        ladder,
        theme,
        keep,
    );
    let part = div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .child(design::quiet(say!(what_ending_takes), theme))
        .child(verbs(look).child(keep.kind(Kind::Quiet)).child(end));
    Some(part.into_any_element())
}
