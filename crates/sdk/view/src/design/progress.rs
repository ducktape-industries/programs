//! What a view draws while work is under way, one mark per kind of wait: the loading circle while
//! the reader waits on what they or their screen asked for, three dots while someone else is under
//! way and nothing of the reader's waits on it. A line a mark follows carries its own id.
use super::*;
use crate::motion::{Leg, Motion, Pose};
use crate::wire::{Curve, Timing};
use gpui::StyleRefinement;

pub const LOADING_CIRCLE: &str = "loader-circle";
pub const DOT_STEP_MS: u32 = 400;
const DOTS: u32 = 3;
// gpui-kit's skeleton dims its secondary bars to half: an unlit dot on a ground of its own tone.
const UNLIT: f32 = 0.5;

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
    let side = rem(::design::height::ICON);
    div()
        .flex_none()
        .size(side)
        .child(icon(LOADING_CIRCLE, side).text_color(tone))
        .id(id)
        .role(Role::Image)
        .aria_label(label)
        .motion(turns())
}

pub fn spinner_after<E: Styled + ParentElement>(
    line: Stateful<E>,
    label: impl Into<SharedString>,
    theme: &Theme,
) -> Stateful<E> {
    line.flex()
        .items_center()
        .gap(space::XS)
        .child(spinner("spinner", label, theme))
}

pub fn waiting(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    theme: &Theme,
) -> Stateful<Div> {
    let text = text.into();
    spinner_after(quiet(text.clone(), theme).id(id), text, theme)
        .role(Role::Status)
        .aria_live(gpui::accesskit::Live::Polite)
}

pub fn dots(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    theme: &Theme,
) -> Stateful<Div> {
    lit_in_turn(id, label, theme.faint, theme.foreground)
}

pub fn dots_toned(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    lit: Hsla,
) -> Stateful<Div> {
    lit_in_turn(id, label, lit.opacity(UNLIT), lit)
}

pub fn dots_after<E: Styled + ParentElement>(
    line: Stateful<E>,
    label: impl Into<SharedString>,
    theme: &Theme,
) -> Stateful<E> {
    line.flex()
        .items_center()
        .gap(space::XS)
        .child(dots("dots", label, theme))
}

fn lit_in_turn(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    unlit: Hsla,
    lit: Hsla,
) -> Stateful<Div> {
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
        .role(Role::Image)
        .aria_label(label)
}

fn dims_after_its_turn(place: u32, unlit: Hsla) -> Motion {
    Motion {
        repeat: Some(Leg {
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
            alternate: false,
        }),
        ..Default::default()
    }
}
