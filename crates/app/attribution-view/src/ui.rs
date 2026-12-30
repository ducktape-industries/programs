//! The steps to pick from between what rings and what no step rings, as both designs draw them. In a pane of
//! its own the screen stands under its title.
use view::Div;
use view::design::{Ladder, Lead, Nav, space};
use view::prelude::*;

use crate::Alerts;
use crate::rings::Step;
use crate::words;

const ID: &str = "rings";

impl Render for Alerts {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = window.ladder();
        let steps = pane(self, cx, &ladder, &theme);
        let body = div()
            .id("rings-screen")
            .relative()
            .w_full()
            .overflow_y_scroll()
            .bg(theme.background)
            .text_color(theme.foreground)
            .text_size(design::text::BODY)
            .child(steps)
            .child(self.results.told(cx));
        if self.is_framed {
            return body.max_h_full().into_any_element();
        }
        if ladder.touch {
            let title = say!(notifications);
            return design::page("rings-page", title, Nav::Child, &ladder, &theme)
                .child(body.flex_1().min_h_0())
                .into_any_element();
        }
        let title = design::heading("rings-title", say!(notifications), 1, &theme);
        let head = title.px(space::BLOCK).pt(space::BLOCK);
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .child(head)
            .child(body.flex_1().min_h_0())
            .into_any_element()
    }
}

fn pane(view: &Alerts, cx: &mut Context<Alerts>, ladder: &Ladder, theme: &Theme) -> AnyElement {
    if let Some(nobody) = view.nobody() {
        let what = say!(what_rings_you_in_text);
        let screen = nobody.screen("rings-nobody", "bell", what, ladder, theme, cx);
        return screen.into_any_element();
    }
    let kept = &view.rings.kept;
    if let Some(refusal) = kept.failed() {
        let retry = cx.listener(|v: &mut Alerts, _: &ClickEvent, _, cx| v.read_rings(cx));
        let refused = design::refused(ID, design::sentence(refusal), ladder, theme, retry);
        return refused.into_any_element();
    }
    if kept.ready().is_none() {
        let id = format!("{ID}/loading");
        let steps = design::coming(id, say!(reading_what_rings_you), ladder, theme);
        let steps = steps.rows(Lead::Nothing, Step::ALL.len());
        return steps.build().into_any_element();
    }
    let refused = view.rings.problem.as_ref().map(|problem| {
        design::alerted(div().id(format!("{ID}/refused")))
            .px(space::BLOCK)
            .py(space::SM)
            .text_type(ladder.small)
            .text_color(theme.danger)
            .child(problem.clone())
    });
    div()
        .id(ID)
        .flex()
        .flex_col()
        .child(said(say!(what_rings_your_phone_and), ladder, theme))
        .child(steps(view, cx, ladder, theme))
        .children(refused)
        .child(said(say!(room_you_turned_off_stays), ladder, theme))
        .into_any_element()
}

fn said(line: &'static str, ladder: &Ladder, theme: &Theme) -> Div {
    div()
        .px(space::BLOCK)
        .py(space::LG)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(line)
}

fn steps(
    view: &Alerts,
    cx: &mut Context<Alerts>,
    ladder: &Ladder,
    theme: &Theme,
) -> impl IntoElement {
    let stands = view.rings.step();
    let picked = Step::ALL.iter().position(|step| Some(*step) == stands);
    let at = view.rings.at.or(picked).unwrap_or_default();
    let radios = design::composite(format!("{ID}/steps"), Role::RadioGroup, say!(notifications))
        .active(at, Step::ALL.len())
        .wrap()
        .on_move(cx.processor(|v: &mut Alerts, index: usize, _, cx| v.stand_at_step(index, cx)))
        .on_press(cx.listener(|v: &mut Alerts, press: &design::Press, _, cx| {
            v.pick_step(Step::ALL[press.index], cx);
        }));
    let items = radios.items();
    let rows = Step::ALL.into_iter().enumerate().map(|(index, step)| {
        let on = stands == Some(step);
        let (label, about) = words::rings(step);
        let about = div()
            .text_type(ladder.caption)
            .text_color(theme.muted)
            .child(about);
        let row = design::row(format!("{ID}/{}", step.slug()), ladder, theme)
            .min_h(ladder.row_tall)
            .child(design::row_words(design::row_title(label, ladder, theme)).child(about))
            .child(design::radio(on, theme))
            .aria_toggled(on.into());
        items.item(index, design::pressed(row, ladder), Role::RadioButton)
    });
    radios.build().flex().flex_col().children(rows)
}
