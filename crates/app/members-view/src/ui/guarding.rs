//! The top of the Approvals page, as both designs draw it: the switch that has each approval ask for the
//! reader, the way back it wants first, the keys that approve as them, and what a device that is none of
//! those offers.
use view::design::{Kind, Ladder, space};
use view::prelude::*;
use view::{Div, Rems, Stateful};

use super::lines::{head, refused, row, said};
use crate::Members;
use crate::approvals::Press;
use crate::guarding::Stage;
use crate::words;

const ID: &str = "approvals/guard";

/// The least the words of a row keep beside its button; with less, as on a phone, the button stands under them.
const WORDS: Rems = design::rem(220.);

pub(super) fn section(
    view: &Members,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    let Some(stage) = view.guarding.stage() else {
        return Vec::new();
    };
    let mut lines = match stage {
        Stage::Off {
            check,
            has_a_way_back,
        } => {
            let off = switch(view, check, false, has_a_way_back, cx, ladder, theme);
            let first = (!has_a_way_back).then(|| way_back(cx, ladder, theme));
            std::iter::once(off).chain(first).collect()
        }
        Stage::On(check) => vec![switch(view, check, true, true, cx, ladder, theme)],
        Stage::Beside(check) => {
            let asks = beside(view, check, cx, ladder, theme);
            let words = (view.words_approve()).then(|| by_words(cx, ladder, theme));
            std::iter::once(asks).chain(words).collect()
        }
        Stage::Elsewhere => {
            let nothing_here = said(say!(nothing_here_can_check).into(), ladder, theme);
            let line = row(format!("{ID}/elsewhere"), ladder, theme).child(nothing_here);
            vec![line.into_any_element()]
        }
    };
    let problem = view.acting.problem(Press::Guards);
    lines.extend(problem.map(|why| refused(format!("{ID}/refused"), why, ladder, theme)));
    lines.extend(guards(view, ladder, theme));
    lines
}

fn switch(
    view: &Members,
    check: PersonCheck,
    on: bool,
    may: bool,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let toggle = cx.listener(move |v: &mut Members, _: &ClickEvent, _, cx| match on {
        true => v.turn_guards_off(cx),
        false => v.turn_guards_on(cx),
    });
    let title = words::approve_with(check);
    let about = said(words::what_takes(check, on), ladder, theme);
    let stops = !on && view.guarding.a_computer_approves();
    let stops = stops.then(|| said(words::computers_stop_approving(check), ladder, theme));
    let is_free = may && !view.acting.is_busy(Press::Guards);
    let switch = design::switch(ID, title.clone(), on, is_free, ladder, theme, toggle);
    let words = design::row_words(design::row_title(title, ladder, theme));
    row(format!("{ID}/row"), ladder, theme)
        .child(words.child(about).children(stops))
        .child(switch)
        .into_any_element()
}

fn way_back(cx: &mut Context<Members>, ladder: &Ladder, theme: &Theme) -> AnyElement {
    let make = cx.listener(|v: &mut Members, _: &ClickEvent, _, cx| v.make_recovery_words(cx));
    let make = design::button(
        format!("{ID}/words/make"),
        say!(make_recovery_words),
        ladder,
        theme,
        make,
    );
    words_row(say!(write_these_down_first), make, ladder, theme)
}

/// What a device that is none of the keys has where no other one is at hand.
fn by_words(cx: &mut Context<Members>, ladder: &Ladder, theme: &Theme) -> AnyElement {
    let types = cx.listener(|v: &mut Members, _: &ClickEvent, _, cx| v.approve_here_by_words(cx));
    let types = design::button(
        format!("{ID}/words/type"),
        say!(type_recovery_words),
        ladder,
        theme,
        types,
    );
    words_row(say!(no_other_device_at_hand), types, ladder, theme)
}

fn words_row(
    about: impl Into<String>,
    button: impl IntoElement,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let title = say!(recovery_words).to_owned();
    offer("words", title, about.into(), ladder, theme)
        .child(button)
        .into_any_element()
}

/// A row that offers one press, to which its button is added.
fn offer(id: &str, title: String, about: String, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let title = design::row_title(title, ladder, theme);
    let words = design::row_words(title).child(said(about, ladder, theme));
    row(format!("{ID}/{id}"), ladder, theme)
        .flex_wrap()
        .gap_y(space::SM)
        .child(design::room(words, WORDS))
}

fn beside(
    view: &Members,
    check: PersonCheck,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let is_asked = view.guarding.is_asked();
    let about = match is_asked {
        true => say!(approve_it_with_one_of_these),
        false => say!(this_device_cant_approve_yet),
    };
    let ask = cx.listener(|v: &mut Members, _: &ClickEvent, _, cx| v.ask_to_guard_here(cx));
    let ask = (!is_asked).then(|| {
        design::button(
            format!("{ID}/here"),
            words::use_here(check),
            ladder,
            theme,
            ask,
        )
        .kind(Kind::Outline)
        .enabled(!view.acting.is_busy(Press::Guards))
    });
    let title = words::approve_with(check);
    offer("row", title, about.into(), ladder, theme)
        .children(ask)
        .into_any_element()
}

fn guards(view: &Members, ladder: &Ladder, theme: &Theme) -> Vec<AnyElement> {
    let guards = view.guarding.guards();
    if guards.is_empty() {
        return Vec::new();
    }
    let title = say!(these_approve_as_you).into();
    let mut lines = vec![head("approvals/guards", title, None, ladder, theme)];
    let numbered = guards.iter().enumerate();
    lines.extend(numbered.map(|(index, guard)| {
        let id = format!("{ID}/{}", abi::hex(&guard.key));
        let this_device = view.guarding.is_here(guard).then(|| {
            let id = format!("{id}/this");
            design::badge(
                id,
                say!(this_device),
                ladder,
                theme.accent,
                theme.accent_soft,
            )
        });
        let title = guard.label.clone();
        let title = title.unwrap_or_else(|| match view.guarding.is_words(guard) {
            true => say!(recovery_words).into(),
            false => words::device(index),
        });
        let title = design::row_title(title, ladder, theme);
        row(id, ladder, theme)
            .child(design::row_words(title))
            .children(this_device)
            .into_any_element()
    }));
    lines
}
