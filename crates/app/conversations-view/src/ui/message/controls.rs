//! The small controls on a message card: the action strip's buttons, a
//! reaction, and the way into a thread.
use crate::ui::reply_mark::ThreadButton;
use crate::words;
use view::prelude::*;

const STRIP_BUTTON_HEIGHT: f32 = 24.;
/// How tall a message's action strip is, its border with it.
pub(crate) const STRIP_HEIGHT: f32 = STRIP_BUTTON_HEIGHT + 2.;
const REACTION_HEIGHT: f32 = 24.;
const REPLIES_HEIGHT: f32 = 24.;
const REACTORS_WIDTH: f32 = 280.;

pub(super) fn action_button(
    id: impl Into<ElementId>,
    label: impl IntoElement,
    accessible: &str,
    theme: &Theme,
    enabled: bool,
    active: bool,
    click: impl Fn(&ClickEvent, &mut Window, &mut view::App) + 'static,
) -> impl IntoElement {
    let control = div()
        .id(id)
        .flex_1()
        .h(px(STRIP_BUTTON_HEIGHT))
        .flex()
        .items_center()
        .justify_center()
        .bg(theme.background)
        .text_color(if enabled {
            theme.foreground
        } else {
            theme.faint
        })
        .role(view::Role::Button)
        .aria_label(accessible)
        .aria_disabled(!enabled)
        .text_size(design::text::SECONDARY)
        .child(label);
    if enabled {
        design::item(
            control
                .cursor_pointer()
                .hover(|s| s.bg(theme.surface_raised))
                .on_click(click)
                .consumes_click(),
            Role::Button,
            active,
        )
    } else {
        control
    }
}

pub(super) enum Face<'a> {
    Emoji {
        emoji: &'a str,
        glyph: AnyElement,
        count: u64,
        who: String,
    },
    Add,
}

pub(super) fn reaction_button(
    id: impl Into<ElementId>,
    face: Face,
    mine: bool,
    theme: &Theme,
    enabled: bool,
    active: bool,
    click: impl Fn(&ClickEvent, &mut Window, &mut view::App) + 'static,
) -> impl IntoElement {
    let mut control = div()
        .id(id)
        .h(px(REACTION_HEIGHT))
        .min_w(px(REACTION_HEIGHT))
        .px(design::space::XS)
        .flex()
        .items_center()
        .justify_center()
        .gap(design::space::XXS)
        .border_1()
        .border_color(if mine { theme.accent } else { theme.border })
        .bg(if mine {
            theme.accent_soft
        } else {
            theme.background
        })
        .text_color(if enabled {
            theme.foreground
        } else {
            theme.muted
        })
        .role(view::Role::Button)
        .aria_disabled(!enabled)
        .text_size(design::text::SECONDARY);
    control = match face {
        Face::Emoji {
            emoji,
            glyph,
            count,
            who,
        } => {
            let control = control
                .aria_label(format!("{emoji} reaction"))
                .aria_description(match who.is_empty() {
                    true => count.to_string(),
                    false => format!("{count}: {who}"),
                })
                .aria_toggled(mine.into())
                .child(glyph)
                .child(
                    div()
                        .font_family(design::fonts::FAMILY_MONO)
                        .text_size(design::text::CAPTION)
                        .child(count.to_string()),
                );
            match who.is_empty() {
                true => control,
                false => reactors_tip(control, who.into(), theme),
            }
        }
        Face::Add => control
            .aria_label(words::ADD_REACTION)
            .child(design::icon("plus", design::text::SECONDARY)),
    };
    if enabled {
        design::item(
            control
                .cursor_pointer()
                .hover(|style| {
                    style
                        .bg(theme.surface_raised)
                        .border_color(theme.border_strong)
                })
                .on_click(click)
                .consumes_click(),
            Role::Button,
            active,
        )
    } else {
        control
    }
}

fn reactors_tip<E: StatefulInteractiveElement>(chip: E, who: SharedString, theme: &Theme) -> E {
    let theme = *theme;
    chip.tooltip(move |_, cx| {
        cx.new(|_| WhoChose {
            who: who.clone(),
            theme,
        })
        .into()
    })
}

struct WhoChose {
    who: SharedString,
    theme: Theme,
}

impl Render for WhoChose {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("chat-reactors")
            .max_w(px(REACTORS_WIDTH))
            .px(design::space::SM)
            .py(design::space::XXS)
            .border_1()
            .border_color(self.theme.border_strong)
            .bg(self.theme.background)
            .text_color(self.theme.foreground)
            .text_size(design::text::CAPTION)
            .child(self.who.clone())
    }
}

pub(super) fn replies_button(
    id: impl Into<ElementId>,
    thread: ThreadButton,
    is_bare: bool,
    (theme, active): (&Theme, bool),
    click: impl Fn(&ClickEvent, &mut Window, &mut view::App) + 'static,
) -> impl IntoElement {
    let button = div()
        .id(id)
        .h(px(REPLIES_HEIGHT))
        .flex()
        .items_center()
        .gap(design::space::XS)
        .text_size(design::text::SECONDARY)
        .cursor_pointer();
    let button = match is_bare {
        true => button
            .text_color(theme.muted)
            .hover(|style| style.text_color(theme.foreground)),
        false => button
            .px(design::space::SM)
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            .text_color(theme.foreground)
            .hover(|style| {
                style
                    .bg(theme.surface_raised)
                    .border_color(theme.border_strong)
            })
            .active(|style| style.bg(theme.accent_soft)),
    };
    let opens = (!thread.hides).then_some(words::OPEN_THREAD);
    let button = button
        .aria_label(thread.name)
        .on_click(click)
        .consumes_click()
        .children(thread.unread.dot(theme))
        .child(thread.said)
        .children(opens.map(|opens| div().text_color(theme.muted).child(opens)))
        .child(design::fold_mark(thread.hides, design::text::SECONDARY).text_color(theme.muted));
    design::item(button, Role::Button, active)
}
