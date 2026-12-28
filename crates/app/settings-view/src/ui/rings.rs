//! Notifications, as both designs draw it: what rings, the three steps to pick from, and what no
//! step rings.
use view::Div;
use view::design::{Ladder, Lead, space};
use view::prelude::*;

use crate::Settings;
use crate::rings::Step;
use crate::words;

const ID: &str = "settings/notifications";

pub(crate) fn pane(
    view: &Settings,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let kept = &*view.rings.kept;
    if let Some(refusal) = kept.failed() {
        let retry = cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| v.read_rings(cx));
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
    view: &Settings,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> impl IntoElement {
    let stands = view.rings.step();
    let picked = Step::ALL.iter().position(|step| Some(*step) == stands);
    let at = view.rings.at.or(picked).unwrap_or_default();
    let radios = design::composite(format!("{ID}/steps"), Role::RadioGroup, say!(notifications))
        .active(at, Step::ALL.len())
        .wrap()
        .on_move(cx.processor(|v: &mut Settings, index: usize, _, cx| v.stand_at_step(index, cx)))
        .on_press(
            cx.listener(|v: &mut Settings, press: &design::Press, _, cx| {
                v.pick_step(Step::ALL[press.index], cx);
            }),
        );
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
