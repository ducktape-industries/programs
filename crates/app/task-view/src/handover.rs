//! The people of the opened task, whose it is first. A handover the reader watched is drawn as one:
//! who had it, the task flying across, and who has it now, in the line above as well.
use view::design::{CHANGE, LEAVE, Ladder, Moved, bumps};
use view::motion::Timing;
use view::prelude::*;
use view::{Div, Stateful, StyleRefinement, relative};

use crate::flight::{FLIGHT, flies};
use crate::{Head, Tasks};

const APART: f32 = 84.;
const CLEAR_OF_A_FACE: f32 = 8.;
const DOTS: usize = 9;
const DOT: f32 = 3.2;
const DOTS_RISE: f32 = 16.;
const DOTS_LEAVE_MS: u32 = 900;
const CARD: f32 = 22.;
const CARD_CLEARS: f32 = 4.;
const CORNER: f32 = 4.;
const GLYPH: f32 = 13.;
const HAD_IT: f32 = 0.55;
const PASSED: f32 = 0.19;
const LANDS_BEFORE_MS: u32 = 40;

pub(crate) type Handed = Option<Moved<Option<u64>>>;

fn face(view: &Tasks, account: u64, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let name = view.who(Some(account));
    design::face(view.face(account), ladder.icon_row, theme)
        .id(format!("person-{account}"))
        .role(Role::Image)
        .aria_label(name)
}

fn once(id: impl Into<ElementId>, from: f32, rests: f32, timing: Timing) -> Stateful<Div> {
    let shown = StyleRefinement::default().opacity(from);
    div()
        .id(id)
        .opacity(rests)
        .motion(design::clears_from(shown, timing))
}

fn way(theme: &Theme) -> Stateful<Div> {
    let dots = (0..DOTS).map(|dot| {
        let along = (dot as f32 + 0.5) / DOTS as f32;
        let passes = Timing {
            delay_ms: (FLIGHT.duration_ms as f32 * along) as u32,
            ..LEAVE
        };
        let across = CLEAR_OF_A_FACE + (APART - 2. * CLEAR_OF_A_FACE) * along;
        let up = DOTS_RISE * (std::f32::consts::PI * along).sin();
        once(("dot", dot), HAD_IT, PASSED, passes)
            .absolute()
            .left(px(across - DOT / 2.))
            .top(px(-up - DOT / 2.))
            .size(px(DOT))
            .rounded_full()
            .bg(theme.agent)
    });
    let leaves = Timing {
        delay_ms: DOTS_LEAVE_MS,
        ..LEAVE
    };
    once("way", 1., 0., leaves).children(dots)
}

fn carried(theme: &Theme) -> Div {
    let card = div()
        .size(px(CARD))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(CORNER))
        .border_1()
        .border_color(theme.agent)
        .bg(theme.background)
        .child(design::icon("file-text", design::of_px(px(GLYPH))).text_color(theme.agent));
    div()
        .absolute()
        .left(px(APART - CARD_CLEARS - CARD / 2.))
        .top(px(-CARD / 2.))
        .child(flies(APART - 2. * CARD_CLEARS, card))
}

fn across(theme: &Theme) -> Div {
    let line = div()
        .absolute()
        .left_0()
        .top(relative(0.5))
        .child(way(theme))
        .child(carried(theme));
    div()
        .relative()
        .flex_none()
        .self_stretch()
        .w(px(APART))
        .child(line)
}

fn handed_over(
    view: &Tasks,
    (had, has, times): (u64, u64, u64),
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let had = once("had-it", 1., HAD_IT, FLIGHT).child(face(view, had, ladder, theme));
    let has = bumps(
        FLIGHT.duration_ms - LANDS_BEFORE_MS,
        face(view, has, ladder, theme),
    );
    div()
        .id(("handed", times))
        .flex()
        .flex_none()
        .items_center()
        .child(had)
        .child(across(theme))
        .child(has)
}

pub(crate) fn faces(
    view: &Tasks,
    task: &Head,
    handed: &Handed,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Stateful<Div> {
    let people = view.open.people.as_ref();
    let watched = handed
        .as_ref()
        .and_then(|moved| Some((moved.from?, task.owner?, moved.times)));
    let first = match watched {
        Some(moved) => Some(handed_over(view, moved, ladder, theme)),
        None => task.owner.map(|owner| face(view, owner, ladder, theme)),
    };
    let had = watched.map(|(had, ..)| had);
    let others = (people.iter().flat_map(|people| people.rows()))
        .filter(|account| ![task.owner, had].contains(&Some(**account)));
    let others: Vec<_> = others
        .map(|account| face(view, *account, ladder, theme))
        .collect();
    let goes_on = people.is_some_and(|people| people.goes_on());
    let more = goes_on.then(|| {
        let more = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.more_people(cx));
        design::button("more-people", "More", ladder, theme, more).small()
    });
    div()
        .id("participants")
        .role(Role::Group)
        .aria_label("People in it")
        .flex()
        .flex_wrap()
        .items_center()
        .gap(design::space::XS)
        .children(first)
        .children(others)
        .children(more)
}

pub(crate) fn whose(
    view: &Tasks,
    task: &Head,
    handed: &Handed,
    asked: String,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let owner = view.who(task.owner);
    let before = handed.as_ref().map(|moved| {
        let had = view.who(moved.from);
        (SharedString::from(had), moved.times)
    });
    let owner = div()
        .id("task-owner")
        .when(!ladder.narrow, Styled::whitespace_nowrap)
        .child(owner);
    let name = design::rolled_line(owner, before, FLIGHT.duration_ms)
        .when(!ladder.narrow, Styled::flex_none);
    let gives_way = Timing {
        delay_ms: FLIGHT.duration_ms,
        ..CHANGE
    };
    let rest = design::one_line(div().id("task-asked").min_w_0(), ladder)
        .motion(design::slides_in(gives_way))
        .child(asked);
    design::wraps(div().flex().gap(design::space::XS), ladder)
        .min_w_0()
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .child("owner")
        .child(name)
        .child(rest)
}
