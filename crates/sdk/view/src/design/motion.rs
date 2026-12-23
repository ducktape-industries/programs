//! The house motion every view shares: one timing for what arrives, one for what leaves, one
//! for a look that changes in place, one for what gives under a press, one for what pulses while
//! a read runs, and the motions built from them.
use crate::motion::{Leg, Motion, Pose};
use crate::wire::{Curve, Timing};
use gpui::{Pixels, StyleRefinement};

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

pub const CARRY: Timing = Timing {
    duration_ms: 560,
    delay_ms: 0,
    curve: Curve {
        bezier: None,
        spring_damping: Some(0.75),
        steps: None,
    },
};

pub const STAGGER_MS: u32 = 30;

const LAST_TO_WAIT: usize = 10;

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

fn faded(rise: f32) -> Pose {
    Pose {
        style: Some(StyleRefinement {
            opacity: Some(0.),
            ..Default::default()
        }),
        translate: Some([0., rise]),
        ..Default::default()
    }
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
    Motion {
        layout: Some(CHANGE),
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
