//! A design button inside a pressable row: a press is the button's, and
//! the row around it hears nothing, under a pointer and under a finger.
use serde::{Deserialize, Serialize};

use crate::design;
use crate::prelude::*;
use crate::testing::TestAppContext;
use crate::{Role, View};

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
enum Control {
    #[default]
    Button,
    Small,
    Icon,
}

#[derive(Default, Serialize, Deserialize)]
struct Row {
    control: Control,
    heard: Vec<String>,
}
impl View for Row {
    const NAME: &'static str = "Row";
}
impl Render for Row {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = window.ladder();
        let press = cx.listener(|row: &mut Self, _: &ClickEvent, _, cx| {
            row.heard.push("press".into());
            cx.notify();
        });
        let control = match self.control {
            Control::Button => {
                design::button("press", "Press", &ladder, &theme, press).into_any_element()
            }
            Control::Small => design::button("press", "Press", &ladder, &theme, press)
                .small()
                .into_any_element(),
            Control::Icon => design::icon_button("press", "+", "Press", &ladder, &theme, press)
                .into_any_element(),
        };
        div()
            .id("row")
            .role(Role::Group)
            .aria_label("Row")
            .focusable()
            .on_click(cx.listener(|row: &mut Self, _: &ClickEvent, _, cx| {
                row.heard.push("row".into());
                cx.notify();
            }))
            .child(control)
    }
}

#[test]
fn a_design_buttons_press_is_its_own_and_the_row_around_it_hears_nothing() {
    let mut cx = TestAppContext::new();
    let row = cx.open::<Row>();
    for touch in [false, true] {
        cx.simulate_touch(touch);
        for control in [Control::Button, Control::Small, Control::Icon] {
            cx.update(&row, |view, _, cx| {
                view.control = control;
                view.heard.clear();
                cx.notify();
            });
            cx.run_until_parked();
            cx.simulate_click("press");
            row.read(|view| {
                assert_eq!(view.heard, ["press"], "{control:?}, touch {touch}");
            });
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Slow {
    is_under_way: bool,
    #[serde(skip)]
    answers: design::Answers,
}
impl View for Slow {
    const NAME: &'static str = "Slow";
}
impl Render for Slow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = window.ladder();
        let press = cx.listener(|view: &mut Self, _: &ClickEvent, _, cx| {
            view.is_under_way = true;
            cx.notify();
        });
        let answer = self.answers.of("press", cx);
        let glyph = design::done_icon("download", "Pressed", answer, ladder.icon, &theme);
        design::icon_button("press", glyph, "Press", &ladder, &theme, press).busy(self.is_under_way)
    }
}

#[test]
fn an_icon_button_turns_while_its_press_is_under_way_and_its_check_is_seen_after() {
    for touch in [false, true] {
        let mut cx = TestAppContext::new();
        cx.simulate_touch(touch);
        let view = cx.open::<Slow>();
        for times in [1, 2] {
            cx.simulate_click("press");
            cx.run_until_parked();
            let press = cx.interactivity("press");
            assert!(press.aria.busy, "touch {touch}");
            assert!(press.on_click.is_none(), "touch {touch}");
            assert!(cx.find("busy").is_some(), "touch {touch}");
            cx.update(&view, |view, _, cx| {
                view.is_under_way = false;
                view.answers.give("press", cx);
                cx.notify();
            });
            cx.run_until_parked();
            assert!(!cx.interactivity("press").aria.busy, "touch {touch}");
            assert!(cx.find("busy").is_none(), "touch {touch}");
            assert_eq!(cx.answers(), [(times, "Pressed")], "touch {touch}");
        }
    }
}
