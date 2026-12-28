//! The picture of a kind of act beside what an agent does: a magnifier that looks about, a pencil that
//! writes and a hammer that strikes, each moving for as long as the act is under way.
use harness_contract::ToolKind;
use view::motion::{Enter, Motion, Pose, Repeat};
use view::prelude::*;
use view::wire::{Curve, Timing};
use view::{Div, Rems, Stateful, StyleRefinement};

const LOOKS_MS: u32 = 900;
const WRITES_MS: u32 = 310;
const STRIKES_MS: u32 = 350;
const ORBIT: f32 = 1.6;
const WRITES: f32 = 1.8;
const WRIST_TURNS: f32 = 0.02;
const RAISED_TURNS: f32 = -0.12;
const HANDLE: [f32; 2] = [4. / 24., 20. / 24.];
const REACH: f32 = 1.2;

const WAVE: Curve = Curve {
    bezier: Some([0.42, 0.0, 0.58, 1.0]),
    spring_damping: None,
    steps: None,
};
const STRIKE: Curve = Curve {
    bezier: Some([0.0, 0.0, 0.3, 1.0]),
    spring_damping: None,
    steps: None,
};

fn goes(pose: Pose, duration_ms: u32, curve: Curve, alternate: bool) -> Motion {
    Motion {
        repeat: Some(Repeat {
            pose,
            timing: Timing {
                duration_ms,
                delay_ms: 0,
                curve,
            },
            alternate,
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn turns(by: f32) -> Motion {
    let pose = Pose {
        rotate_turns: Some(by),
        ..Default::default()
    };
    goes(pose, LOOKS_MS, Curve::default(), false)
}

fn comes_in() -> Motion {
    Motion {
        enter: Some(Enter {
            pose: Pose {
                style: Some(StyleRefinement {
                    opacity: Some(0.),
                    ..Default::default()
                }),
                scale: Some(0.6),
                ..Default::default()
            },
            timing: design::ARRIVE,
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn looks_about(side: Rems, tone: Hsla) -> Stateful<Div> {
    let upright = div()
        .id("upright")
        .absolute()
        .top_0()
        .left(px(ORBIT))
        .size(side)
        .motion(turns(-1.))
        .child(design::icon("search", side).text_color(tone));
    div()
        .id("looks")
        .relative()
        .size(side)
        .motion(turns(1.))
        .child(upright)
}

fn writes(side: Rems, tone: Hsla) -> Stateful<Div> {
    let pose = Pose {
        translate: Some([WRITES, 0.]),
        rotate_turns: Some(WRIST_TURNS),
        ..Default::default()
    };
    div()
        .id("writes")
        .size(side)
        .motion(goes(pose, WRITES_MS * 2, WAVE, true))
        .child(design::icon("pencil", side).text_color(tone))
}

fn strikes(side: Rems, tone: Hsla) -> Div {
    let pose = Pose {
        rotate_turns: Some(RAISED_TURNS),
        ..Default::default()
    };
    let half = HANDLE[1];
    let hammer = design::icon("hammer", side)
        .absolute()
        .left(side * (half - HANDLE[0]))
        .top_0()
        .text_color(tone);
    let about_the_handle = div()
        .id("strikes")
        .absolute()
        .left(side * (HANDLE[0] - half))
        .top_0()
        .size(side * (2. * half))
        .motion(goes(pose, STRIKES_MS * 2, STRIKE, true))
        .child(hammer);
    div().relative().size(side).child(about_the_handle)
}

pub(crate) fn of(kind: ToolKind, text: Rems, theme: &Theme) -> Option<Stateful<Div>> {
    let side = text * REACH;
    let tone = theme.highlight;
    let (id, drawn) = match kind {
        ToolKind::Looks => ("act-looks", looks_about(side, tone).into_any_element()),
        ToolKind::Writes => ("act-writes", writes(side, tone).into_any_element()),
        ToolKind::Runs => ("act-runs", strikes(side, tone).into_any_element()),
        ToolKind::Other(_) => return None,
    };
    let act = div().id(id).flex_none().mx(design::space::HAIR);
    Some(act.motion(comes_in()).child(drawn))
}
