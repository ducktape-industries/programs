//! Looking closer at a screen someone shares: two fingers, a wheel, two presses or the keys bring
//! a part of it closer, and a hand moves it about. How close you look is your window's alone;
//! where the picture lies then (`Call::lies`) is what `pointing` points over.
use view::closer::Closer;
use view::prelude::*;
use view::{Div, Point, ScrollDelta, Stateful, TouchPhase};

use crate::Huddle;
use crate::call::Call;
use crate::words;

const TWO_PRESSES: f32 = 2.5;
const A_KEY: f32 = 2.;

const A_LINE: f32 = 20.;
const WHEEL: f32 = 300.;
const BROWSER_PINCH: f32 = 100.;
const MOST_AT_ONCE: f32 = 0.4;

const IN_SIGHT: f32 = 0.1;

const CARRYING: [MouseButton; 2] = [MouseButton::Right, MouseButton::Middle];

#[derive(Clone, Copy)]
pub(crate) enum Look {
    Closer,
    Further,
    Whole,
}

/// A screen someone shares: what its piece told, and how close you look at it.
#[derive(Default)]
pub(crate) struct Watched {
    pub(crate) told: MediaState,
    closer: Option<Closer>,
    carried: Option<Point<Pixels>>,
    trackpad: bool,
}

impl Call {
    pub(crate) fn closer(&self, screen: u64) -> Option<Closer> {
        let held = self.screens.get(&screen)?.closer?;
        self.in_room(screen)?.keeps(held)
    }

    pub(crate) fn looks_closer(&self) -> bool {
        let shown = self.shown_screen();
        shown.is_some_and(|screen| self.closer(screen).is_some())
    }

    pub(crate) fn drawn_closer(&self, screen: u64) -> Option<Bounds<Pixels>> {
        let closer = self.closer(screen)?;
        Some(self.in_room(screen)?.lies(Some(closer)))
    }
}

impl Huddle {
    fn holds(&mut self, screen: u64, closer: Option<Closer>, cx: &mut Context<Self>) {
        let call = self.call.as_mut();
        let Some(watched) = call.and_then(|call| call.screens.get_mut(&screen)) else {
            return;
        };
        if watched.closer != closer {
            watched.closer = closer;
            cx.notify();
        }
    }

    fn zooms(&mut self, screen: u64, by: f32, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(call) = &self.call else { return };
        let Some((room, frame)) = call.in_room(screen).zip(call.frame()) else {
            return;
        };
        let closer = room.zoomed(call.closer(screen), by, at - frame.origin);
        self.holds(screen, closer, cx);
    }

    fn carries(&mut self, screen: u64, by: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(call) = &self.call else { return };
        let Some(room) = call.in_room(screen) else {
            return;
        };
        let closer = room.moved(call.closer(screen), by);
        self.holds(screen, closer, cx);
    }

    fn pressed_twice(&mut self, screen: u64, at: Point<Pixels>, cx: &mut Context<Self>) {
        let closer = (self.call.as_ref()).and_then(|call| call.closer(screen));
        match closer {
            Some(_) => self.holds(screen, None, cx),
            None => self.zooms(screen, TWO_PRESSES, at, cx),
        }
        self.points_under(screen, at, cx);
    }

    fn pinched(&mut self, screen: u64, event: &PinchEvent, cx: &mut Context<Self>) {
        let call = self.call.as_mut();
        let Some(watched) = call.and_then(|call| call.screens.get_mut(&screen)) else {
            return;
        };
        let at = event.position;
        match event.phase {
            TouchPhase::Started => watched.carried = Some(at),
            TouchPhase::Moved if by_the_finger_left_of_two(event) => {}
            TouchPhase::Moved => {
                let from = watched.carried.replace(at).unwrap_or(at);
                self.carries(screen, at - from, cx);
                self.zooms(screen, 1. + event.delta, at, cx);
                self.points_under(screen, at, cx);
            }
            TouchPhase::Ended | TouchPhase::Cancelled => watched.carried = None,
        }
    }

    fn scrolled(&mut self, screen: u64, event: &ScrollWheelEvent, cx: &mut Context<Self>) {
        let call = self.call.as_mut();
        let Some(watched) = call.and_then(|call| call.screens.get_mut(&screen)) else {
            return;
        };
        watched.trackpad |= matches!(event.touch_phase, TouchPhase::Started);
        let slides = watched.trackpad & matches!(event.delta, ScrollDelta::Pixels(_));
        let pinches = event.modifiers.control | event.modifiers.platform;
        let by = event.delta.pixel_delta(px(A_LINE));
        let turned = f32::from(by.y);
        let at = event.position;
        match (pinches, slides) {
            (true, _) => {
                let once = (turned / BROWSER_PINCH).clamp(-MOST_AT_ONCE, MOST_AT_ONCE);
                self.zooms(screen, once.exp(), at, cx)
            }
            (false, true) => self.carries(screen, by, cx),
            (false, false) => self.zooms(screen, (turned / WHEEL).exp(), at, cx),
        }
        self.points_under(screen, at, cx);
    }

    pub(crate) fn is_carrying(&self, screen: u64, event: &MouseMoveEvent) -> bool {
        let closer = (self.call.as_ref()).and_then(|call| call.closer(screen));
        let button = event.pressed_button;
        closer.is_some() & button.is_some_and(|button| CARRYING.contains(&button))
    }

    fn dragged(&mut self, screen: u64, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let at = event.position;
        let hold = self.is_carrying(screen, event).then_some(at);
        let call = self.call.as_mut();
        let Some(watched) = call.and_then(|call| call.screens.get_mut(&screen)) else {
            return;
        };
        let from = std::mem::replace(&mut watched.carried, hold);
        if let (Some(from), Some(_)) = (from, hold) {
            self.carries(screen, at - from, cx);
            self.points_under(screen, at, cx);
        }
    }

    pub(crate) fn looks_by_key(&mut self, screen: u64, look: Look, cx: &mut Context<Self>) {
        match (look, self.looks_at(screen)) {
            (Look::Whole, _) => self.holds(screen, None, cx),
            (Look::Further, Some(at)) => self.zooms(screen, 1. / A_KEY, at, cx),
            (Look::Closer, Some(at)) => self.zooms(screen, A_KEY, at, cx),
            (_, None) => return,
        }
        let Some(call) = &self.call else { return };
        if let Some(room) = call.in_room(screen) {
            let times = room.times(call.closer(screen));
            self.telling.results.say(words::zoomed(times));
        }
    }

    pub(crate) fn brings_in_sight(
        &mut self,
        screen: u64,
        at: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let call = self.call.as_ref();
        let Some(frame) = call.and_then(Call::frame) else {
            return;
        };
        let into = |at: Pixels, side: Pixels| {
            let edge = side * IN_SIGHT;
            at.clamp(edge, side - edge) - at
        };
        let at = at - frame.origin;
        let by = Point {
            x: into(at.x, frame.size.width),
            y: into(at.y, frame.size.height),
        };
        self.carries(screen, by, cx);
    }
}

pub(crate) fn hears_your_hands(
    shared: Stateful<Div>,
    screen: u64,
    closer: bool,
    touch: bool,
    cx: &mut Context<Huddle>,
) -> Stateful<Div> {
    let shared = shared
        .on_pinch(
            cx.listener(move |view: &mut Huddle, event: &PinchEvent, _, cx| {
                view.pinched(screen, event, cx)
            }),
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |view: &mut Huddle, event: &MouseDownEvent, _, cx| {
                if twice(event) {
                    view.pressed_twice(screen, event.position, cx)
                }
            }),
        );
    if touch {
        let slides = cx.listener(move |view: &mut Huddle, event: &ScrollWheelEvent, _, cx| {
            view.carries(screen, event.delta.pixel_delta(px(A_LINE)), cx)
        });
        return shared.when(closer, |shared| shared.on_scroll_wheel(slides));
    }
    let shared = shared.on_scroll_wheel(cx.listener(
        move |view: &mut Huddle, event: &ScrollWheelEvent, _, cx| view.scrolled(screen, event, cx),
    ));
    if !closer {
        return shared;
    }
    shared.on_mouse_move(
        cx.listener(move |view: &mut Huddle, event: &MouseMoveEvent, _, cx| {
            view.dragged(screen, event, cx)
        }),
    )
}

pub(crate) fn twice(press: &MouseDownEvent) -> bool {
    press.click_count.is_multiple_of(2)
}

fn by_the_finger_left_of_two(pinch: &PinchEvent) -> bool {
    pinch.delta == 0.
}
