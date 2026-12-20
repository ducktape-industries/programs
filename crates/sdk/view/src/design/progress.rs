//! The in-progress mark: three dots lit in turn, each lit for its own step and dimming over the two
//! after it by a stepped motion the host repeats, drawn exactly while a view's state says work is
//! under way. A line the mark follows carries its own id, so the mark is filed under that line.
use super::*;
use crate::motion::{Leg, Motion, Pose};
use crate::wire::{Curve, Timing};
use gpui::StyleRefinement;

pub const IN_PROGRESS_STEP_MS: u32 = 400;
const DOTS: u32 = 3;
// gpui-kit's skeleton dims its secondary bars to half: an unlit dot on a ground of its own tone.
const UNLIT: f32 = 0.5;

pub fn in_progress(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    theme: &Theme,
) -> Stateful<Div> {
    dots(id, label, theme.faint, theme.foreground)
}

pub fn in_progress_toned(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    lit: Hsla,
) -> Stateful<Div> {
    dots(id, label, lit.opacity(UNLIT), lit)
}

fn dots(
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
                duration_ms: IN_PROGRESS_STEP_MS * DOTS,
                delay_ms: IN_PROGRESS_STEP_MS * place,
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

pub fn in_progress_after<E: Styled + ParentElement>(
    line: Stateful<E>,
    label: impl Into<SharedString>,
    theme: &Theme,
) -> Stateful<E> {
    line.flex()
        .items_center()
        .gap(space::XS)
        .child(in_progress("dots", label, theme))
}

pub fn waiting(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    theme: &Theme,
) -> Stateful<Div> {
    let text = text.into();
    in_progress_after(quiet(text.clone(), theme).id(id), text, theme)
        .role(Role::Status)
        .aria_live(gpui::accesskit::Live::Polite)
}
