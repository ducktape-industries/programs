//! Find in the shown page: the bar under the address bar, what it asks the page, and the matches
//! the page says it holds.
use crate::*;
use view::wire::keyboard::{Key, Named};

fn escape() -> view::wire::KeyClaim {
    view::wire::KeyClaim {
        key: Key::Named(Named::Escape),
        modifiers: Default::default(),
        command: false,
    }
}

fn back_a_match() -> view::wire::KeyClaim {
    view::wire::KeyClaim {
        key: Key::Named(Named::Enter),
        modifiers: view::Modifiers {
            shift: true,
            ..Default::default()
        },
        command: false,
    }
}

impl Browser {
    pub(crate) fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.finding = true;
        window.focus("find");
        self.find_step(true, cx);
    }

    pub(crate) fn find_step(&mut self, forward: bool, cx: &mut Context<Self>) {
        let text = self.find.text().to_owned();
        if let Some(tab) = self.tabs.get_mut(self.at) {
            match text.is_empty() {
                true => {
                    tab.nav.stop_finding();
                    tab.found = None;
                }
                false => tab.nav.find(text, forward),
            }
        }
        cx.notify();
    }

    pub(crate) fn close_find(&mut self, cx: &mut Context<Self>) {
        if !self.finding {
            return;
        }
        self.finding = false;
        if let Some(tab) = self.tabs.get_mut(self.at) {
            tab.nav.stop_finding();
            tab.found = None;
        }
        cx.notify();
    }

    pub(crate) fn find_bar(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let keys =
            cx.listener(|view: &mut Browser, event: &KeyDownEvent, window, cx| {
                match window.is_key(&event.keystroke, "escape") {
                    true => view.close_find(cx),
                    false => view.find_step(false, cx),
                }
            });
        let input = Input::new("find", &self.find, "Find in page")
            .placeholder("Find in page")
            .autocorrect(false)
            .autocapitalize(Autocapitalize::None)
            .suggestions(false)
            .claims([escape(), back_a_match()])
            .on_key(keys)
            .on_change(
                cx.listener(|view: &mut Browser, change: &TextChange, _, cx| {
                    if change.edit.is_some() {
                        view.find_step(true, cx);
                    }
                }),
            )
            .on_submit(cx.listener(|view: &mut Browser, _: &(), _, cx| view.find_step(true, cx)));
        let found = self.shown().and_then(|tab| tab.found);
        let said = match found {
            Some(found) if found.matches == 0 => "No matches".to_owned(),
            Some(found) => format!("{} of {}", found.active, found.matches),
            None => String::new(),
        };
        let step = |id: &'static str, glyph: &'static str, label: &'static str, forward: bool| {
            design::icon_button(
                id,
                design::icon(glyph, ladder.icon),
                label,
                ladder,
                theme,
                cx.listener(move |view: &mut Browser, _: &ClickEvent, _, cx| {
                    view.find_step(forward, cx)
                }),
            )
            .enabled(found.is_some_and(|found| found.matches > 0))
        };
        let previous = step("find-previous", "chevron-up", "Previous match", false);
        let next = step("find-next", "chevron-down", "Next match", true);
        let close = design::icon_button(
            "find-close",
            design::icon("x", ladder.icon),
            "Close find",
            ladder,
            theme,
            cx.listener(|view: &mut Browser, _: &ClickEvent, _, cx| view.close_find(cx)),
        );
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(space::XS)
            .px(space::SM)
            .py(space::XS)
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(design::field(input, ladder, theme).lead("search")),
            )
            .child(
                div()
                    .flex_none()
                    .text_type(ladder.caption)
                    .text_color(theme.muted)
                    .child(said),
            )
            .child(previous)
            .child(next)
            .child(close)
    }
}
