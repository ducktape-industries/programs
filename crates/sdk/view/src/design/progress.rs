//! What a view draws while work is under way, one form per kind of wait. A wait that failed ends in
//! `refused`, with the way to try again. A line a mark follows carries its own id.
use super::*;
use crate::motion::{Light, Motion, Pose, Repeat};
use crate::wire::{Curve, Timing};
use gpui::StyleRefinement;

pub const LOADING_CIRCLE: &str = "loader-circle";
pub const DOT_STEP_MS: u32 = 400;
const DOTS: u32 = 3;
// gpui-kit's skeleton dims its secondary bars to half: an unlit dot on a ground of its own tone.
const UNLIT: f32 = 0.5;
pub const DONE: &str = "check";
pub const FAILED: &str = "circle-x";
const GLEAM: Light = Light {
    rest: 0.5,
    reach: 54.,
};
const GLEAMS: Timing = Timing {
    duration_ms: 1900,
    delay_ms: 0,
    curve: Curve {
        bezier: None,
        spring_damping: None,
        steps: Some(57),
    },
};
const RUN: f32 = 0.4;
const RUN_HEIGHT: Rems = rem(2.);
const RUNS: Timing = Timing {
    duration_ms: 1200,
    ..PULSE
};

pub fn spinner(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    theme: &Theme,
) -> Stateful<Div> {
    spinner_toned(id, label, theme.muted)
}

pub fn spinner_toned(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    tone: Hsla,
) -> Stateful<Div> {
    spinner_sized(id, label, rem(::design::height::ICON), tone)
}

pub fn spinner_sized(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    side: Rems,
    tone: Hsla,
) -> Stateful<Div> {
    turning(id, side, tone).role(Role::Image).aria_label(label)
}

pub(super) fn turning(id: impl Into<ElementId>, side: Rems, tone: Hsla) -> Stateful<Div> {
    div()
        .flex_none()
        .size(side)
        .child(icon(LOADING_CIRCLE, side).text_color(tone))
        .id(id)
        .motion(turns())
}

pub fn spinner_after<E: Styled + ParentElement>(line: Stateful<E>, theme: &Theme) -> Stateful<E> {
    let circle = turning("spinner", rem(::design::height::ICON), theme.muted);
    line.flex().items_center().gap(space::XS).child(circle)
}

pub fn reading(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    theme: &Theme,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .role(Role::Status)
        .aria_live(gpui::accesskit::Live::Polite)
        .aria_value(label)
        .aria_busy(true)
        .child(turning("spinner", rem(::design::height::ICON), theme.muted))
        .motion(shows_if_it_lasts())
}

pub fn under_way(
    id: impl Into<ElementId>,
    words: impl Into<SharedString>,
    theme: &Theme,
) -> Stateful<Div> {
    spinner_after(quiet(words, theme).id(id), theme)
        .role(Role::Status)
        .aria_live(gpui::accesskit::Live::Polite)
        .motion(shows_if_it_lasts())
}

pub fn dots(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    theme: &Theme,
) -> Stateful<Div> {
    lit_in_turn(id, theme.faint, theme.foreground)
        .role(Role::Image)
        .aria_label(label)
}

pub fn dots_toned(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    lit: Hsla,
) -> Stateful<Div> {
    lit_in_turn(id, lit.opacity(UNLIT), lit)
        .role(Role::Image)
        .aria_label(label)
}

pub fn dots_after<E: Styled + ParentElement>(line: Stateful<E>, theme: &Theme) -> Stateful<E> {
    let dots = lit_in_turn("dots", theme.faint, theme.foreground);
    line.flex().items_center().gap(space::XS).child(dots)
}

pub fn gleams(words: Stateful<Div>, tone: Hsla, theme: &Theme) -> Stateful<Div> {
    let mut faint = StyleRefinement::default();
    faint.text.color = Some(theme.muted);
    words.text_color(tone).motion(Motion {
        repeat: Some(Repeat {
            pose: Pose {
                style: Some(faint),
                ..Default::default()
            },
            timing: GLEAMS,
            alternate: true,
            light: Some(GLEAM),
        }),
        ..Default::default()
    })
}

pub fn unconfirmed<E: Styled>(said: E, theme: &Theme) -> E {
    said.text_color(theme.muted)
}

pub fn top_bar(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    theme: &Theme,
) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Status)
        .aria_live(gpui::accesskit::Live::Polite)
        .aria_value(label)
        .aria_busy(true)
        .absolute()
        .top_0()
        .left_0()
        .w_full()
        .h(RUN_HEIGHT)
        .overflow_hidden()
        .child(
            div()
                .id("run")
                .absolute()
                .top_0()
                .left(gpui::relative(-RUN))
                .w(gpui::relative(RUN))
                .h_full()
                .bg(theme.foreground)
                .motion(runs_across()),
        )
}

fn runs_across() -> Motion {
    let mut across = StyleRefinement::default();
    across.inset.left = Some(gpui::relative(1.).into());
    Motion {
        repeat: Some(Repeat {
            pose: Pose {
                style: Some(across),
                ..Default::default()
            },
            timing: RUNS,
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn lit_in_turn(id: impl Into<ElementId>, unlit: Hsla, lit: Hsla) -> Stateful<Div> {
    let dot = rem(::design::spacing::XXS);
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(dot)
        .children((0..DOTS).map(|place| {
            div()
                .id(SharedString::from(format!("dot-{place}")))
                .size(dot)
                .flex_none()
                .rounded_full()
                .bg(lit)
                .motion(dims_after_its_turn(place, unlit))
        }))
        .id(id)
}

fn dims_after_its_turn(place: u32, unlit: Hsla) -> Motion {
    Motion {
        repeat: Some(Repeat {
            pose: Pose {
                style: Some(StyleRefinement {
                    background: Some(unlit.into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            timing: Timing {
                duration_ms: DOT_STEP_MS * DOTS,
                delay_ms: DOT_STEP_MS * place,
                curve: Curve {
                    steps: Some(DOTS),
                    ..Default::default()
                },
            },
            ..Default::default()
        }),
        ..Default::default()
    }
}
