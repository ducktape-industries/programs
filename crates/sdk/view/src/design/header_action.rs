use super::{
    ButtonPress, Ladder, OpenClick, drop_mark, focus_shown, icon, pressed, resting_tone, space,
    tip, turns_over,
};
use crate::prelude::*;
use crate::{Div, Stateful};

/// A secondary command beside a pane title. It has no resting edge; the pointer, keyboard focus
/// and the state it opens make it stand out. Use `button` for primary actions and forms.
pub fn header_action<F>(
    id: impl Into<ElementId>,
    glyph: impl Into<SharedString>,
    label: impl Into<SharedString>,
    ladder: &Ladder,
    theme: &Theme,
    click: F,
) -> HeaderAction<F>
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    let label = label.into();
    HeaderAction {
        id: id.into(),
        glyph: glyph.into(),
        name: label.clone(),
        label: Some(label),
        ladder: *ladder,
        theme: *theme,
        opened: None,
        live: false,
        danger: false,
        keep_label: false,
        busy: false,
        menu: false,
        drops: false,
        enabled: true,
        address: None,
        click,
    }
}

/// A title action that opens a resource, with the same address available for dragging it out.
pub fn open_header_action(
    id: impl Into<ElementId>,
    glyph: impl Into<SharedString>,
    label: impl Into<SharedString>,
    address: String,
    ladder: &Ladder,
    theme: &Theme,
) -> HeaderAction<OpenClick> {
    let link = address.clone();
    let click: OpenClick = Box::new(move |_, _, cx| cx.host().open_link(&link));
    let mut action = header_action(id, glyph, label, ladder, theme, click);
    action.address = Some(address.into());
    action
}

#[derive(IntoElement)]
pub struct HeaderAction<F>
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    id: ElementId,
    glyph: SharedString,
    name: SharedString,
    label: Option<SharedString>,
    ladder: Ladder,
    theme: Theme,
    opened: Option<bool>,
    live: bool,
    danger: bool,
    keep_label: bool,
    busy: bool,
    menu: bool,
    drops: bool,
    enabled: bool,
    address: Option<SharedString>,
    click: F,
}

impl<F> HeaderAction<F>
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    pub fn named(mut self, name: impl Into<SharedString>) -> Self {
        self.name = name.into();
        self
    }

    pub fn icon_only(mut self) -> Self {
        self.label = None;
        self
    }

    pub fn opened(mut self, open: bool) -> Self {
        self.opened = Some(open);
        self
    }

    /// A press brings a menu: assistive tech hears so, and the action stays raised while it is open.
    /// It draws no sign of its own, so that "More…" doesn't say "more" twice.
    pub fn menu(mut self, open: bool) -> Self {
        self.menu = true;
        self.opened(open)
    }

    /// [`Self::menu`] with the chevron of `Button::drops`, for words that don't say by themselves
    /// that a choice follows.
    pub fn drops(mut self, open: bool) -> Self {
        self.drops = true;
        self.menu(open)
    }

    /// The action leads to something happening now. Keep its words even in a narrow pane.
    pub fn live(mut self, live: bool) -> Self {
        self.live = live;
        self
    }

    /// Keep the label when an icon alone would not say what the command does.
    pub fn keep_label(mut self) -> Self {
        self.keep_label = true;
        self
    }

    /// Mark a consequential command in ink without filling its resting ground.
    pub fn danger(mut self, danger: bool) -> Self {
        self.danger = danger;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }
}

impl<F> RenderOnce for HeaderAction<F>
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let Self {
            id,
            glyph,
            name,
            label,
            ladder,
            theme,
            opened,
            live,
            danger,
            keep_label,
            busy,
            menu,
            drops,
            enabled,
            address,
            click,
        } = self;
        let label = label.filter(|_| !ladder.narrow || live || keep_label);
        let terse = label.is_none();
        let open = opened.unwrap_or_default();
        let emphasis = if live {
            Some(theme.success)
        } else {
            danger.then_some(theme.danger)
        };
        let hover_ink = emphasis.unwrap_or(theme.foreground);
        let ink = emphasis.unwrap_or_else(|| {
            if open {
                theme.foreground
            } else {
                resting_tone(&ladder, &theme)
            }
        });
        let ground = if live {
            Some(theme.success_soft)
        } else {
            open.then_some(theme.surface_raised)
        };
        let hover_ground = ground.unwrap_or(theme.surface_raised);
        let action = div()
            .id(id)
            .flex_none()
            .min_w(ladder.hit)
            .min_h(ladder.hit)
            .flex()
            .items_center()
            .justify_center()
            .when(!terse, |action| action.gap(space::XS).px(space::SM))
            .text_type(ladder.secondary)
            .whitespace_nowrap()
            .text_color(if enabled { ink } else { theme.faint })
            .when_some(ground, |action, ground| action.bg(ground))
            .when_some(address, |action, address| action.resource(address))
            .when(terse, |action| action.tooltip(tip(name.clone(), theme)))
            .when(menu, |action| {
                action.aria_has_popup(crate::accesskit::HasPopup::Menu)
            })
            .child(turns_over(
                icon(&glyph, ladder.icon_row).into_any_element(),
                busy,
                ladder.icon_row,
                ink,
            ))
            .children(label)
            .children((drops && !terse).then(|| drop_mark(open, ladder.icon_row)));
        let action: Stateful<Div> = focus_shown(action, &theme, move |style| {
            style.bg(hover_ground).text_color(hover_ink)
        });
        let action = action.when(enabled & !busy, |action| {
            pressed(
                action.hover(move |style| style.bg(hover_ground).text_color(hover_ink)),
                &ladder,
            )
        });
        ButtonPress {
            named: Some(name),
            enabled,
            busy,
            toggled: None,
            item: None,
            open: opened,
        }
        .takes(action, click)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::POINTER;
    use crate::testing::{lower, texts};

    #[test]
    fn a_header_action_leaves_its_edge_out_until_the_keys_reach_it() {
        let theme = Theme::dark();
        let (node, styles, _) = lower(|_: &mut Context<()>| {
            header_action("details", "info", "Details", &POINTER, &theme, |_, _, _| {})
                .named("Channel details")
        });
        let look = &styles[node.style().unwrap()];
        assert!(look.background.is_none());
        assert!(look.border_color.is_none());
        let action = node.interactivity().unwrap();
        assert_eq!(action.aria.label.as_deref(), Some("Channel details"));
        assert!(texts(Some(&node)).iter().any(|text| text == "Details"));
        let hover = &styles[action.hover.unwrap()];
        let focus = &styles[action.focus_visible.unwrap()];
        assert!(hover.background.is_some());
        assert_eq!(hover.background, focus.background);
        assert_eq!(focus.border_color, Some(theme.accent));
    }

    #[test]
    fn a_consequential_action_can_keep_its_words_without_a_resting_plate() {
        let theme = Theme::dark();
        let ladder = Ladder {
            narrow: true,
            ..POINTER
        };
        let (node, styles, _) = lower(|_: &mut Context<()>| {
            header_action(
                "close",
                "git-pull-request-closed",
                "Close",
                &ladder,
                &theme,
                |_, _, _| {},
            )
            .keep_label()
            .danger(true)
        });
        let look = &styles[node.style().unwrap()];
        assert_eq!(look.text.color, Some(theme.danger));
        assert!(look.background.is_none() && look.border_color.is_none());
        assert!(texts(Some(&node)).iter().any(|text| text == "Close"));
        let hover = node.interactivity().unwrap().hover.unwrap();
        assert_eq!(styles[hover].text.color, Some(theme.danger));
    }

    #[test]
    fn only_a_dropping_action_draws_the_chevron() {
        let theme = Theme::dark();
        for drops in [false, true] {
            let (node, _, _) = lower(|_: &mut Context<()>| {
                let more =
                    header_action("more", "ellipsis", "More…", &POINTER, &theme, |_, _, _| {});
                if drops {
                    more.drops(false)
                } else {
                    more.menu(false)
                }
            });
            let has_popup = node.interactivity().unwrap().aria.has_popup;
            assert_eq!(has_popup, Some(crate::accesskit::HasPopup::Menu));
            assert_eq!(
                format!("{node:?}").contains("icons/chevron-down.svg"),
                drops
            );
        }
    }

    #[test]
    fn icons_keep_the_name_and_a_live_action_keeps_its_words() {
        let theme = Theme::dark();
        let ladder = Ladder {
            narrow: true,
            ..POINTER
        };
        for live in [false, true] {
            let (node, styles, _) = lower(|_: &mut Context<()>| {
                header_action(
                    "huddle",
                    "headphones",
                    "Join huddle · 3",
                    &ladder,
                    &theme,
                    |_, _, _| {},
                )
                .live(live)
                .busy(live)
            });
            let action = node.interactivity().unwrap();
            assert_eq!(action.aria.label.as_deref(), Some("Join huddle · 3"));
            assert_eq!(action.tooltip.is_some(), !live);
            assert_eq!(
                texts(Some(&node))
                    .iter()
                    .any(|words| words == "Join huddle · 3"),
                live
            );
            assert_eq!(styles[node.style().unwrap()].background.is_some(), live);
            assert_eq!(action.aria.busy, live);
            assert_eq!(action.on_click.is_some(), !live);
        }
    }
}
