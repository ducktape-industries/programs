//! A writing as drawn: the host's field over it, the control of a format, and the keys its field takes from the engine.
use view::design::Ladder;
use view::prelude::*;
use view::wire;
use view::wire::keyboard::{Key, KeyState};
use view::{Modifiers, design};

use crate::{Format, Writing};

/// The host's field over `writing`, its lines wrapping. A change in it draws nothing by itself: the view asks for a
/// frame once what it draws of the writing ([`Writing::drawn`]) moved.
pub fn area(id: impl Into<ElementId>, writing: &Writing, label: impl Into<String>) -> Textarea {
    let writes_code = writing.writes_code();
    Textarea::new(id, writing, label)
        .quiet()
        .caret_only()
        .autocorrect(!writes_code)
        .autocapitalize(match writes_code {
            true => Autocapitalize::None,
            false => Autocapitalize::Sentences,
        })
        .w_full()
        .whitespace_normal()
}

/// The keys of `formats`, for the field to claim.
pub fn claims(formats: &[Format], cx: &App) -> Vec<wire::KeyClaim> {
    let claims = formats.iter().map(|format| format.shortcut().claims(cx));
    claims.flatten().collect()
}

/// The one of `formats` whose key a claimed `key` is.
pub fn pressed(formats: &[Format], key: &KeyState, cx: &App) -> Option<Format> {
    let is_pressed = |format: &Format| format.shortcut().is_claimed(key, cx);
    formats.iter().copied().find(is_pressed)
}

/// The paste key: what the clipboard holds may be cells or files, which the view puts in itself.
pub fn paste_claim() -> wire::KeyClaim {
    wire::KeyClaim {
        key: Key::Character("v".into()),
        modifiers: Modifiers::default(),
        command: true,
    }
}

pub type OnPress = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// The control of a format: pressed in while the selection stands in it, and asleep without a press to answer.
#[derive(IntoElement)]
pub struct FormatButton {
    pub id: ElementId,
    pub format: Format,
    pub is_pressed: bool,
    pub ladder: Ladder,
    pub on_click: Option<OnPress>,
}

impl RenderOnce for FormatButton {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let (toggled, color) = match self.is_pressed {
            true => (view::Toggled::True, theme.foreground),
            false => (view::Toggled::False, theme.muted),
        };
        let mut button = div()
            .id(self.id)
            .role(Role::Button)
            .aria_label(self.format.shortcut().called())
            .aria_toggled(toggled)
            .aria_disabled(self.on_click.is_none())
            .flex()
            .items_center()
            .justify_center()
            .size(self.ladder.control)
            .text_color(color)
            .when(self.is_pressed, |button| button.bg(theme.surface_raised))
            .child(design::icon(self.format.icon(), self.ladder.icon));
        if let Some(on_click) = self.on_click {
            button = button
                .hover(move |style| style.bg(theme.surface_raised).text_color(theme.foreground))
                .focusable()
                .on_click(on_click);
        }
        button
    }
}
