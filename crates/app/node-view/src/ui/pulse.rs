//! What a block does to the network's pane: the heart by its name beats once, and the strip of the
//! newest blocks' intervals slides on by one, the newest growing in. Nothing moves between blocks.
use view::design::{ARRIVE, CHANGE, Ladder, rem, space};
use view::motion::{Curve, Enter, Motion, Pose, Timing};
use view::prelude::*;
use view::wire::{CanvasCommand, CanvasSegment, CanvasShape};
use view::{Canvas, Div, Stateful, StyleRefinement, relative};

use super::network::millis;
use crate::Nodes;
use crate::health::{Blocks, Sample};

const HEART: f32 = 24.;
const RING: f32 = 54.;
const RING_TINT: f32 = 0.35;
const STRIP: usize = 26;
const STRIP_TALL: f64 = 64.;

const BEAT: Timing = Timing {
    duration_ms: 420,
    delay_ms: 0,
    curve: Curve {
        bezier: None,
        spring_damping: Some(0.5),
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

fn from(pose: Pose, timing: Timing) -> Motion {
    Motion {
        enter: Some(Enter {
            pose,
            timing,
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn drawn_heart(tone: Hsla) -> Canvas {
    let to = |a: [f32; 2], b: [f32; 2], end: [f32; 2]| CanvasSegment::Bezier { a, b, end };
    canvas().size(px(HEART)).draw([CanvasCommand::Draw {
        shape: CanvasShape::Path(vec![
            CanvasSegment::Move([12., 21.]),
            to([5., 15.5], [2., 12.], [2., 8.2]),
            to([2., 5.2], [4.3, 3.], [7.2, 3.]),
            to([9.1, 3.], [10.9, 4.], [12., 5.6]),
            to([13.1, 4.], [14.9, 3.], [16.8, 3.]),
            to([19.7, 3.], [22., 5.2], [22., 8.2]),
            to([22., 12.], [19., 15.5], [12., 21.]),
            CanvasSegment::Close,
        ]),
        fill: Some(tone),
        even_odd: false,
        stroke: None,
    }])
}

pub(super) fn heart(height: u64, theme: &Theme) -> Div {
    let tone = theme.danger;
    let small_and_seen = Pose {
        style: Some(StyleRefinement {
            opacity: Some(1.),
            ..Default::default()
        }),
        scale: Some(HEART / RING),
        ..Default::default()
    };
    let big = Pose {
        scale: Some(1.24),
        ..Default::default()
    };
    div()
        .relative()
        .flex_none()
        .size(px(HEART))
        .child(
            div()
                .id(SharedString::from(format!("ring-{height}")))
                .absolute()
                .inset(px((HEART - RING) / 2.))
                .rounded_full()
                .border_2()
                .border_color(tone.opacity(RING_TINT))
                .opacity(0.)
                .motion(from(small_and_seen, SPREADS)),
        )
        .child(
            div()
                .id(SharedString::from(format!("beat-{height}")))
                .absolute()
                .inset_0()
                .motion(from(big, BEAT))
                .child(drawn_heart(tone)),
        )
}

fn bar(point: &Sample, top: f64, is_newest: bool, grows: bool, theme: &Theme) -> Stateful<Div> {
    let share = point.interval_ms.map_or(0., |ms| ms as f64 / top);
    let enter = grows.then(|| Enter {
        pose: Pose {
            style: Some(StyleRefinement::default().h(relative(0.))),
            ..Default::default()
        },
        timing: ARRIVE,
        ..Default::default()
    });
    div()
        .id(SharedString::from(format!("block-{}", point.height)))
        .flex_1()
        .h(relative(share as f32))
        .min_h(px(1.))
        .bg(match is_newest {
            true => theme.foreground,
            false => theme.border_strong,
        })
        .motion(Motion {
            enter,
            change: Some(CHANGE),
            ..design::slides()
        })
}

pub(super) fn strip(ladder: &Ladder, theme: &Theme, cx: &mut Context<Nodes>) -> Memo {
    let (ladder, theme) = (*ladder, *theme);
    cx.part("nodes-strip", move |view, _, cx| {
        let blocks = div()
            .id("nodes-strip-blocks")
            .flex()
            .items_end()
            .gap(space::HAIR)
            .h(rem(STRIP_TALL))
            .overflow_hidden()
            .border_b_1()
            .border_color(theme.border);
        design::section(&theme)
            .id("nodes-strip")
            .child(design::row_caption(say!(block_interval), &ladder, &theme))
            .child(barred(blocks, &view.newest(), &theme, cx))
    })
}

fn barred(strip: Stateful<Div>, blocks: &Blocks, theme: &Theme, cx: &App) -> Stateful<Div> {
    let points = blocks
        .series()
        .map_or(&[][..], |window| window.points.as_slice());
    let shown = &points[points.len().saturating_sub(STRIP)..];
    let Some(newest) = shown.last() else {
        return strip;
    };
    let longest = shown.iter().filter_map(|point| point.interval_ms).max();
    let longest = longest.unwrap_or(1) as f64;
    let heights = shown.iter().map(|point| point.height);
    let came = blocks.came.turns(heights, cx);
    let label = say!(
        last_shown_blocks_newest,
        shown = shown.len(),
        newest = newest
            .interval_ms
            .map_or_else(|| say!(unmeasured).to_owned(), |ms| millis(ms as f64))
    );
    let bars = shown.iter().map(|point| {
        let is_newest = point.height == newest.height;
        let grows = is_newest && came.contains_key(&point.height);
        bar(point, longest, is_newest, grows, theme)
    });
    strip.role(Role::Image).aria_label(label).children(bars)
}
