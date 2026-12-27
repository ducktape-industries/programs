//! Keyboard, pointer and touch drive the same complete intent. Only changes
//! to the controls cross the input track.

use super::*;
use arena_contract::game::{HEIGHT, Point, SALVOS, WIDTH};
use view::{Div, Keystroke, Shortcut, Stateful, Words};

pub(super) const SHORTCUTS: &[Shortcut] = &[
    MOVES[1], MOVES[0], MOVES[3], MOVES[2], AIMS[1], AIMS[0], AIMS[3], AIMS[2], PRACTICE,
];
pub(super) const PRACTICE: Shortcut = game(
    "practice",
    Words::new("Practice alone", "혼자 연습"),
    &["p"],
);
const MOVES: [Shortcut; 4] = [
    game(
        "move/left",
        Words::new("Move left", "왼쪽으로 가기"),
        &["a"],
    ),
    game("move/up", Words::new("Move up", "위로 가기"), &["w"]),
    game(
        "move/right",
        Words::new("Move right", "오른쪽으로 가기"),
        &["d"],
    ),
    game("move/down", Words::new("Move down", "아래로 가기"), &["s"]),
];
const AIMS: [Shortcut; 4] = [
    game("aim/left", Words::new("Aim left", "왼쪽 겨누기"), &["left"]),
    game("aim/up", Words::new("Aim up", "위 겨누기"), &["up"]),
    game(
        "aim/right",
        Words::new("Aim right", "오른쪽 겨누기"),
        &["right"],
    ),
    game("aim/down", Words::new("Aim down", "아래 겨누기"), &["down"]),
];

const fn game(id: &'static str, name: Words, keys: &'static [&'static str]) -> Shortcut {
    Shortcut::new(id, name, keys).while_not_typing()
}

pub(super) fn help(joined: bool, cx: &App) -> String {
    let dash = format!("Release after {SALVOS} shots to dash");
    let parts = if joined {
        let moves = said(MOVES, cx).map(|keys| format!("{keys} move"));
        let aims = said(AIMS, cx).map(|keys| format!("Hold mouse or {keys}"));
        let rest = format!("{dash} · Core +2 · KO +1 · Esc leave");
        [moves, aims.or(Some("Hold mouse".into())), Some(rest)]
    } else {
        let solo = PRACTICE.said(cx).map(|key| format!("{key} solo"));
        [solo, Some("Enter public · Hold to fire".into()), Some(dash)]
    };
    parts.into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

fn said([left, up, right, down]: [Shortcut; 4], cx: &App) -> Option<String> {
    let keys = [up, left, down, right].map(|shortcut| shortcut.said(cx));
    let keys: Vec<_> = keys.into_iter().flatten().collect();
    (!keys.is_empty()).then(|| keys.join(" "))
}

type Four = fn(&mut Keys) -> &mut [bool; 4];
pub(super) const MOVE: Four = |keys| &mut keys.movement;
const AIM: Four = |keys| &mut keys.aim;
const HELD: [(Four, [Shortcut; 4]); 2] = [(MOVE, MOVES), (AIM, AIMS)];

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

    pub(super) fn hears_keys(&self, arena: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        let solo = cx.listener(|v: &mut Self, _: &KeyDownEvent, w, cx| {
            if matches!(v.ui.stage, Stage::Lobby) {
                v.practice(w, cx);
            }
        });
        let arena = arena
            .on_key_down(cx.listener(|v, e: &KeyDownEvent, w, cx| {
                v.key(e.keystroke.key.as_str(), w, cx);
            }))
            .on_key_up(cx.listener(|v, e: &KeyUpEvent, w, cx| v.lets_go(&e.keystroke, w, cx)))
            .on_shortcut(PRACTICE, solo);
        let held = HELD.into_iter().flat_map(|(four, shortcuts)| {
            let each = shortcuts.into_iter().enumerate();
            each.map(move |(at, shortcut)| (four, at, shortcut))
        });
        held.fold(arena, |arena, (four, at, shortcut)| {
            let holds = cx.listener(move |v: &mut Self, _: &KeyDownEvent, w, cx| {
                v.holds((four, at), true, w, cx)
            });
            arena.on_shortcut(shortcut, holds)
        })
    }

    pub(super) fn key(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) {
        let enters = key == "enter" && !w.key_from_inside();
        match key {
            "enter" if enters & self.ui.stage.result().is_some() => self.practice(w, cx),
            "enter" if enters => self.participate(w, cx),
            "escape" => self.leave(cx),
            _ => {}
        }
    }

    pub(super) fn holds(
        &mut self,
        (four, at): (Four, usize),
        down: bool,
        w: &Window,
        cx: &mut Context<Self>,
    ) {
        let was = std::mem::replace(&mut four(&mut self.ui.keys)[at], down);
        if was != down {
            self.changed(w, cx);
        }
    }

    fn lets_go(&mut self, key: &Keystroke, w: &Window, cx: &mut Context<Self>) {
        for (four, shortcuts) in HELD {
            for (at, shortcut) in shortcuts.iter().enumerate() {
                if shortcut.is_let_go(key, cx) {
                    self.holds((four, at), false, w, cx);
                }
            }
        }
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
                "Court. Hold a point or a key that aims to fire. Release after five shots to dash.",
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
