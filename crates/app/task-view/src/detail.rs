//! The opened task: under its title what it says of itself now and whose turn it is, then the flow of what
//! people and agents wrote there with the field to answer in. Its details stand beside the flow where there
//! is room, and else in its place.
use view::design::{Ladder, Nav, TitleRow, space};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use crate::measures::{Opened, OpenedLook};
use crate::panes::{Details, Panes};
use crate::ui::READING;
use crate::{Head, Tasks, facts, flow, turns, went};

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
    if is_a_phones {
        return title.child(says.to_owned());
    }
    let apart = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.open_apart(cx));
    let said = div().id("task-page-open").child(says.to_owned());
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
        false => row.child(details_word(view, look, cx)),
    }
}

fn head(
    view: &Tasks,
    task: &Head,
    is_a_phones: bool,
    look: &OpenedLook,
    cx: &mut Context<Tasks>,
) -> Stateful<Div> {
    let named = (task.id, task.title.as_str());
    let says = div()
        .flex()
        .flex_col()
        .gap(space::XS)
        .child(titled(view, named, is_a_phones, look, cx))
        .children(now(view, task, look, cx));
    framed(is_a_phones, look)
        .child(says)
        .child(turns::section(look, cx))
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
        .gap(space::LG)
        .px(look.sizes.side)
        .pt(if is_a_phones { space::XXS } else { space::MD })
        .pb(space::MD)
        .border_b_1()
        .border_color(look.theme.border)
}

fn column(
    view: &Tasks,
    task: Option<&Head>,
    is_a_phones: bool,
    look: &OpenedLook,
    cx: &mut Context<Tasks>,
) -> AnyElement {
    let head = match task {
        Some(task) => head(view, task, is_a_phones, look, cx),
        None => head_to_come(view, is_a_phones, look, cx),
    };
    let keeps = match look.ladder.narrow {
        true => FLOW_KEEPS_IN_LARGE_LETTERS,
        false => FLOW_KEEPS,
    };
    let flow = flow::frame(view, keeps, look, cx);
    let column = div().flex_1().min_h_0().flex().flex_col();
    match look.ladder.narrow {
        true => column
            .id("task-whole")
            .role(Role::Group)
            .aria_label(say!(the_task))
            .overflow_y_scroll()
            .child(head.flex_none())
            .child(flow)
            .into_any_element(),
        false => column
            .child(head.flex_initial().min_h_0().overflow_y_scroll())
            .child(flow)
            .into_any_element(),
    }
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

fn details_in_place(view: &Tasks, look: &OpenedLook, cx: &mut Context<Tasks>) -> AnyElement {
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

fn on_a_phone(
    view: &Tasks,
    task: Option<&Head>,
    look: &OpenedLook,
    cx: &mut Context<Tasks>,
) -> AnyElement {
    let OpenedLook { ladder, theme, .. } = look;
    let back = cx.listener(|view: &mut Tasks, _: &ClickEvent, window, cx| {
        view.step_back(window, cx);
    });
    let row = TitleRow {
        back: true,
        rises: false,
    };
    let list = view.visits.landed_on(1).then(|| {
        let show = cx.listener(|view: &mut Tasks, _: &ClickEvent, window, cx| {
            view.step_under(window, cx);
        });
        design::list_button("task-page", say!(tasks), show, ladder, theme)
    });
    let row = design::title_row("task-page-title", row, ladder, theme)
        .child(design::back_arrow("task-page", back, ladder, theme))
        .child(div().flex_1())
        .children(list)
        .child(details_word(view, look, cx));
    div()
        .id("task-page")
        .page_depth(1)
        .size_full()
        .flex()
        .flex_col()
        .bg(theme.background)
        .child(row)
        .child(column(view, task, true, look, cx))
        .into_any_element()
}

fn in_a_window(
    view: &Tasks,
    task: Option<&Head>,
    beside: bool,
    look: &OpenedLook,
    cx: &mut Context<Tasks>,
) -> AnyElement {
    let OpenedLook { ladder, theme, .. } = look;
    let back = (!beside).then(|| {
        let back = cx.listener(|view: &mut Tasks, _: &ClickEvent, window, cx| {
            view.step_back(window, cx);
        });
        let back = design::back_button("task-page", say!(tasks), back, ladder, theme);
        div()
            .flex_none()
            .flex()
            .px(space::SM)
            .pt(space::SM)
            .child(back)
    });
    let column = div()
        .h_full()
        .flex()
        .flex_col()
        .child(column(view, task, false, look, cx));
    let is_docked = task.is_some() && view.details_stand(cx) == Details::Docked;
    let shown = match is_docked {
        false => div().flex().child(column.flex_1().min_w_0()),
        true => {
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
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> AnyElement {
    let look = OpenedLook {
        sizes: Opened::of(ladder),
        ladder: *ladder,
        theme: *theme,
    };
    let task = view.open.head().cloned();
    let is_here = task.is_some() || view.open.is_being_read();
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
        return page.child(gone(view, id, &look, cx)).into_any_element();
    }
    let is_in_place = task.is_some() && view.details_stand(cx) == Details::InPlace;
    if is_in_place {
        return details_in_place(view, &look, cx);
    }
    let is_a_phones = ladder.touch && !beside;
    match is_a_phones {
        true => on_a_phone(view, task.as_deref(), &look, cx),
        false => in_a_window(view, task.as_deref(), beside, &look, cx),
    }
}
