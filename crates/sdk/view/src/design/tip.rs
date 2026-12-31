//! What a glyph is called, told beside a pointer that rests on it.
use super::{space, text};
use crate::prelude::*;
use crate::{SharedString, Theme};

struct Tip {
    said: SharedString,
    theme: Theme,
}

pub fn tip(
    said: impl Into<SharedString>,
    theme: Theme,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let said = said.into();
    move |_, cx| {
        let said = said.clone();
        cx.new(|_| Tip { said, theme }).into()
    }
}

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(space::SM)
            .py(space::XXS)
            .border_1()
            .border_color(self.theme.border_strong)
            .bg(self.theme.background)
            .text_color(self.theme.foreground)
            .text_type(text::SECONDARY)
            .child(self.said.clone())
    }
}
