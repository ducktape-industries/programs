//! The house motion every view shares: one timing for what arrives, one for what leaves, one
//! for a look that changes in place, one for what gives under a press, one for what pulses while
//! a read runs, and the motions built from them.
use crate::Div;
use crate::motion::{Leg, Motion, Pose};
use crate::prelude::*;
use crate::wire::{Curve, Timing};
use gpui::{Pixels, StyleRefinement, relative};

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

pub const STAGGER_MS: u32 = 30;

pub(super) const LAST_TO_WAIT: usize = 10;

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

pub fn gives() -> Motion {
    Motion {
        press: Some(TAP),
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
