//! The opened task: under its title what it says of itself now and whose turn it is, then the flow of what
//! people and agents wrote there with the field to answer in. Its details stand beside the flow where there
//! is room, and else in its place.
use view::design::{Nav, TitleRow, space};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use crate::measures::OpenedLook;
use crate::panes::{Details, Panes};
use crate::ui::READING;
use crate::{Head, Tasks, Word, facts, flow, stages, steer, turns, went, words};

const SUMMARY: &str = "task-summary";

const FLOW_KEEPS: f32 = 0.5;
const FLOW_KEEPS_IN_LARGE_LETTERS: f32 = 0.75;

pub(crate) fn gone(
    view: &Tasks,
    id: u32,
    look: &OpenedLook,
    cx: &mut Context<Tasks>,
) -> AnyElement {
    let OpenedLook { ladder, theme, .. } = look;
    if let Some(refusal) = view.open.refusal() {
        let retry = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.read_anew(cx));
        let said = design::sentence(refusal);
        return design::refused("task", said, ladder, theme, retry).into_any_element();
    }
    div()
        .p(space::BLOCK)
        .child(design::quiet(say!(no_task_id, id), theme))
        .into_any_element()
}

fn title(
    view: &Tasks,
    (id, says): (u32, &str),
    is_a_phones: bool,
    look: &OpenedLook,
    cx: &mut Context<Tasks>,
) -> Stateful<Div> {
    let title = div()
        .id("task-title")
        .role(Role::Heading)
        .aria_level(1)
        .flex_1()
        .min_w_0()
        .text_type(look.sizes.title)
        .font_weight(FontWeight::SEMIBOLD);
    let folded = !is_a_phones && !view.open.shows_summary();
    let text = match folded {
        true => div().truncate().child(says.replace(['\r', '\n'], " ")),
        false => div().child(says.to_owned()),
    };
    if is_a_phones {
        return title.child(text);
    }
    let apart = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.open_apart(cx));
    let said = div().id("task-page-open").min_w_0().child(text);
    let said = design::pressed_row(said, &look.ladder)
        .when_some(view.link_of(id), |said, address| said.resource(address))
        .role(Role::Button)
        .aria_label(says.to_owned())
        .aria_description(say!(opens_task_separately))
        .focusable()
        .on_click(apart);
    title.child(said)
}

fn details_word(view: &Tasks, look: &OpenedLook, cx: &mut Context<Tasks>) -> Stateful<Div> {
    let OpenedLook {
        sizes,
        ladder,
        theme,
    } = look;
    let toggle = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.toggle_details(cx));
    let word = div()
        .id("task-details-open")
        .flex_none()
        .min_h(ladder.hit)
        .flex()
        .items_center()
        .gap(space::XXS)
        .text_type(sizes.line)
        .text_color(theme.muted)
        .child(say!(details))
        .child(design::chevron(ladder, theme));
    design::pressed(word, ladder)
        .role(Role::Button)
        .aria_label(say!(details))
        .aria_expanded(view.details)
        .focusable()
        .on_click(toggle)
}

fn now(view: &Tasks, task: &Head, look: &OpenedLook, cx: &App) -> Option<Stateful<Div>> {
    if task.now.trim().is_empty() {
        return None;
    }
    if !view.open.shows_summary() {
        let preview = words::on_one_line(view.faces(), &task.now);
        let line = div()
            .id("task-now")
            .text_type(look.sizes.said)
            .truncate()
            .child(preview);
        return Some(line);
    }
    let since = view.open.said_now();
    let since = since.map(|line| went::set_at(line, look, cx));
    Some(
        div()
            .id("task-now")
            .flex()
            .flex_col()
            .gap(space::XXS)
            .text_type(look.sizes.said)
            .child(facts::as_written(view, "task-now-words", &task.now, look))
            .children(since),
    )
}

/// Where the network keeps a calendar, by when it is due; unfolded, which meetings are about it too.
fn days(view: &Tasks, look: &OpenedLook, cx: &Context<Tasks>) -> Option<Stateful<Div>> {
    let (days, chain) = (&view.open.days, view.chain.as_deref()?);
    match view.open.shows_summary() {
        true => days_view::ui::lines(days, chain, &look.ladder, &look.theme, cx),
        false => days_view::ui::due(days, chain, &look.ladder, &look.theme, cx),
    }
}

fn titled(
    view: &Tasks,
    named: (u32, &str),
    is_a_phones: bool,
    look: &OpenedLook,
    cx: &mut Context<Tasks>,
) -> Div {
    let title = title(view, named, is_a_phones, look, cx);
    let row = div().flex().items_start().gap(space::MD).child(title);
    match is_a_phones {
        true => row,
        false => row
            .children(view.call_button(look, cx))
            .child(details_word(view, look, cx)),
    }
}

fn toggle(open: bool, look: &OpenedLook, cx: &mut Context<Tasks>) -> Stateful<Div> {
    let ladder = &look.ladder;
    let toggle = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| {
        view.open.summary = Some(!view.open.shows_summary());
        cx.notify();
    });
    let mark = div()
        .id(SUMMARY)
        .flex_none()
        .min_h(ladder.hit)
        .min_w(ladder.hit)
        .flex()
        .items_center()
        .justify_center()
        .gap(space::XS)
        .text_type(look.sizes.line)
        .text_color(look.theme.muted)
        .child(design::fold_mark(open, ladder.icon_row));
    design::pressed(mark, ladder)
        .role(Role::Button)
        .aria_label(say!(the_task))
        .aria_expanded(open)
        .focusable()
        .on_click(toggle)
}

fn says(
    view: &Tasks,
    task: &Head,
    is_a_phones: bool,
    look: &OpenedLook,
    cx: &mut Context<Tasks>,
) -> Div {
    let named = (task.id, task.title.as_str());
    div()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(space::XS)
        .child(titled(view, named, is_a_phones, look, cx))
        .children(days(view, look, cx))
        .children(now(view, task, look, cx))
}

fn refusal(view: &Tasks, task: &Head, look: &OpenedLook, cx: &App) -> Option<Stateful<Div>> {
    let over = matches!(task.status, Word::Done | Word::Cancelled);
    let here = over && view.details_stand(cx) == Details::Folded;
    steer::refused(view, task.id, look).filter(|_| here)
}

fn phone_row(view: &Tasks, look: &OpenedLook, cx: &App) -> bool {
    let panes = Panes::of(view);
    look.ladder.touch && cx.measure(move |size| panes.single_column(size.width))
}

fn head(view: &Tasks, look: &OpenedLook, cx: &mut Context<Tasks>) -> Stateful<Div> {
    let is_a_phones = phone_row(view, look, cx);
    let Some(task) = view.open.head() else {
        return head_to_come(view, is_a_phones, look, cx);
    };
    let lead = turns::leading(view, task, look, cx);
    let row = div().flex().items_start().gap(space::XS);
    let head = framed(is_a_phones, look).flex_none();
    if view.open.shows_summary() {
        let named = (task.id, task.title.as_str());
        let lead = match lead {
            Some(lead) => lead.flex_1().min_w_0().into_any_element(),
            None => titled(view, named, is_a_phones, look, cx)
                .flex_1()
                .min_w_0()
                .into_any_element(),
        };
        let row = row.child(lead).child(toggle(true, look, cx));
        return head.child(row);
    }
    let row = row
        .child(says(view, task, is_a_phones, look, cx).flex_1())
        .child(toggle(false, look, cx));
    let refused = refusal(view, task, look, cx).map(|line| line.truncate());
    head.child(row).children(lead).children(refused)
}

fn body(view: &Tasks, look: &OpenedLook, cx: &mut Context<Tasks>) -> Stateful<Div> {
    let is_a_phones = phone_row(view, look, cx);
    let rest = view.open.head().map(|task| {
        let named = (task.id, task.title.as_str());
        let title = turns::keeps_title_in_body(view, task)
            .then(|| titled(view, named, is_a_phones, look, cx));
        let stages = (!task.stages.is_empty()).then(|| stages::way(task, look));
        div()
            .flex()
            .flex_col()
            .gap(space::LG)
            .px(look.sizes.side)
            .py(space::SM)
            .children(refusal(view, task, look, cx))
            .children(title)
            .children(days(view, look, cx))
            .children(now(view, task, look, cx))
            .children(stages)
    });
    let body = div()
        .id("task-summary-body")
        .border_b_1()
        .border_color(look.theme.border)
        .children(rest);
    match look.ladder.narrow {
        true => body.flex_none(),
        false => body
            .flex_initial()
            .min_h(look.ladder.hit)
            .overflow_y_scroll(),
    }
}

fn head_to_come(
    view: &Tasks,
    is_a_phones: bool,
    look: &OpenedLook,
    cx: &mut Context<Tasks>,
) -> Stateful<Div> {
    let task = design::coming("task-reading", READING, &look.ladder, &look.theme);
    let Some(named) = view.opened.zip(view.open.called.as_deref()) else {
        let task = task.head(design::Lead::Nothing);
        let task = task.said(design::placeholder::ROWS);
        return div().id("task-head").child(task.build());
    };
    framed(is_a_phones, look)
        .child(titled(view, named, is_a_phones, look, cx))
        .child(task.inset().said(design::placeholder::ROWS).build())
}

fn framed(is_a_phones: bool, look: &OpenedLook) -> Stateful<Div> {
    div()
        .id("task-head")
        .flex()
        .flex_col()
        .gap(space::SM)
        .px(look.sizes.side)
        .pt(if is_a_phones { space::XXS } else { space::MD })
        .pb(space::SM)
        .border_b_1()
        .border_color(look.theme.border)
}

fn column(view: &Tasks, look: &OpenedLook, cx: &mut Context<Tasks>) -> AnyElement {
    let drawing = *look;
    let head = cx.part("task-summary-part", move |view, _, cx| {
        head(view, &drawing, cx)
    });
    let open = view.open.head().is_some() && view.open.shows_summary();
    let body = open.then(|| {
        cx.part("task-summary-rest", move |view, _, cx| {
            body(view, &drawing, cx)
        })
    });
    let keeps = match look.ladder.narrow {
        true => FLOW_KEEPS_IN_LARGE_LETTERS,
        false => FLOW_KEEPS,
    };
    let flow = flow::frame(view, keeps, look, cx);
    div()
        .id("task-whole")
        .role(Role::Group)
        .aria_label(say!(the_task))
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .overflow_y_scroll()
        .child(head)
        .children(body)
        .children(view.call_line(look, cx))
        .child(flow)
        .into_any_element()
}

fn details_beside(view: &Tasks, look: &OpenedLook, cx: &mut Context<Tasks>) -> Div {
    let OpenedLook { ladder, theme, .. } = look;
    let shut = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.toggle_details(cx));
    let shut = design::icon_button(
        "task-details-shut",
        design::icon("x", ladder.icon),
        say!(close_details),
        ladder,
        theme,
        shut,
    );
    let head = design::page_header("task-details", say!(details), ladder, theme).action(shut);
    div()
        .h_full()
        .flex()
        .flex_col()
        .child(head)
        .child(facts::section(view, look, cx))
}

pub(crate) fn details_in_place(
    view: &Tasks,
    look: &OpenedLook,
    cx: &mut Context<Tasks>,
) -> AnyElement {
    let OpenedLook { ladder, theme, .. } = look;
    let back = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.toggle_details(cx));
    design::page(
        "task-details",
        say!(details),
        Nav::back(2, back),
        ladder,
        theme,
    )
    .child(facts::section(view, look, cx))
    .into_any_element()
}

fn navigation(
    view: &Tasks,
    look: &OpenedLook,
    cx: &Context<Tasks>,
) -> (AnyElement, Option<AnyElement>) {
    let OpenedLook { ladder, theme, .. } = look;
    let back = cx.listener(|view: &mut Tasks, _: &ClickEvent, window, cx| {
        view.step_back(window, cx);
    });
    let back = match !ladder.touch && view.visits.pops(1) {
        true => design::back_button("task-page", say!(tasks), back, ladder, theme),
        false => design::back_arrow("task-page", back, ladder, theme),
    };
    let list = view.visits.landed_on(1).then(|| {
        let show = cx.listener(|view: &mut Tasks, _: &ClickEvent, window, cx| {
            view.step_under(window, cx);
        });
        design::list_button("task-page", say!(tasks), show, ladder, theme)
    });
    (back, list)
}

fn on_a_phone(view: &Tasks, look: &OpenedLook, cx: &mut Context<Tasks>) -> AnyElement {
    let OpenedLook { ladder, theme, .. } = look;
    let (back, list) = navigation(view, look, cx);
    let row = TitleRow {
        back: true,
        rises: false,
    };
    let row = design::title_row("task-page-title", row, ladder, theme)
        .child(back)
        .child(div().flex_1())
        .children(list)
        .children(view.call_button(look, cx))
        .child(details_word(view, look, cx));
    div()
        .id("task-page")
        .page_depth(1)
        .size_full()
        .flex()
        .flex_col()
        .bg(theme.background)
        .child(row)
        .child(column(view, look, cx))
        .into_any_element()
}

fn in_a_window(
    view: &Tasks,
    beside: bool,
    details: Details,
    look: &OpenedLook,
    cx: &mut Context<Tasks>,
) -> AnyElement {
    let theme = &look.theme;
    let back = (!beside).then(|| {
        let (back, list) = navigation(view, look, cx);
        div()
            .flex_none()
            .flex()
            .gap(space::SM)
            .px(space::SM)
            .pt(space::SM)
            .child(back)
            .children(list)
    });
    let column = div()
        .h_full()
        .flex()
        .flex_col()
        .child(column(view, look, cx));
    let shown = match details {
        Details::Folded | Details::InPlace => div().flex().child(column.flex_1().min_w_0()),
        Details::Docked => {
            let panes = Panes::of(view);
            let edge = design::divider(
                "task-details-resize",
                say!(resize_details),
                |view: &Tasks, size| Panes::of(view).details_held(size),
                theme,
                cx,
                |view: &mut Tasks, width| view.details_w = width,
            );
            let details = panes.details.pane(details_beside(view, look, cx));
            div()
                .flex()
                .child(panes.details.rest(column))
                .child(edge)
                .child(details)
        }
    };
    div()
        .id("task-page")
        .size_full()
        .flex()
        .flex_col()
        .children(back)
        .child(shown.flex_1().min_h_0())
        .into_any_element()
}

pub(crate) fn task_page(
    view: &Tasks,
    id: u32,
    beside: bool,
    details: Details,
    look: &OpenedLook,
    cx: &mut Context<Tasks>,
) -> AnyElement {
    let OpenedLook { ladder, theme, .. } = look;
    let is_here = view.open.head().is_some() || view.open.is_being_read();
    if !is_here {
        let back = cx.listener(|view: &mut Tasks, _: &ClickEvent, window, cx| {
            view.step_back(window, cx);
        });
        let list = cx.listener(|view: &mut Tasks, _: &ClickEvent, window, cx| {
            view.step_under(window, cx);
        });
        let nav = match beside {
            true => Nav::Child,
            false if view.visits.landed_on(1) => Nav::landed(1, back, say!(tasks), list),
            false => Nav::back(1, back),
        };
        let page = design::page("task-page", say!(task), nav, ladder, theme);
        return page.child(gone(view, id, look, cx)).into_any_element();
    }
    match phone_row(view, look, cx) {
        true => on_a_phone(view, look, cx),
        false => in_a_window(view, beside, details, look, cx),
    }
}
