//! A number whose digits roll to the next one, a wheel a digit, the last place first. A wheel is one
//! run of every digit moved behind a box one line tall, so a number first shown stands still, each
//! change plays once from the digit that stood, and the view keeps nothing of what it was.
use super::{Type, eases};
use crate::prelude::*;
use crate::wire::{Curve, Timing};
use crate::{Div, Rems, Stateful};
use gpui::relative;

const DIGITS: &str = "0\n1\n2\n3\n4\n5\n6\n7\n8\n9";
pub(super) const ROLL_STAGGER_MS: u32 = 40;
pub(super) const ROLL: Timing = Timing {
    duration_ms: 420,
    delay_ms: 0,
    curve: Curve {
        bezier: Some([0.3, 0.0, 0.1, 1.0]),
        spring_damping: None,
        steps: None,
    },
};

fn wheel(digit: u32, digits_after: u32, line: Rems) -> Stateful<Div> {
    let turn = Timing {
        delay_ms: ROLL_STAGGER_MS * digits_after,
        ..ROLL
    };
    let run = div()
        .id("run")
        .relative()
        .top(relative(-(digit as f32)))
        .flex_none()
        .text_center()
        .motion(eases(turn))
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
    let value = value.into();
    let line = role.line_h();
    let mut digits_after = value.chars().filter(char::is_ascii_digit).count() as u32;
    let places: Vec<AnyElement> = value
        .chars()
        .map(|letter| match letter.to_digit(10) {
            Some(digit) => {
                digits_after -= 1;
                wheel(digit, digits_after, line).into_any_element()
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
