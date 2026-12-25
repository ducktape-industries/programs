//! An account's days as squares, a column a week with Monday at its top, deeper the more it did.
//! Today's square pops when its depth changes; the days before it are one picture that stands.
use view::design::{Ladder, space};
use view::motion::{Curve, Enter, Motion, Pose, Timing};
use view::prelude::*;
use view::wire::{CanvasCommand, CanvasShape};
use view::{Canvas, Div, StyleRefinement};

use crate::days::{DAY, Days, WEEKS};
use crate::decode::grouped;
use crate::words;

const GAP: f32 = 3.;
const ROUNDING: f32 = 2.;
const DEPTHS: [f32; 4] = [0., 0.25, 0.5, 0.85];
const DEEPEST: u64 = 3;
const RING: f32 = 3.6;
const RING_STARTS: f32 = 1.4;
const RING_TINT: f32 = 0.7;

const POP: Timing = Timing {
    duration_ms: 520,
    delay_ms: 0,
    curve: Curve {
        bezier: None,
        spring_damping: Some(0.42),
        steps: None,
    },
};
const SPREADS: Timing = Timing {
    duration_ms: 700,
    delay_ms: 0,
    curve: Curve {
        bezier: Some([0.2, 0.0, 0.4, 1.0]),
        spring_damping: None,
        steps: None,
    },
};

/// The side of a day's square, and how much of the window its page leaves the squares.
pub(super) struct Room {
    pub(super) side: f32,
    pub(super) beside: Pixels,
}

fn weekday(day: u64) -> u64 {
    (day + 3) % 7
}

fn enters(pose: Pose, timing: Timing) -> Motion {
    Motion {
        enter: Some(Enter {
            pose,
            timing,
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn tone(depth: u64, theme: &Theme) -> Hsla {
    match depth {
        0 => theme.surface_raised,
        depth => theme
            .background
            .blend(theme.success.opacity(DEPTHS[depth as usize])),
    }
}

fn square(at: [f32; 2], side: f32, tone: Hsla) -> CanvasCommand {
    CanvasCommand::Draw {
        shape: CanvasShape::Rectangle {
            position: at,
            size: [side; 2],
            radius: [ROUNDING; 4],
        },
        fill: Some(tone),
        even_odd: false,
        stroke: None,
    }
}

fn todays(days: &Days, today: u64, depth: u64, side: f32, theme: &Theme, cx: &App) -> Div {
    let moved = days.today.row(today, depth, cx);
    let plate = |depth: u64| {
        div()
            .absolute()
            .inset_0()
            .rounded(px(ROUNDING))
            .bg(tone(depth, theme))
    };
    let at = div().relative().size(px(side));
    let Some(moved) = moved else {
        return at.child(plate(depth));
    };
    let unseen = Pose {
        scale: Some(0.),
        ..Default::default()
    };
    let small_and_seen = Pose {
        style: Some(StyleRefinement {
            opacity: Some(1.),
            ..Default::default()
        }),
        scale: Some(RING_STARTS / RING),
        ..Default::default()
    };
    at.child(plate(moved.from))
        .child(
            div()
                .id(SharedString::from(format!("today-ring-{}", moved.times)))
                .absolute()
                .inset(px(side * (1. - RING) / 2.))
                .rounded_full()
                .border_2()
                .border_color(theme.success.opacity(RING_TINT))
                .opacity(0.)
                .motion(enters(small_and_seen, SPREADS)),
        )
        .child(
            plate(depth)
                .id(SharedString::from(format!("today-{}", moved.times)))
                .motion(enters(unseen, POP)),
        )
}

pub(super) fn days(
    days: &Days,
    now: u64,
    room: Room,
    ladder: &Ladder,
    theme: &Theme,
    cx: &App,
) -> Option<Div> {
    if now == 0 {
        return None;
    }
    let Room { side, beside } = room;
    let step = side + GAP;
    let weeks = cx.measure(move |size| {
        let across = f32::from(size.width - beside) + GAP;
        ((across / step) as u64).clamp(1, WEEKS)
    });
    let today = design::local(now) / DAY;
    let first = today.saturating_sub(weekday(today) + 7 * (weeks - 1));
    let busiest = (first..=today).map(|day| days.on(day)).max()?.max(1);
    let lately: Vec<u64> = (today.saturating_sub(6)..=today)
        .map(|day| days.on(day))
        .collect();
    let told = words::days_told(&lately, busiest);
    let depth_of = |day: u64| (days.on(day) * DEEPEST).div_ceil(busiest);
    let at = |day: u64| {
        let (week, row) = ((day - first) / 7, weekday(day));
        [week as f32 * step, row as f32 * step]
    };
    let wide = weeks as f32 * step - GAP;
    let past: Canvas = canvas()
        .size_full()
        .draw((first..today).map(|day| square(at(day), side, tone(depth_of(day), theme))));
    let [left, top] = at(today);
    let count = days.on(today);
    let year = days.since(design::first_day_of_its_year(today));
    let grid = div()
        .id("explorer-days")
        .role(Role::Image)
        .aria_label(words::days_shown(weeks))
        .aria_description(told)
        .relative()
        .w(px(wide))
        .h(px(7. * step - GAP))
        .child(past)
        .child(div().absolute().left(px(left)).top(px(top)).child(todays(
            days,
            today,
            depth_of(today),
            side,
            theme,
            cx,
        )));
    let caption = div()
        .w(px(wide))
        .flex()
        .flex_wrap()
        .justify_between()
        .gap_x(space::MD)
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .child(
            div()
                .flex()
                .gap(space::XS)
                .child(words::TODAY)
                .child(
                    design::rolling("explorer-today", grouped(count), ladder.caption)
                        .text_color(theme.foreground),
                )
                .child(words::transactions(count)),
        )
        .child(words::this_year(year));
    Some(
        div()
            .flex()
            .flex_col()
            .gap(space::MD)
            .child(grid)
            .child(caption),
    )
}
