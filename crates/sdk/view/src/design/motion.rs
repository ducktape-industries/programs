//! The house motion every view shares: one timing for what arrives, one for what leaves, one
//! for a look that changes in place, one for what gives under a press, one for what pulses while
//! a read runs, and the motions built from them.
use crate::motion::{Leg, Motion, Pose, Scrolled};
use crate::prelude::*;
use crate::wire::{Curve, Timing};
use crate::{Div, Hsla, Rems, Stateful, StyleRefinement};
use gpui::{Pixels, relative};

const RECEDED: f32 = 0.86;
const RECEDED_FADE: f32 = 0.35;
const READ_LINE: Pixels = px(2.);

pub const ARRIVE: Timing = Timing {
    duration_ms: 250,
    delay_ms: 0,
    curve: Curve {
        bezier: Some([0.05, 0.7, 0.1, 1.0]),
        spring_damping: None,
        steps: None,
    },
};

pub const LEAVE: Timing = Timing {
    duration_ms: 200,
    delay_ms: 0,
    curve: Curve {
        bezier: Some([0.3, 0.0, 0.8, 0.15]),
        spring_damping: None,
        steps: None,
    },
};

pub const CHANGE: Timing = Timing {
    duration_ms: 200,
    delay_ms: 0,
    curve: Curve {
        bezier: Some([0.2, 0.0, 0.0, 1.0]),
        spring_damping: None,
        steps: None,
    },
};

pub const TAP: Timing = Timing {
    duration_ms: 420,
    delay_ms: 0,
    curve: Curve {
        bezier: None,
        spring_damping: Some(0.42),
        steps: None,
    },
};

pub const DROP: Timing = Timing {
    duration_ms: 130,
    ..LEAVE
};

pub const KICK: Timing = Timing {
    delay_ms: DROP.duration_ms,
    ..TAP
};

pub const LATCH: Timing = Timing {
    delay_ms: DROP.duration_ms,
    ..CHANGE
};

pub const POP: Timing = Timing {
    duration_ms: 420,
    delay_ms: 0,
    curve: Curve {
        bezier: None,
        spring_damping: Some(0.5),
        steps: None,
    },
};

pub const STROKE: Timing = Timing {
    duration_ms: 250,
    delay_ms: 0,
    curve: Curve {
        bezier: Some([0.3, 0.0, 0.3, 1.0]),
        spring_damping: None,
        steps: None,
    },
};

pub const SINK: Timing = Timing {
    duration_ms: 420,
    delay_ms: 900,
    curve: Curve {
        bezier: Some([0.3, 0.0, 0.1, 1.0]),
        spring_damping: None,
        steps: None,
    },
};

pub const GROW: Timing = Timing {
    duration_ms: 520,
    delay_ms: 0,
    curve: Curve {
        bezier: Some(GROWS),
        spring_damping: None,
        steps: None,
    },
};

pub const CARRY: Timing = Timing {
    duration_ms: 560,
    delay_ms: 0,
    curve: Curve {
        bezier: None,
        spring_damping: Some(0.75),
        steps: None,
    },
};

pub(super) const GROWS: [f32; 4] = [0.2, 0.7, 0.1, 1.0];
const GROW_STAGGER_MS: u32 = 45;

pub const fn along(duration_ms: u32, delay_ms: u32, bezier: [f32; 4]) -> Timing {
    Timing {
        duration_ms,
        delay_ms,
        curve: Curve {
            bezier: Some(bezier),
            spring_damping: None,
            steps: None,
        },
    }
}

pub const fn sprung(duration_ms: u32, delay_ms: u32, damping: f32) -> Timing {
    Timing {
        duration_ms,
        delay_ms,
        curve: Curve {
            bezier: None,
            spring_damping: Some(damping),
            steps: None,
        },
    }
}

pub const TURNS_OVER: Timing = along(300, 0, [0.3, 0.0, 0.2, 1.0]);

pub const LEADS: Timing = along(200, 0, [0.2, 0.0, 0.0, 1.0]);

pub const TRAILS: Timing = along(330, 0, [0.2, 0.0, 0.0, 1.0]);

pub const FOLD: Timing = along(320, 0, [0.2, 0.0, 0.0, 1.0]);

pub const GOES_ON: Timing = along(400, 0, [0.2, 0.0, 0.0, 1.0]);

pub const COMES_OUT: Timing = sprung(420, 0, 0.68);

pub const SHUTS: Timing = along(180, 0, [0.4, 0.0, 1.0, 1.0]);

pub const DRAWN_OUT: Timing = along(340, 0, [0.2, 0.0, 0.0, 1.0]);

pub const CROSS_OUT: Timing = along(155, 0, [0.2, 0.0, 0.0, 1.0]);

pub const CROSS_IN: Timing = along(155, 125, [0.2, 0.0, 0.0, 1.0]);

pub const WAKES: Timing = sprung(460, 0, 0.42);

pub const RIPPLE: Timing = along(760, 0, [0.1, 0.6, 0.2, 1.0]);

pub const WIPE: Timing = along(620, 0, [0.3, 0.0, 0.7, 1.0]);

const CLOSES_BEHIND: Timing = along(260, 1000, [0.3, 0.0, 0.1, 1.0]);

pub const OPENS_IN_PLACE: Timing = along(380, 0, [0.2, 0.0, 0.0, 1.0]);

pub const STAGGER_MS: u32 = 30;

pub(super) const LAST_TO_WAIT: usize = 10;

const RIPPLED: f32 = 0.13;

// gpui-kit's skeleton (`skeleton.rs`): opacity 1 to 0.5 and back over two seconds, eased in
// and out each way.
pub const PULSE: Timing = Timing {
    duration_ms: 1000,
    delay_ms: 0,
    curve: Curve {
        bezier: Some([0.42, 0.0, 0.58, 1.0]),
        spring_damping: None,
        steps: None,
    },
};

pub const TURN: Timing = Timing {
    duration_ms: 800,
    delay_ms: 0,
    curve: Curve {
        bezier: Some([0.42, 0.0, 0.58, 1.0]),
        spring_damping: None,
        steps: None,
    },
};

pub(super) fn faded(rise: f32) -> Pose {
    Pose {
        style: Some(StyleRefinement {
            opacity: Some(0.),
            ..Default::default()
        }),
        translate: Some([0., rise]),
        ..Default::default()
    }
}

pub fn grows_in_turn(turn: usize) -> Timing {
    Timing {
        delay_ms: GROW_STAGGER_MS * turn.min(LAST_TO_WAIT) as u32,
        ..GROW
    }
}

pub fn comes_from(pose: Pose, timing: Timing) -> Motion {
    Motion {
        enter: Some(Leg {
            pose,
            timing,
            alternate: false,
        }),
        ..Default::default()
    }
}

pub fn fades_from(opacity: f32, timing: Timing) -> Motion {
    let faded = StyleRefinement {
        opacity: Some(opacity),
        ..Default::default()
    };
    let pose = Pose {
        style: Some(faded),
        ..Default::default()
    };
    comes_from(pose, timing)
}

pub fn appears() -> Motion {
    Motion {
        enter: Some(Leg {
            pose: faded(4.),
            timing: ARRIVE,
            alternate: false,
        }),
        exit: Some(Leg {
            pose: faded(0.),
            timing: LEAVE,
            alternate: false,
        }),
        change: Some(CHANGE),
        ..Default::default()
    }
}

pub fn rolls_from(below: f32, delay_ms: u32) -> Motion {
    let mut from = StyleRefinement::default();
    from.inset.top = Some(relative(below).into());
    let from = Pose {
        style: Some(from),
        ..Default::default()
    };
    comes_from(from, Timing { delay_ms, ..CHANGE })
}

pub fn rolled_line(
    said: impl IntoElement,
    before: Option<(SharedString, u64)>,
    delay_ms: u32,
) -> Div {
    let window = div().relative().flex().min_w_0().overflow_hidden();
    let window = match before {
        None => window.child(said),
        Some((before, times)) => {
            let above = div()
                .absolute()
                .top(relative(-1.))
                .left_0()
                .w_full()
                .h_full()
                .overflow_hidden()
                .whitespace_nowrap()
                .child(before);
            let run = div()
                .id(("line", times))
                .relative()
                .top(relative(0.))
                .min_w_0()
                .motion(rolls_from(1., delay_ms));
            window.child(run.child(said).child(above))
        }
    };
    div().flex().min_w_0().child(window)
}

pub fn pops_in(delay_ms: u32) -> Motion {
    let unseen = Pose {
        scale: Some(0.),
        ..Default::default()
    };
    comes_from(unseen, Timing { delay_ms, ..POP })
}

pub fn arrives() -> Motion {
    arrives_from(4.)
}

pub fn arrives_from(below: f32) -> Motion {
    Motion {
        enter: Some(Leg {
            pose: faded(below),
            timing: ARRIVE,
            alternate: false,
        }),
        ..Default::default()
    }
}

pub fn fades_in() -> Motion {
    arrives_from(0.)
}

pub fn slides() -> Motion {
    slides_after(0)
}

pub fn slides_after(delay_ms: u32) -> Motion {
    Motion {
        layout: Some(Timing { delay_ms, ..CHANGE }),
        ..Default::default()
    }
}

pub fn sinks() -> Motion {
    Motion {
        layout: Some(SINK),
        ..Default::default()
    }
}

pub fn sinks_from(above: Pixels) -> Motion {
    Motion {
        enter: Some(Leg {
            pose: Pose {
                translate: Some([0., -f32::from(above)]),
                ..Default::default()
            },
            timing: SINK,
            alternate: false,
        }),
        ..Default::default()
    }
}

pub fn stands() -> Motion {
    Motion::default()
}

pub fn reorders() -> Motion {
    Motion {
        layout: Some(CHANGE),
        ..changes()
    }
}

pub fn carried(name: impl Into<String>) -> Motion {
    Motion {
        layout: Some(CARRY),
        shared: Some(name.into()),
        ..appears()
    }
}

pub fn goes_on(name: impl Into<String>, what: impl IntoElement) -> Div {
    let name = name.into();
    let motion = Motion {
        goes: Some(GOES_ON),
        shared: Some(name.clone()),
        line: true,
        ..Default::default()
    };
    let what = div().id(name).min_w_0().motion(motion).child(what);
    div().flex().min_w_0().child(what)
}

pub fn opens_in_place(name: impl Into<String>) -> Motion {
    Motion {
        goes: Some(OPENS_IN_PLACE),
        shared: Some(name.into()),
        over: true,
        ..Default::default()
    }
}

pub fn appears_in_turn(turn: Option<usize>, rests: Motion) -> Motion {
    let Some(turn) = turn else {
        return rests;
    };
    let mut enter = arrives().enter;
    if let Some(enter) = enter.as_mut() {
        enter.timing.delay_ms = STAGGER_MS * turn.min(LAST_TO_WAIT) as u32;
    }
    Motion { enter, ..rests }
}

pub fn folds() -> Motion {
    Motion {
        height: Some(FOLD),
        ..Default::default()
    }
}

pub fn stands_as_tall() -> Motion {
    Motion {
        height: Some(along(0, 0, [0., 0., 1., 1.])),
        ..Default::default()
    }
}

pub fn unfolds() -> Motion {
    Motion {
        enter: Some(Leg {
            pose: faded(0.),
            timing: FOLD,
            alternate: false,
        }),
        ..folds()
    }
}

pub fn joins(motion: Motion) -> Motion {
    Motion {
        later: true,
        ..motion
    }
}

pub fn fold_mark(unfolded: bool, size: Rems) -> Stateful<Div> {
    match unfolded {
        true => turned_in("unfolded", "chevron-down", -0.25, size),
        false => turned_in("folded", "chevron-right", 0.25, size),
    }
}

pub fn drop_mark(unfolded: bool, size: Rems) -> Stateful<Div> {
    match unfolded {
        true => turned_in("unfolded", "chevron-up", -0.5, size),
        false => turned_in("folded", "chevron-down", 0.5, size),
    }
}

fn turned_in(part: &'static str, glyph: &str, from: f32, size: Rems) -> Stateful<Div> {
    let turns = Motion {
        enter: Some(Leg {
            pose: Pose {
                rotate_turns: Some(from),
                ..Default::default()
            },
            timing: FOLD,
            alternate: false,
        }),
        ..Default::default()
    };
    div()
        .id(part)
        .flex_none()
        .motion(joins(turns))
        .child(super::icon(glyph, size))
}

pub fn unfolded(id: impl Into<ElementId>, held: Option<impl IntoElement>) -> Stateful<Div> {
    div().id(id).w_full().motion(folds()).children(held)
}

pub fn ripples(colour: Hsla, rests: Motion) -> Motion {
    Motion {
        ripple: Some(Leg {
            pose: Pose {
                style: Some(StyleRefinement {
                    background: Some(colour.opacity(RIPPLED).into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            timing: RIPPLE,
            alternate: false,
        }),
        ..rests
    }
}

pub fn turns_to_dust(rests: Motion) -> Motion {
    Motion {
        dust: Some(WIPE),
        ..rests
    }
}

pub fn in_its_place(id: impl Into<ElementId>, what: impl IntoElement) -> Stateful<Div> {
    let what = div()
        .id("what")
        .w_full()
        .motion(turns_to_dust(Motion::default()))
        .child(what);
    div().id(id).w_full().motion(stands_as_tall()).child(what)
}

pub fn its_place(id: impl Into<ElementId>) -> Stateful<Div> {
    let closes = Motion {
        height: Some(CLOSES_BEHIND),
        ..Default::default()
    };
    div().id(id).w_full().motion(closes).child(div().id("gone"))
}

pub fn opens_behind(id: impl Into<ElementId>, what: impl IntoElement) -> Stateful<Div> {
    let opens = Motion {
        enter: Some(Leg {
            pose: faded(0.),
            timing: CLOSES_BEHIND,
            alternate: false,
        }),
        height: Some(CLOSES_BEHIND),
        later: true,
        ..Default::default()
    };
    div().id(id).w_full().motion(opens).child(what)
}

fn scrolled(of: Option<ElementId>, over: Option<Pixels>, pose: Pose, leaves: bool) -> Motion {
    Motion {
        scrolled: Some(Scrolled {
            of,
            over: over.map(f32::from),
            pose,
            leaves,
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

pub(super) fn settles(of: Option<ElementId>, over: Pixels, from: StyleRefinement) -> Motion {
    scrolled(of, Some(over), styled(from), true)
}

pub fn recedes(of: impl Into<ElementId>, over: Pixels) -> Motion {
    let receded = Pose {
        scale: Some(RECEDED),
        ..styled(StyleRefinement::default().opacity(RECEDED_FADE))
    };
    scrolled(Some(of.into()), Some(over), receded, false)
}

pub fn read_line(
    id: impl Into<ElementId>,
    of: impl Into<ElementId>,
    colour: Hsla,
) -> Stateful<Div> {
    let whole = StyleRefinement::default().w(gpui::relative(1.));
    div()
        .id(id)
        .absolute()
        .top_0()
        .left_0()
        .h(READ_LINE)
        .w(gpui::relative(0.))
        .bg(colour)
        .motion(scrolled(Some(of.into()), None, styled(whole), false))
}

pub fn gives() -> Motion {
    Motion {
        press: Some(TAP),
        ..Default::default()
    }
}

pub fn swells() -> Motion {
    Motion {
        enter: Some(Leg {
            pose: Pose {
                scale: Some(0.2),
                ..faded(0.)
            },
            timing: Timing {
                delay_ms: CROSS_IN.delay_ms,
                ..TAP
            },
            alternate: false,
        }),
        ..Default::default()
    }
}

pub fn eases(timing: Timing) -> Motion {
    Motion {
        change: Some(timing),
        ..Default::default()
    }
}

pub fn pulses() -> Motion {
    Motion {
        repeat: Some(Leg {
            pose: Pose {
                style: Some(StyleRefinement {
                    opacity: Some(0.5),
                    ..Default::default()
                }),
                ..Default::default()
            },
            timing: PULSE,
            alternate: true,
        }),
        ..Default::default()
    }
}

pub fn turns() -> Motion {
    Motion {
        repeat: Some(Leg {
            pose: Pose {
                rotate_turns: Some(1.),
                ..Default::default()
            },
            timing: TURN,
            alternate: false,
        }),
        ..Default::default()
    }
}

pub fn changes() -> Motion {
    Motion {
        change: Some(CHANGE),
        press: Some(CHANGE),
        ..Default::default()
    }
}
