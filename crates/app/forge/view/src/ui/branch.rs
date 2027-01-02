//! Commits drawn as the branch they stand on: the log's line, which runs down dot by dot as the log
//! opens, and a change's branch beside the one it goes into, which it runs into as it merges.
//! Each plays once; at rest both stand drawn whole.
use view::design::{Ladder, space};
use view::motion::{Curve, Enter, Motion, Pose, Timing};
use view::prelude::*;
use view::wire::{
    CanvasCommand, CanvasLineCap, CanvasLineJoin, CanvasSegment, CanvasShape, CanvasStroke,
};
use view::{Canvas, Div, Stateful, StyleRefinement, relative};

use crate::Forge;
use crate::select::revision_name;
use crate::state::{ChangeTab, change_key};
use crate::words::{self, ref_label};
use forge_contract::{Change, ChangeState};

const LEAD: view::Rems = design::rem(24.);
const LINE: f32 = 2.;
const DOT: f32 = 10.;
const GAP: f32 = 2.;

const EVEN: [f32; 4] = [0., 0., 1., 1.];
const STEP_MS: u32 = 260;
const DRAWN_ONE_BY_ONE: usize = 6;
const LINE_AFTER_MS: u32 = 60;

fn bezier(duration_ms: u32, delay_ms: u32, curve: [f32; 4]) -> Timing {
    Timing {
        duration_ms,
        delay_ms,
        curve: Curve {
            bezier: Some(curve),
            ..Default::default()
        },
    }
}

fn spring(duration_ms: u32, delay_ms: u32) -> Timing {
    Timing {
        duration_ms,
        delay_ms,
        curve: Curve {
            spring_damping: Some(0.45),
            ..Default::default()
        },
    }
}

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

fn styled(style: StyleRefinement) -> Pose {
    Pose {
        style: Some(style),
        ..Default::default()
    }
}

fn unseen() -> Pose {
    Pose {
        scale: Some(0.),
        ..Default::default()
    }
}

fn away(by: [f32; 2]) -> Pose {
    Pose {
        translate: Some(by),
        ..Default::default()
    }
}

/// Where a commit stands in its log.
#[derive(Clone, Copy)]
pub(crate) struct Place {
    pub(crate) turn: Option<usize>,
    pub(crate) newest: bool,
    pub(crate) oldest: bool,
}

impl Place {
    pub(crate) fn of(index: usize, count: usize, turn: Option<usize>) -> Self {
        Self {
            turn,
            newest: index == 0,
            oldest: index + 1 == count,
        }
    }

    fn lands_ms(self) -> Option<u32> {
        let turn = self.turn?.min(DRAWN_ONE_BY_ONE - 1);
        Some(turn as u32 * STEP_MS)
    }

    pub(crate) fn words_arrive(self) -> Option<Motion> {
        let timing = Timing {
            delay_ms: self.lands_ms()?,
            ..design::ARRIVE
        };
        let hidden = styled(StyleRefinement::default().opacity(0.));
        Some(from(hidden, timing))
    }
}

pub(crate) fn stretch_with_its_dot(place: Place, over_and_under: view::Rems, theme: &Theme) -> Div {
    let tone = match place.newest {
        true => theme.highlight,
        false => theme.foreground,
    };
    let half = STEP_MS / 2;
    let line = |id: &'static str, shown: bool, begins: Option<u32>| {
        let grows = begins.map(|at| {
            let none = StyleRefinement::default().h(relative(0.));
            from(styled(none), bezier(half, at, EVEN))
        });
        let line = div()
            .id(id)
            .absolute()
            .top_0()
            .left_0()
            .w_full()
            .h(relative(1.))
            .bg(theme.border_strong)
            .when_some(grows, Stateful::motion);
        div()
            .relative()
            .flex_1()
            .w(px(LINE))
            .children(shown.then_some(line))
    };
    let lands = place.lands_ms();
    let reached = lands.map(|at| (at + LINE_AFTER_MS).saturating_sub(half));
    let left = lands.map(|at| at + LINE_AFTER_MS);
    let dot = div()
        .id("dot")
        .flex_none()
        .size(px(DOT))
        .my(px(GAP))
        .rounded_full()
        .bg(tone)
        .when_some(lands, |dot, at| dot.motion(from(unseen(), spring(420, at))));
    div()
        .self_stretch()
        .my(-over_and_under)
        .w(LEAD)
        .flex_none()
        .flex()
        .flex_col()
        .items_center()
        .child(line("above", !place.newest, reached))
        .child(dot)
        .child(line("below", !place.oldest, left))
}

const HEIGHT: f32 = 104.;
const INSET: f32 = 24.;
const TOP: f32 = 34.;
const LOW: f32 = 74.;
const EARLIER: f32 = INSET + 28.;
const LEAVES: f32 = INSET + 92.;
const LEVELS: f32 = LEAVES + 46.;
const TIP: f32 = LEAVES + 88.;
const ENDS: f32 = LEAVES + 92.;
const RUN_IN: f32 = 72.;
const MEETS: f32 = ENDS + RUN_IN;
const STROKE: f32 = 2.5;
const APART: f32 = DOT + 4.;
const DISC: f32 = 26.;
const RIPPLE: f32 = 60.;
const RUNS_MS: u32 = 620;
const MEETS_MS: u32 = 600;
const RISES: [f32; 4] = [0.6, 0., 0.35, 1.];

fn stroked(segments: Vec<CanvasSegment>, tone: Hsla) -> CanvasCommand {
    CanvasCommand::Draw {
        shape: CanvasShape::Path(segments),
        fill: None,
        even_odd: false,
        stroke: Some(CanvasStroke {
            color: tone,
            width: STROKE,
            cap: CanvasLineCap::Butt,
            join: CanvasLineJoin::Round,
            dash: Vec::new(),
            dash_offset: 0,
        }),
    }
}

fn beside(tone: Hsla) -> Canvas {
    let leaves = CanvasSegment::Bezier {
        a: [LEAVES + 24., TOP],
        b: [LEAVES + 14., LOW],
        end: [LEAVES + 42., LOW],
    };
    let path = vec![
        CanvasSegment::Move([LEAVES, TOP]),
        leaves,
        CanvasSegment::Line([ENDS, LOW]),
    ];
    canvas()
        .absolute()
        .top_0()
        .left_0()
        .w(px(MEETS))
        .h(px(HEIGHT))
        .draw([stroked(path, tone)])
}

fn runs_in(tone: Hsla, plays: bool) -> Stateful<Div> {
    let [ax, ay, bx, by] = RISES;
    let at = |x: f32, y: f32| [RUN_IN * x, LOW + (TOP - LOW) * y];
    let rises = CanvasSegment::Bezier {
        a: at(ax, ay),
        b: at(bx, by),
        end: at(1., 1.),
    };
    let path = vec![CanvasSegment::Move(at(0., 0.)), rises];
    let none = StyleRefinement::default().w(px(0.));
    let grows = plays.then(|| from(styled(none), bezier(RUNS_MS, 0, EVEN)));
    let drawn = canvas()
        .absolute()
        .top_0()
        .left_0()
        .w(px(RUN_IN))
        .h(px(HEIGHT))
        .draw([stroked(path, tone)]);
    div()
        .id("runs-in")
        .absolute()
        .top_0()
        .left(px(ENDS))
        .w(px(RUN_IN))
        .h(px(HEIGHT))
        .overflow_hidden()
        .when_some(grows, Stateful::motion)
        .child(drawn)
}

fn around(x: f32, y: f32, side: f32) -> Div {
    div()
        .absolute()
        .left(px(x - side / 2.))
        .top(px(y - side / 2.))
        .size(px(side))
}

fn dot(x: f32, y: f32, tone: Hsla) -> Div {
    around(x, y, DOT).rounded_full().bg(tone)
}

fn goes_in(tone: Hsla) -> Stateful<Div> {
    let across = from(away([-RUN_IN, 0.]), bezier(RUNS_MS, 0, EVEN));
    let up = from(away([0., LOW - TOP]), bezier(RUNS_MS, 0, RISES));
    let shown = div().id("up").size_full().rounded_full().bg(tone);
    around(MEETS, TOP, DOT)
        .id("across")
        .motion(across)
        .child(shown.motion(up))
}

fn met(plays: bool, theme: &Theme) -> Vec<AnyElement> {
    let tone = theme.highlight;
    let ripple = plays.then(|| {
        let begins = Pose {
            style: Some(StyleRefinement::default().opacity(0.5)),
            ..unseen()
        };
        around(MEETS, TOP, RIPPLE)
            .id("ripple")
            .rounded_full()
            .border_2()
            .border_color(tone)
            .opacity(0.)
            .motion(from(begins, bezier(600, MEETS_MS, EVEN)))
            .into_any_element()
    });
    let pops = plays.then(|| from(unseen(), spring(480, MEETS_MS)));
    let disc = around(MEETS, TOP, DISC)
        .id("met")
        .rounded_full()
        .bg(tone)
        .flex()
        .items_center()
        .justify_center()
        .when_some(pops, Stateful::motion)
        .child(design::icon("check", design::rem(15.)).text_color(theme.background))
        .into_any_element();
    ripple.into_iter().chain([disc]).collect()
}

pub(crate) fn branch_beside_its_target(
    forge: &Forge,
    change: &Change,
    cx: &App,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let key = change_key(&forge.repo_name(), change.n);
    let moved = forge.merges.row(key, change.state, cx);
    let is_merged = change.state == ChangeState::Merged;
    let plays = is_merged && moved.is_some_and(|moved| moved.from == ChangeState::Open);
    let tone = match change.state {
        ChangeState::Open | ChangeState::Merged => theme.highlight,
        ChangeState::Closed => theme.faint,
    };
    let into = ref_label(&change.into);
    let from = ref_label(&revision_name(&change.from));
    let brings = forge.change_tab_count(ChangeTab::Commits).unwrap_or(1);
    let most = ((TIP - LEVELS) / APART) as u64 + 1;
    let dots = brings.clamp(1, most);
    let gap = (TIP - LEVELS) / dots.saturating_sub(1).max(1) as f32;
    let commits = (0..dots).map(|n| dot(TIP - gap * n as f32, LOW, tone));
    let line = div()
        .absolute()
        .top(px(TOP - LINE / 2.))
        .left(px(INSET))
        .right(px(INSET))
        .h(px(LINE))
        .bg(theme.border_strong);
    let named = div()
        .absolute()
        .top(space::XS)
        .left(px(INSET))
        .right(px(INSET))
        .truncate()
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(into.clone());
    div()
        .id(crate::id("forge-change-branch"))
        .role(Role::Image)
        .aria_label(words::branch_stands(&from, &into, change.state))
        .relative()
        .flex_none()
        .w_full()
        .h(px(HEIGHT))
        .overflow_hidden()
        .border_y_1()
        .border_color(theme.border)
        .child(named)
        .child(line)
        .child(beside(tone))
        .children(is_merged.then(|| runs_in(tone, plays)))
        .child(dot(EARLIER, TOP, theme.foreground))
        .child(dot(LEAVES, TOP, theme.foreground))
        .children(commits)
        .children(plays.then(|| goes_in(tone)))
        .children(is_merged.then(|| met(plays, theme)).into_iter().flatten())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_past_the_ones_drawn_one_by_one_comes_with_the_last_of_them() {
        let lands = |turn| Place::of(turn, 90, Some(turn)).lands_ms();
        assert_eq!(
            [lands(0), lands(1), lands(5)],
            [Some(0), Some(260), Some(1300)]
        );
        assert_eq!(lands(40), lands(5));
        assert!(Place::of(3, 90, None).words_arrive().is_none());
    }
}
