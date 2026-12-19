//! The house motion every view shares: one timing for what arrives, one for what leaves, one
//! for a look that changes in place, and the motions built from them.
use crate::motion::{Leg, Motion, Pose};
use crate::wire::{Curve, Timing};
use gpui::StyleRefinement;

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

pub const STAGGER_MS: u32 = 30;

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

pub fn appears_in_turn(place: usize) -> Motion {
    let mut motion = appears();
    if let Some(enter) = motion.enter.as_mut() {
        enter.timing.delay_ms = STAGGER_MS.saturating_mul(place.min(10) as u32);
    }
    motion
}

pub fn reorders() -> Motion {
    Motion {
        layout: Some(CHANGE),
        ..appears()
    }
}

pub fn changes() -> Motion {
    Motion {
        change: Some(CHANGE),
        press: Some(CHANGE),
        ..Default::default()
    }
}
