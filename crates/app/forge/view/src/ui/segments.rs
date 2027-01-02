//! How far a commit's checks are, as one bar: a segment a check, the ones that ended first, each
//! filled as it ends while the page shows it; a band crosses the next two until they end.
use forge_contract::{CheckState, CommitStatus};
use view::motion::{Curve, Motion, Pose, Repeat, Timing};
use view::prelude::*;
use view::{Div, FontWeight, Stateful, StyleRefinement};

use crate::Forge;
use crate::select::standing_checks;
use crate::ui::components::{id, step_of};
use crate::words;
use view::design::Ladder;

const HEIGHT: f64 = 10.;
const GAP: f64 = 4.;
const BAND: f32 = 0.5;
const BAND_SHADE: f32 = 0.4;
const CROSSED_AT_ONCE: usize = 2;

const FILLS: Timing = Timing {
    duration_ms: 320,
    delay_ms: 0,
    curve: Curve {
        bezier: Some([0.2, 0.7, 0.1, 1.0]),
        spring_damping: None,
        steps: None,
    },
};
const CROSSES: Timing = Timing {
    duration_ms: 1100,
    delay_ms: 0,
    curve: Curve {
        bezier: Some([0.0, 0.0, 1.0, 1.0]),
        spring_damping: None,
        steps: None,
    },
};

pub(crate) fn render(
    forge: &Forge,
    commit: &str,
    statuses: &[CommitStatus],
    ladder: &Ladder,
    theme: &Theme,
    cx: &App,
) -> Stateful<Div> {
    let goes_on = |status: &CommitStatus| status.state == CheckState::Pending;
    let mut turns = standing_checks(statuses);
    turns.sort_by_key(|status| match goes_on(status) {
        true => (true, 0),
        false => (false, status.height),
    });
    let ended = turns.iter().filter(|status| !goes_on(status)).count();
    let segments = turns.iter().enumerate().map(|(place, status)| {
        let reporter = forge.principal_name(&status.reporter);
        let check = format!("{commit}/{reporter}/{}", status.context);
        let ends = forge
            .checks
            .row(check, step_of(&status.state), cx)
            .is_some();
        let crossed = place < ended + CROSSED_AT_ONCE;
        let within = match goes_on(status) {
            true => crossed.then(|| band(theme)),
            false => fill(&status.state, ends, theme),
        };
        div()
            .id(id(format!("forge-segment-{place}")))
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .bg(theme.surface_raised)
            .children(within)
    });
    let (said, tone) = words::so_far(&turns);
    let tone = match tone {
        design::Tone::Good => theme.success,
        design::Tone::Danger => theme.danger,
        _ => theme.foreground,
    };
    div()
        .id(id("forge-segments"))
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .child(
            div()
                .flex()
                .h(design::rem(HEIGHT))
                .gap(design::rem(GAP))
                .children(segments),
        )
        .child(
            div()
                .text_type(ladder.secondary)
                .font_weight(FontWeight::MEDIUM)
                .text_color(tone)
                .child(said),
        )
}

fn fill(state: &CheckState, ends: bool, theme: &Theme) -> Option<Stateful<Div>> {
    let tone = match state {
        CheckState::Passed => theme.success,
        CheckState::Failed | CheckState::Errored => theme.danger,
        CheckState::Pending | CheckState::Superseded { .. } => return None,
    };
    let mut empty = StyleRefinement::default();
    empty.size.width = Some(view::relative(0.).into());
    let from_empty = Pose {
        style: Some(empty),
        ..Default::default()
    };
    let motion = match ends {
        true => design::comes_from(from_empty, FILLS),
        false => design::stands(),
    };
    let fill = div().id("ended").absolute().top_0().left_0().h_full();
    Some(fill.w(view::relative(1.)).bg(tone).motion(motion))
}

fn band(theme: &Theme) -> Stateful<Div> {
    let mut across = StyleRefinement::default();
    across.inset.left = Some(view::relative(1.).into());
    let crosses = Motion {
        repeat: Some(Repeat {
            pose: Pose {
                style: Some(across),
                ..Default::default()
            },
            timing: CROSSES,
            ..Default::default()
        }),
        ..Default::default()
    };
    div()
        .id("goes-on")
        .absolute()
        .top_0()
        .left(view::relative(-BAND))
        .w(view::relative(BAND))
        .h_full()
        .bg(theme.muted.opacity(BAND_SHADE))
        .motion(crosses)
}
