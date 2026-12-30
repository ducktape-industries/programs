//! The top of the Approvals pane, as both designs draw it: the switch that has each approval ask for the
//! reader, the way back it wants first, the keys that approve as them, and what a device that is none of
//! those offers.
use view::design::{Kind, Ladder};
use view::prelude::*;

use super::trust::{head, refused, row, said};
use crate::Settings;
use crate::guarding::Stage;
use crate::words;

const ID: &str = "settings/approvals/guard";

pub(super) fn section(
    view: &Settings,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    let Some(stage) = view.guarding_stage() else {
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
    let problem = view.guarding.problem();
    lines.extend(problem.map(|why| refused(format!("{ID}/refused"), why, ladder, theme)));
    lines.extend(guards(view, ladder, theme));
    lines
}

fn switch(
    view: &Settings,
    check: PersonCheck,
    on: bool,
    may: bool,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let toggle = cx.listener(move |v: &mut Settings, _: &ClickEvent, _, cx| match on {
        true => v.turn_guarding_off(cx),
        false => v.turn_guarding_on(cx),
    });
    let title = words::approve_with(check);
    let about = said(words::what_takes(check, on), ladder, theme);
    let is_free = may && !view.guarding.is_busy();
    let switch = design::switch(ID, title.clone(), on, is_free, ladder, theme, toggle);
    row(format!("{ID}/row"), ladder, theme)
        .child(design::row_words(design::row_title(title, ladder, theme)).child(about))
        .child(switch)
        .into_any_element()
}

fn way_back(cx: &mut Context<Settings>, ladder: &Ladder, theme: &Theme) -> AnyElement {
    let make = cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| v.make_recovery_words(cx));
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
fn by_words(cx: &mut Context<Settings>, ladder: &Ladder, theme: &Theme) -> AnyElement {
    let types = cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| v.approve_here_by_words(cx));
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
    let title = design::row_title(say!(recovery_words), ladder, theme);
    let about = said(about.into(), ladder, theme);
    row(format!("{ID}/words"), ladder, theme)
        .child(design::row_words(title).child(about))
        .child(button)
        .into_any_element()
}

fn beside(
    view: &Settings,
    check: PersonCheck,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let is_asked = view.guarding.is_asked();
    let about = match is_asked {
        true => say!(approve_it_with_one_of_these),
        false => say!(this_device_cant_approve_yet),
    };
    let ask = cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| v.ask_to_guard_here(cx));
    let ask = (!is_asked).then(|| {
        design::button(
            format!("{ID}/here"),
            words::use_here(check),
            ladder,
            theme,
            ask,
        )
        .kind(Kind::Outline)
        .enabled(!view.guarding.is_busy())
    });
    let title = design::row_title(words::approve_with(check), ladder, theme);
    row(format!("{ID}/row"), ladder, theme)
        .child(design::row_words(title).child(said(about.into(), ladder, theme)))
        .children(ask)
        .into_any_element()
}

fn guards(view: &Settings, ladder: &Ladder, theme: &Theme) -> Vec<AnyElement> {
    let guards = view.guarding.guards();
    if guards.is_empty() {
        return Vec::new();
    }
    let title = say!(these_approve_as_you).into();
    let mut lines = vec![head(
        "settings/approvals/guards",
        title,
        None,
        ladder,
        theme,
    )];
    let numbered = guards.iter().enumerate();
    lines.extend(numbered.map(|(index, guard)| {
        let id = format!("{ID}/{}", abi::hex(&guard.key));
        let this_device = view.guarding.is_here(guard).then(|| {
            let id = format!("{id}/this");
            design::badge(
                id,
                words::THIS_DEVICE,
                ladder,
                theme.accent,
                theme.accent_soft,
            )
        });
        let title = words::key_label(guard.label.as_deref(), index);
        let title = design::row_title(title, ladder, theme);
        row(id, ladder, theme)
            .child(design::row_words(title))
            .children(this_device)
            .into_any_element()
    }));
    lines
}
