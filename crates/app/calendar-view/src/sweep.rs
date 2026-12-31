//! A time swept over the empty hours with the pointer: letting go of it opens the form of an event
//! that takes just as long.
use view::prelude::*;
use view::{Bounds, Pixels};

use crate::Calendar;
use crate::days::{At, Day, FULL, Minute, QUARTER};
use crate::moves::PRESS;

#[derive(Default)]
pub(crate) struct Sweep {
    /// Where the hours lie on the screen, however far they are scrolled.
    ground: Bounds<Pixels>,
    held: Option<Held>,
}

struct Held {
    day: Day,
    pressed: Pixels,
    pointer: Pixels,
    /// It strayed from where it was pressed, so it is no press.
    strayed: bool,
}

impl Sweep {
    pub(crate) fn lies(&mut self, ground: Bounds<Pixels>) {
        self.ground = ground;
    }

    /// Whether the button is down on an empty hour.
    pub(crate) fn is_held(&self) -> bool {
        self.held.is_some()
    }

    /// The time that is swept over, from quarter to quarter, whichever way the pointer went.
    pub(crate) fn time(&self) -> Option<(At, At)> {
        let held = self.held.as_ref().filter(|held| held.strayed)?;
        let quarters = (FULL / QUARTER) as f32;
        let quarter = |y: Pixels| {
            let down = (y - self.ground.origin.y) / self.ground.size.height.max(px(1.));
            (down * quarters).round().clamp(0., quarters) as Minute
        };
        let (one, other) = (quarter(held.pressed), quarter(held.pointer));
        let from = one.min(other).min(FULL / QUARTER - 1);
        let to = one.max(other).max(from + 1);
        let at = |quarter: Minute| At::of(held.day, quarter * QUARTER);
        Some((at(from), at(to)))
    }
}

impl Calendar {
    pub(crate) fn begins_a_sweep(
        &mut self,
        day: Day,
        press: &MouseDownEvent,
        cx: &mut Context<Self>,
    ) {
        self.sweep.held = Some(Held {
            day,
            pressed: press.position.y,
            pointer: press.position.y,
            strayed: false,
        });
        cx.notify();
    }

    pub(crate) fn sweeps_on(&mut self, moved: &MouseMoveEvent, cx: &mut Context<Self>) {
        let is_down = moved.pressed_button == Some(MouseButton::Left);
        let Some(held) = self.sweep.held.as_mut().filter(|_| is_down) else {
            // the button was let go of where nobody told of it
            self.sweep.held = None;
            return cx.notify();
        };
        held.pointer = moved.position.y;
        held.strayed |= f32::from(held.pointer - held.pressed).abs() >= PRESS;
        if held.strayed {
            cx.notify();
        }
    }

    /// What was swept over is let go of. A press is told by the hour it was made on.
    pub(crate) fn ends_the_sweep(&mut self, up: &MouseUpEvent, cx: &mut Context<Self>) {
        if let Some(held) = &mut self.sweep.held {
            held.pointer = up.position.y;
        }
        let time = self.sweep.time();
        self.sweep.held = None;
        if let Some((from, to)) = time {
            self.makes_from(from, to, Some(from), cx);
        }
        cx.notify();
    }

    /// An empty hour was pressed. Where the pointer strayed within it, what it swept over is made.
    pub(crate) fn presses_an_hour(&mut self, at: At, cx: &mut Context<Self>) {
        self.sweep.held = None;
        if self.form.is_none() {
            self.makes(Some(at), cx);
        }
    }
}
