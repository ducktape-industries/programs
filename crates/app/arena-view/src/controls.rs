//! Keyboard, pointer and touch drive the same complete intent. Only changes
//! to the controls cross the input track.

use super::*;
use arena_contract::game::{HEIGHT, Point, WIDTH};

#[derive(Default)]
pub(super) struct Keys {
    movement: [bool; 4],
    aim: [bool; 4],
    pointer: Option<Point>,
}

fn axes([left, up, right, down]: [bool; 4]) -> (i8, i8) {
    (
        i8::from(right) - i8::from(left),
        i8::from(down) - i8::from(up),
    )
}

impl Keys {
    fn intent(&self, origin: Point) -> Control {
        let (horizontal, vertical) = axes(self.movement);
        let (x, y) = axes(self.aim);
        let arrow = (x, y) != (0, 0);
        let reach = |d, v: i32, wall| match d {
            -1 => v,
            1 => wall - v,
            _ => i32::MAX,
        };
        let span = reach(x, origin.x, WIDTH).min(reach(y, origin.y, HEIGHT));
        let direction = Point {
            x: origin.x + i32::from(x) * span,
            y: origin.y + i32::from(y) * span,
        };
        Control {
            horizontal,
            vertical,
            target: self
                .pointer
                .unwrap_or(if arrow { direction } else { Point::CENTER }),
            pressed: self.pointer.is_some() || arrow,
        }
    }
}

impl Pulse {
    fn changed(&mut self, w: &Window, cx: &mut Context<Self>) {
        let Some((round, me)) = self.ui.stage.court() else {
            return;
        };
        let Some(ship) = round.game.pilots.get(&me) else {
            return;
        };
        let intent = self.ui.keys.intent(ship.pos);
        if ship.control == intent {
            return;
        }
        self.send(intent, w, cx);
    }

    pub(super) fn key(&mut self, key: &str, down: bool, w: &mut Window, cx: &mut Context<Self>) {
        let enters = down && key == "enter" && !w.key_from_inside();
        let again = enters && self.ui.stage.result().is_some();
        let solo = down && key == "p" && matches!(self.ui.stage, Stage::Lobby);
        let start = again || solo;
        if start {
            return self.practice(w, cx);
        }
        let keys = &mut self.ui.keys;
        let slot = match key {
            "enter" if enters => return self.participate(w, cx),
            "escape" if down => return self.leave(cx),
            "a" => &mut keys.movement[0],
            "w" => &mut keys.movement[1],
            "d" => &mut keys.movement[2],
            "s" => &mut keys.movement[3],
            "left" => &mut keys.aim[0],
            "up" => &mut keys.aim[1],
            "right" => &mut keys.aim[2],
            "down" => &mut keys.aim[3],
            _ => return,
        };
        if *slot == down {
            return;
        }
        *slot = down;
        self.changed(w, cx);
    }

    pub(super) fn pad(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = design::ladder(true);
        let row = div().flex().flex_wrap().flex_none();
        let mut row = row.justify_center().gap(design::space::XS);
        for (index, name) in ["Left", "Up", "Right", "Down", "Stop"]
            .into_iter()
            .enumerate()
        {
            let pick = cx.listener(move |v: &mut Pulse, _: &ClickEvent, w, cx| {
                v.ui.keys.movement = std::array::from_fn(|i| i == index);
                v.changed(w, cx);
                w.focus("arena");
            });
            let selected = self.ui.keys.movement.get(index).copied().unwrap_or(false);
            row = row.child(design::button(name, name, &ladder, &theme, pick).selected(selected));
        }
        row
    }

    fn release(&mut self, w: &Window, cx: &mut Context<Self>) {
        if self.ui.keys.pointer.take().is_some() {
            self.changed(w, cx);
        }
    }

    pub(super) fn surface(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let field = self.ui.field;
        let mut target = div()
            .id("court")
            .role(Role::Group)
            .aria_label(
                "Court. Hold a point or an arrow key to fire. Release after five shots to dash.",
            )
            .relative()
            .size_full()
            .overflow_hidden()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v: &mut Pulse, event: &MouseDownEvent, w, cx| {
                    w.focus("arena");
                    let aim = v.ui.field.aim(event.position);
                    if let Some(aim) = aim {
                        v.ui.keys.pointer = Some(aim);
                        v.changed(w, cx);
                    }
                }),
            )
            .on_mouse_move(cx.listener(|v: &mut Pulse, event: &MouseMoveEvent, w, cx| {
                if v.ui.keys.pointer.is_none() {
                    return;
                }
                if let Some(aim) = v.ui.field.aim(event.position) {
                    v.ui.keys.pointer = Some(aim);
                    v.changed(w, cx);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|v: &mut Pulse, _: &MouseUpEvent, w, cx| v.release(w, cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|v: &mut Pulse, _: &MouseUpEvent, w, cx| v.release(w, cx)),
            )
            .on_press_cancel(cx.listener(|v: &mut Pulse, _, w, cx| v.release(w, cx)));
        if let Some((game, me)) = self.ui.stage.court() {
            let names = self.ui.accounts.names();
            target = target.children(field.paint(game, me, names, cx.rem_size(), theme));
        }
        sensor("court-size", target)
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .on_bounds(cx.listener(|v: &mut Pulse, b: &Bounds<Pixels>, _, cx| {
                let next = paint::Field::fit(b);
                if v.ui.field != next {
                    v.ui.field = next;
                    cx.notify();
                }
            }))
    }
}
