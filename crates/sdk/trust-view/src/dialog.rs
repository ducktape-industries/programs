//! A dialog over a screen: a title, what it does in plain words, what it asks for, and its verbs
//! at the foot, on a scrim that lets it go.
use view::design::{self, Ladder, space};
use view::prelude::*;
use view::{Div, FontWeight, Rems, Stateful};

const WIDTH: Rems = design::rem(400.);
const SCRIM_LIGHT: f32 = 0.4;
const SCRIM_DARK: f32 = 0.55;

pub struct Dialog {
    title: SharedString,
    card: Stateful<Div>,
    narrow: bool,
}

impl Dialog {
    pub fn new(
        id: &'static str,
        title: impl Into<SharedString>,
        ladder: &Ladder,
        theme: &Theme,
    ) -> Self {
        let title = title.into();
        let narrow = ladder.narrow;
        let inset = match narrow {
            true => space::SM,
            false => space::BLOCK,
        };
        let card = div()
            .id(id)
            .relative()
            .w_full()
            .max_w(WIDTH)
            .max_h_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(space::MD)
            .p(inset)
            .border_1()
            .border_color(theme.border_strong)
            .bg(theme.background)
            .text_color(theme.foreground)
            .occlude()
            .child(
                div()
                    .text_type(ladder.title)
                    .font_weight(FontWeight::MEDIUM)
                    .child(title.clone()),
            );
        Self {
            title,
            card,
            narrow,
        }
    }

    pub fn says(self, line: impl Into<SharedString>, ladder: &Ladder, theme: &Theme) -> Self {
        self.holds(
            div()
                .text_type(ladder.small)
                .text_color(theme.muted)
                .child(line.into()),
        )
    }

    pub fn holds(mut self, child: impl IntoElement) -> Self {
        self.card = self.card.child(child);
        self
    }

    pub fn refused(
        self,
        problem: Option<&String>,
        id: &'static str,
        ladder: &Ladder,
        theme: &Theme,
    ) -> Self {
        let Some(problem) = problem else { return self };
        self.holds(
            design::alerted(div().id(id))
                .text_type(ladder.small)
                .text_color(theme.danger)
                .child(problem.clone()),
        )
    }

    pub fn verbs(self, cancel: impl IntoElement, verb: impl IntoElement) -> Self {
        self.holds(
            div()
                .flex()
                .flex_wrap()
                .justify_end()
                .gap(space::SM)
                .pt(space::XS)
                .child(cancel)
                .child(verb),
        )
    }
}

// `dialog` over `screen` while it is open; a press outside it, Escape and Back run `dismiss`.
pub fn over(
    id: &'static str,
    screen: impl IntoElement,
    dialog: Option<Dialog>,
    fit_base: bool,
    theme: &Theme,
    dismiss: impl Fn(&(), &mut Window, &mut App) + 'static,
) -> AnyElement {
    let scrim = match theme.dark {
        true => SCRIM_DARK,
        false => SCRIM_LIGHT,
    };
    let title = (dialog.as_ref()).map_or_else(String::new, |dialog| dialog.title.to_string());
    let edge = match dialog.as_ref().is_some_and(|dialog| dialog.narrow) {
        true => space::XS,
        false => space::BLOCK,
    };
    view::modal_overlay(id, title, screen, dialog.map(|dialog| dialog.card))
        .fit_base(fit_base)
        .flex()
        .items_center()
        .justify_center()
        .p(edge)
        .backdrop(hsla(0., 0., 0., scrim))
        .on_dismiss(dismiss)
        .into_any_element()
}
