//! A thing that a finger takes from one day of a list to another. A hold lifts it, the days say where they lie for
//! as long, and it moves to the day it is let go on, at the same hour. Let go where it was held, it opens its
//! menu.
use std::collections::BTreeMap;

use view::design::MenuOrigin;
use view::methods::Haptic;
use view::prelude::*;
use view::{Bounds, Pixels, Point};

use crate::Calendar;
use crate::days::Day;
use crate::held::{Of, Span};
use crate::laid::touches;
use crate::moves::{Drag, Went};
use crate::offers::On;

/// Where each part of a day lies, its name and what it holds, by its id.
pub(crate) type Lies = BTreeMap<SharedString, (Day, Bounds<Pixels>)>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Finger {
    /// The day whose row it holds.
    from: Day,
    /// The day it is over, once it was over another one than that.
    over: Option<Day>,
    pressed: Point<Pixels>,
    at: Point<Pixels>,
}

impl Finger {
    pub(crate) fn is_press(&self) -> bool {
        self.over.is_none()
    }

    pub(crate) fn days(&self) -> Day {
        self.over.map_or(0, |over| over - self.from)
    }
}

impl Calendar {
    fn finger(&self) -> Option<(&Of, &Finger)> {
        match self.drag.as_ref()? {
            Drag {
                of,
                went: Went::Finger(finger),
                ..
            } => Some((of, finger)),
            _ => None,
        }
    }

    pub(crate) fn has_a_finger_over_it(&self) -> bool {
        self.finger().is_some()
    }

    /// Whether what a finger holds goes to this day if it is let go now.
    pub(crate) fn lands_on(&self, day: Day) -> bool {
        self.finger()
            .is_some_and(|(_, finger)| (finger.over == Some(day)) & (finger.from != day))
    }

    /// How far down a finger took the row that a thing has on a day.
    pub(crate) fn is_lifted(&self, of: &Of, day: Day) -> Option<Pixels> {
        let (held, finger) = self.finger()?;
        let is_it = (held == of) & (finger.from == day);
        is_it.then(|| finger.at.y - finger.pressed.y)
    }

    /// Whether a finger takes a thing along.
    pub(crate) fn is_taken_along(&self, of: &Of) -> bool {
        let is_a_list = self.alone & matches!(self.span(), Span::Day | Span::Week);
        let drawn = self.held.find(of).and_then(|item| self.drawn(item));
        is_a_list & drawn.is_some_and(|drawn| drawn.moves)
    }

    /// A finger rests on something: it lifts what it can take to another day, and opens the menu of anything
    /// else.
    pub(crate) fn is_held(
        &mut self,
        (on, from): (On, SharedString),
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match on {
            On::Thing(of, day) if self.is_taken_along(&of) => {
                self.lies.clear();
                self.drag = Some(Drag {
                    of,
                    is_end: false,
                    went: Went::Finger(Finger {
                        from: day,
                        over: None,
                        pressed: at,
                        at,
                    }),
                });
                cx.notify();
            }
            on => self.opens_here((on, from), MenuOrigin::Row, window, cx),
        }
    }

    pub(crate) fn takes_along(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let mut days = self.lies.values();
        let under = days.find(|(_, lies)| (lies.top()..lies.bottom()).contains(&at.y));
        let under = under.map(|(day, _)| *day);
        let Some(Drag {
            went: Went::Finger(finger),
            ..
        }) = &mut self.drag
        else {
            return;
        };
        let was = finger.over;
        let day = under.unwrap_or(finger.from);
        finger.at = at;
        finger.over = was.or((day != finger.from).then_some(day)).map(|_| day);
        if finger.over != was {
            cx.haptic(Haptic::Tick);
        }
        cx.notify();
    }

    /// The finger left the screen.
    pub(crate) fn puts_down(
        &mut self,
        (on, from): (On, SharedString),
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.takes_along(at, cx);
        let is_a_finger = |drag: &mut Drag| matches!(drag.went, Went::Finger(_));
        let Some(drag) = self.drag.take_if(is_a_finger) else {
            return;
        };
        match drag.is_press() {
            true => self.opens_here((on, from), MenuOrigin::Row, window, cx),
            false => self.rests(&drag, cx),
        }
    }

    pub(crate) fn puts_back_what_is_held(&mut self, cx: &mut Context<Self>) {
        self.drag = None;
        cx.notify();
    }

    /// The row under a finger is what hears it. Once somebody moved the thing off that day there is none.
    pub(crate) fn drops_what_is_gone(&mut self) {
        let Some((of, finger)) = self.finger() else {
            return;
        };
        let days = self.held.find(of).and_then(touches);
        let is_there = days.is_some_and(|(first, last)| (first..=last).contains(&finger.from));
        if !is_there {
            self.drag = None;
        }
    }
}
