//! Messages with its switch and, while it is on, the steps to pick from, then a switch for each other program that
//! has notified somebody, as both designs draw them. In a pane of its own the screen stands under its title.
use std::collections::BTreeMap;

use notifications_contract::ProgramId;
use view::design::{Ladder, Lead, Nav, space};
use view::prelude::*;
use view::{Div, Rems, Stateful};

use crate::Alerts;
use crate::rings::{Messages, Notifies, Step};
use crate::words;

const ID: &str = "rings";

const UNDER_MESSAGES: Rems = design::rem(32.);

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
            .text_type(design::text::BODY)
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
    let Some(kept) = kept.ready() else {
        let id = format!("{ID}/loading");
        let steps = design::coming(id, say!(reading_what_rings_you), ladder, theme);
        let steps = steps.rows(Lead::Nothing, Step::ALL.len());
        return steps.build().into_any_element();
    };
    let messages = kept.messages.as_ref();
    let messages = messages.map(|messages| of_messages(view, messages, cx, ladder, theme));
    div()
        .id(ID)
        .flex()
        .flex_col()
        .child(said(say!(what_rings_your_phone_and), ladder, theme))
        .children(messages)
        .child(of_others(view, &kept.others, cx, ladder, theme))
        .into_any_element()
}

fn of_messages(
    view: &Alerts,
    messages: &Messages,
    cx: &mut Context<Alerts>,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let quiet = view.rings.quiets(&messages.program);
    let about = match quiet {
        true => say!(nothing_rings_not_even_tag),
        false => say!(in_rooms_pages_tasks_and),
    };
    let row = turned(
        &messages.program,
        say!(messages),
        Some(about),
        quiet,
        cx,
        ladder,
        theme,
    );
    let under = (!quiet).then(|| steps(view, cx, ladder, theme));
    let rooms = (!quiet).then(|| said(say!(room_you_turned_off_stays), ladder, theme));
    div()
        .flex()
        .flex_col()
        .child(row)
        .children(under)
        .children(refused(view, &messages.program, ladder, theme))
        .children(rooms)
}

fn of_others(
    view: &Alerts,
    others: &BTreeMap<ProgramId, Notifies>,
    cx: &mut Context<Alerts>,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let mut by_name: Vec<(&ProgramId, &Notifies)> = others.iter().collect();
    by_name.sort_by_key(|(_, other)| other.name.to_lowercase());
    let mut rows = Vec::new();
    for (program, other) in by_name {
        let quiet = view.rings.quiets(program);
        let about = other.rings.then(|| match quiet {
            true => say!(not_even_call_rings),
            false => say!(can_ring_like_a_call),
        });
        let name = other.name.clone();
        let row = turned(program, name, about, quiet, cx, ladder, theme);
        rows.push(row.into_any_element());
        rows.extend(refused(view, program, ladder, theme).map(IntoElement::into_any_element));
    }
    let what_off_means = said(say!(app_thats_off_sends_nothing), ladder, theme).pb_0();
    let what_off_means = (!rows.is_empty()).then_some(what_off_means);
    div()
        .flex()
        .flex_col()
        .child(design::section_head(
            format!("{ID}/others"),
            say!(other_apps),
            ladder,
            theme,
        ))
        .children(rows)
        .children(what_off_means)
        .child(said(say!(app_joins_this_list_once), ladder, theme))
}

fn turned(
    program: &ProgramId,
    name: impl Into<SharedString>,
    about: Option<&'static str>,
    quiet: bool,
    cx: &mut Context<Alerts>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let name: SharedString = name.into();
    let id = format!("{ID}/of/{program}");
    let turns = program.clone();
    let press = cx.listener(move |v: &mut Alerts, _: &ClickEvent, _, cx| v.turn(turns.clone(), cx));
    let switch = design::switch(
        format!("{id}/switch"),
        name.clone(),
        !quiet,
        true,
        ladder,
        theme,
        press,
    );
    let height = match about {
        Some(_) => ladder.row_tall,
        None => ladder.row,
    };
    let about = about.map(|about| design::row_caption(about, ladder, theme));
    let words = design::row_words(design::row_title(name, ladder, theme)).children(about);
    design::row(id, ladder, theme)
        .min_h(height)
        .child(words)
        .child(switch)
}

fn refused(
    view: &Alerts,
    program: &ProgramId,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<Stateful<Div>> {
    let problem = view.rings.problem.as_ref();
    let of_it = problem.filter(|(refused, _)| refused == program);
    of_it.map(|(_, said)| {
        design::alerted(div().id(format!("{ID}/refused")))
            .px(space::BLOCK)
            .py(space::SM)
            .text_type(ladder.body)
            .text_color(theme.danger)
            .child(said.clone())
    })
}

fn said(line: &'static str, ladder: &Ladder, theme: &Theme) -> Div {
    div()
        .px(space::BLOCK)
        .py(space::LG)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(line)
}

fn steps(view: &Alerts, cx: &mut Context<Alerts>, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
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
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .child(about);
        let row = design::row(format!("{ID}/{}", step.slug()), ladder, theme)
            .min_h(ladder.row_tall)
            .pl(UNDER_MESSAGES)
            .child(design::row_words(design::row_title(label, ladder, theme)).child(about))
            .child(design::radio(on, theme))
            .aria_toggled(on.into());
        items.item(index, design::pressed(row, ladder), Role::RadioButton)
    });
    radios.build().flex().flex_col().children(rows)
}
