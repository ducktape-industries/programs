//! A number whose digits roll to the next one, a wheel a digit, the last place first. A wheel is one
//! run of every digit moved behind a box one line tall, so a number first shown stands still, each
//! change plays once from the digit that stood, and the view keeps nothing of what it was. Every wheel
//! is as wide as the widest digit, so what stands beside a number stays as it turns; its first digit
//! stands against the next one, since the room round a narrow 1 would read as a space.
use super::{Type, clears_from, eases};
use crate::motion::Motion;
use crate::prelude::*;
use crate::wire::{Curve, Timing};
use crate::{Div, Rems, Stateful};
use gpui::{StyleRefinement, TextAlign, relative};

const DIGITS: &str = "0\n1\n2\n3\n4\n5\n6\n7\n8\n9";
pub const ROLL_STAGGER_MS: u32 = 40;
pub const ROLL: Timing = Timing {
    duration_ms: 420,
    delay_ms: 0,
    curve: Curve {
        bezier: Some([0.3, 0.0, 0.1, 1.0]),
        spring_damping: None,
        steps: None,
    },
};

pub const COUNT: Timing = Timing {
    duration_ms: 900,
    delay_ms: 0,
    curve: Curve {
        bezier: Some([0.2, 0.6, 0.35, 1.0]),
        spring_damping: None,
        steps: None,
    },
};

fn wheel(
    digit: u32,
    digits_after: u32,
    side: TextAlign,
    line: Rems,
    counts_after: Option<u32>,
) -> Stateful<Div> {
    let turn = Timing {
        delay_ms: ROLL_STAGGER_MS * digits_after,
        ..ROLL
    };
    let zero = StyleRefinement::default().top(relative(0.));
    let counts = |delay_ms| clears_from(zero, Timing { delay_ms, ..COUNT }).enter;
    let turns = Motion {
        enter: counts_after.and_then(counts),
        ..eases(turn)
    };
    let run = div()
        .id("run")
        .relative()
        .top(relative(-(digit as f32)))
        .flex_none()
        .text_align(side)
        .motion(turns)
        .child(DIGITS);
    div()
        .id(("wheel", digits_after))
        .flex_none()
        .h(line)
        .overflow_hidden()
        .child(run)
}

pub fn rolling(
    id: impl Into<ElementId>,
    value: impl Into<SharedString>,
    role: Type,
) -> Stateful<Div> {
    wheels(id, value, role, None)
}

pub fn rolling_up(
    id: impl Into<ElementId>,
    value: impl Into<SharedString>,
    role: Type,
    delay_ms: u32,
) -> Stateful<Div> {
    wheels(id, value, role, Some(delay_ms))
}

fn wheels(
    id: impl Into<ElementId>,
    value: impl Into<SharedString>,
    role: Type,
    counts_after: Option<u32>,
) -> Stateful<Div> {
    let value = value.into();
    let line = role.line_h();
    let digits = value.chars().filter(char::is_ascii_digit).count() as u32;
    let mut digits_after = digits;
    let places: Vec<AnyElement> = value
        .chars()
        .map(|letter| match letter.to_digit(10) {
            Some(digit) => {
                let leads_another = digits_after == digits && digits > 1;
                let side = match leads_another {
                    true => TextAlign::Right,
                    false => TextAlign::Center,
                };
                digits_after -= 1;
                wheel(digit, digits_after, side, line, counts_after).into_any_element()
            }
            None => div()
                .flex_none()
                .whitespace_nowrap()
                .child(SharedString::from(letter.to_string()))
                .into_any_element(),
        })
        .collect();
    div()
        .id(id)
        .role(Role::Label)
        .aria_label(value)
        .flex()
        .flex_none()
        .text_type(Type {
            line: Some(line),
            ..role
        })
        .children(places)
}
