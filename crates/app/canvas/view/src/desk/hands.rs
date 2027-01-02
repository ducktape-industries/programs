//! The pointer and the keyboard on the desk's paper, handed to the editor as they come.
use grida::math2::vector2::Axis;
use grida_editor::hud::{HudCursor, ResizeDirection, RotationCorner};
use grida_editor::keys::{KeyCode, Platform, canonical_char};
use view::{CursorStyle, Modifiers, MouseButton};

use super::*;
use crate::editor::{Button, Cursor, Held as Keys};

/// What the pointer looks like over the paper.
pub fn pointer(cursor: Cursor) -> CursorStyle {
    type Style = CursorStyle;
    match cursor {
        Cursor::Open => Style::OpenHand,
        Cursor::Closed => Style::ClosedHand,
        Cursor::Zoom | Cursor::Cross => Style::Crosshair,
        Cursor::Over(over) => match over {
            HudCursor::Default | HudCursor::Move => Style::Arrow,
            HudCursor::Pointer => Style::PointingHand,
            HudCursor::Resize(to) => match to {
                ResizeDirection::N | ResizeDirection::S => Style::ResizeUpDown,
                ResizeDirection::E | ResizeDirection::W => Style::ResizeLeftRight,
                ResizeDirection::NE | ResizeDirection::SW => Style::ResizeUpRightDownLeft,
                ResizeDirection::NW | ResizeDirection::SE => Style::ResizeUpLeftDownRight,
            },
            HudCursor::Rotate(
                RotationCorner::NW | RotationCorner::NE | RotationCorner::SE | RotationCorner::SW,
            ) => Style::Crosshair,
            HudCursor::Guide(Axis::X) => Style::ResizeLeftRight,
            HudCursor::Guide(Axis::Y) => Style::ResizeUpDown,
        },
    }
}

fn keys_of(held: Modifiers) -> Keys {
    Keys {
        shift: held.shift,
        alt: held.alt,
        control: held.control,
        meta: held.platform,
    }
}

/// The key Grida knows a pressed one by.
pub fn code_of(key: &str) -> Option<KeyCode> {
    let code = match key {
        "left" => KeyCode::ArrowLeft,
        "right" => KeyCode::ArrowRight,
        "up" => KeyCode::ArrowUp,
        "down" => KeyCode::ArrowDown,
        "escape" => KeyCode::Escape,
        "enter" => KeyCode::Enter,
        "tab" => KeyCode::Tab,
        "space" => KeyCode::Space,
        "backspace" => KeyCode::Backspace,
        "delete" => KeyCode::Delete,
        "pageup" => KeyCode::PageUp,
        "pagedown" => KeyCode::PageDown,
        key => {
            let mut chars = key.chars();
            let one = chars.next().filter(|_| chars.as_str().is_empty())?;
            KeyCode::Char(canonical_char(one))
        }
    };
    Some(code)
}

/// Whose command key the keyboard has.
fn platform(window: &Window) -> Platform {
    let command = Modifiers {
        platform: true,
        ..Modifiers::default()
    };
    match window.secondary_held(command) {
        true => Platform::Mac,
        false => Platform::Other,
    }
}

/// When the key being heard was pressed, in milliseconds: only a key says so.
pub fn now(window: &Window) -> u64 {
    let at = window.event_at().unwrap_or_default();
    at.as_millis() as u64
}

/// `paper` with every hand and key on it given to the editor. Tab goes from one layer to the next
/// only while one is chosen: with none, it leaves the paper.
pub fn heard(paper: Stateful<Div>, has_any: bool, cx: &mut Context<Canvas>) -> Stateful<Div> {
    paper
        .role(Role::Group)
        .aria_label(say!(canvas))
        .focusable()
        .tab_index(0)
        // The press is the canvas's own: one that nothing takes selects the words it is drawn over.
        .on_click(cx.listener(|_: &mut Canvas, _: &ClickEvent, _, _| {}))
        .consumes_click()
        // What is chosen shows where the keys go, and only without it the whole paper does.
        .when(has_any, |paper| {
            paper
                .consumes_keys(["tab", "shift-tab"])
                .focus_visible(|style| style)
        })
        .on_any_mouse_down(cx.listener(Canvas::presses))
        .on_mouse_move(cx.listener(Canvas::moves))
        .capture_any_mouse_up(cx.listener(Canvas::releases))
        .on_mouse_up_out(MouseButton::Left, cx.listener(Canvas::releases))
        .on_mouse_up_out(MouseButton::Middle, cx.listener(Canvas::releases))
        .on_press_cancel(cx.listener(|view: &mut Canvas, _: &(), _, cx| {
            view.acts(cx, |desk, stage| {
                desk.is_pressed = false;
                desk.editing.lets_go(stage);
            });
        }))
        .on_key_down(cx.listener(Canvas::keyed))
        .on_key_up(cx.listener(|view: &mut Canvas, event: &KeyUpEvent, _, cx| {
            if let Some(code) = code_of(&event.keystroke.key) {
                view.acts(cx, |desk, _| desk.editing.key_up(code));
            }
        }))
        .on_modifiers_changed(cx.listener(
            |view: &mut Canvas, event: &ModifiersChangedEvent, _, cx| {
                let held = keys_of(event.modifiers);
                view.acts(cx, |desk, stage| desk.editing.holds(held, stage));
            },
        ))
}

/// The text being typed: Escape is done with it, as a press beside it is.
pub fn typed(words: Div, cx: &mut Context<Canvas>) -> AnyElement {
    words
        .id("canvas/typed")
        .on_key_down(
            cx.listener(|view: &mut Canvas, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key.as_str() == "escape" {
                    view.acts(cx, |desk, _| desk.editing.finish_words());
                    window.focus(PAPER);
                }
            }),
        )
        .into_any_element()
}

impl Canvas {
    fn presses(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let button = match event.button {
            MouseButton::Left => Button::Primary,
            MouseButton::Right => Button::Secondary,
            MouseButton::Middle => Button::Middle,
            MouseButton::Navigate(_) => return,
        };
        window.focus(PAPER);
        let (held, presses) = (keys_of(event.modifiers), event.click_count);
        let at = self.stage.on_paper(event.position);
        self.acts(cx, |desk, stage| {
            desk.takes_typed();
            desk.is_pressed = true;
            desk.lit = 0;
            desk.editing.holds(held, stage);
            desk.editing.pressed(stage, at, button, presses);
            if desk.editing.menu.is_some() {
                desk.is_pressed = false;
                window.focus(MENU);
            }
        });
    }

    fn moves(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        let held = keys_of(event.modifiers);
        let at = self.stage.on_paper(event.position);
        self.acts(cx, |desk, stage| {
            desk.editing.holds(held, stage);
            desk.editing.moved(stage, at);
        });
    }

    fn releases(&mut self, event: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        let is_ours = (self.desk.as_mut()).is_some_and(|desk| std::mem::take(&mut desk.is_pressed));
        if !is_ours {
            return;
        }
        let held = keys_of(event.modifiers);
        let at = self.stage.on_paper(event.position);
        self.acts(cx, |desk, stage| {
            desk.editing.holds(held, stage);
            desk.editing.released(stage, at);
        });
    }

    pub fn keyed(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(code) = code_of(&event.keystroke.key) else {
            return;
        };
        let (held, now) = (keys_of(event.keystroke.modifiers), now(window));
        let platform = platform(window);
        self.acts(cx, |desk, stage| {
            desk.editing.holds(held, stage);
            desk.editing.key(stage, code, platform, now)
        });
    }
}
