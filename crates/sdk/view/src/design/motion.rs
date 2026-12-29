//! The house motion every view shares: one timing for what arrives, one for what leaves, one
//! for a look that changes in place, one for what gives under a press, one for what pulses while
//! a read runs, and the motions built from them.
use crate::motion::{Enter, Exit, Follows, Motion, Moves, Pose, Press, Repeat, Ripple, Scroll};
use crate::prelude::*;
use crate::wire::{Curve, Timing};
use crate::{Div, Hsla, Rems, Stateful, StyleRefinement};
use gpui::{Pixels, relative};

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

pub const GROW: Timing = Timing {
    duration_ms: 520,
    delay_ms: 0,
    curve: Curve {
        bezier: Some(GROWS),
        spring_damping: None,
        steps: None,
    },
};

pub const SINK: Timing = along(420, 900, [0.3, 0.0, 0.1, 1.0]);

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

pub const COMES_OUT: Timing = sprung(420, 0, 0.68);

pub const SHUTS: Timing = along(180, 0, [0.4, 0.0, 1.0, 1.0]);

pub const DRAWN_OUT: Timing = along(340, 0, [0.2, 0.0, 0.0, 1.0]);

pub const CROSS_OUT: Timing = along(155, 0, [0.2, 0.0, 0.0, 1.0]);

pub const CROSS_IN: Timing = along(155, 125, [0.2, 0.0, 0.0, 1.0]);

const MET_WHOLE: Timing = along(110, 210, [0.2, 0.0, 0.0, 1.0]);

pub const WAKES: Timing = sprung(460, 0, 0.42);

pub const RIPPLE: Timing = along(760, 0, [0.1, 0.6, 0.2, 1.0]);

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

/// As long as the host holds back its own loading signs (`LOADING_DELAY`).
pub const READ_UNSEEN_MS: u32 = 200;

/// Longer than a page takes to be read from a network at hand, for a place that is not empty
/// meanwhile.
const HELD_UNSEEN_MS: u32 = 600;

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
        enter: Some(Enter {
            pose,
            timing,
            ..Default::default()
        }),
        ..Default::default()
    }
}

pub(super) fn at_once(delay_ms: u32) -> Timing {
    Timing {
        duration_ms: 1,
        delay_ms,
        curve: Curve::default(),
    }
}

pub fn keeps_its_room(room: StyleRefinement, until_played: Timing) -> Motion {
    let held = Pose {
        style: Some(room),
        ..Default::default()
    };
    comes_from(
        held,
        at_once(until_played.delay_ms + until_played.duration_ms),
    )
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

/// What says something is being read: a read over in a moment shows no sign that it ran. The host
/// plays it in a view's first drawing too on a node that says `aria_busy`.
pub fn shows_if_it_lasts() -> Motion {
    fades_from(0., at_once(READ_UNSEEN_MS))
}

/// Over a place whose parts are read apart: its ground for as long as the signs of a read are unseen,
/// so what is read by then stands there whole at once.
pub fn comes_whole(id: impl Into<ElementId>, ground: Hsla) -> Stateful<Div> {
    div()
        .id(id)
        .aria_busy(true)
        .absolute()
        .inset_0()
        .bg(ground)
        .opacity(0.)
        .motion(fades_from(1., at_once(READ_UNSEEN_MS)))
}

/// `shows_if_it_lasts` over what stood there before, which nobody misses for a while.
pub(crate) fn shows_over_what_stands() -> Motion {
    fades_from(0., at_once(HELD_UNSEEN_MS))
}

/// The whole of its place for as long as that is unseen, and then its own size.
pub(crate) fn covers_what_is_unseen() -> Motion {
    let mut whole = StyleRefinement::default();
    whole.size.width = Some(relative(1.).into());
    whole.size.height = Some(relative(1.).into());
    let whole = Pose {
        style: Some(whole),
        ..Default::default()
    };
    comes_from(whole, at_once(HELD_UNSEEN_MS))
}

pub fn appears() -> Motion {
    Motion {
        enter: Some(Enter {
            pose: faded(4.),
            timing: ARRIVE,
            ..Default::default()
        }),
        exit: Some(Exit {
            pose: faded(0.),
            timing: LEAVE,
            ..Default::default()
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

pub fn rolled_words(room: Vec<Div>, was: Option<(Div, u64)>, now: Div) -> Div {
    let place = |words: Div, top: f32| {
        words
            .absolute()
            .top(relative(top))
            .left_0()
            .w_full()
            .h_full()
    };
    let (motion, times) = match &was {
        Some((_, times)) => (rolls_from(1., 0), *times),
        None => (stands(), 0),
    };
    let run = place(div(), 0.)
        .id(("rolled", times))
        .motion(motion)
        .child(place(now, 0.))
        .children(was.map(|(was, _)| place(was, -1.)));
    let room = room.into_iter().map(|words| words.flex_none().w_full());
    div()
        .relative()
        .w_full()
        .min_w_0()
        .flex()
        .overflow_hidden()
        .children(room.map(|words| words.invisible()))
        .child(run)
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
        enter: Some(Enter {
            pose: faded(below),
            timing: ARRIVE,
            ..Default::default()
        }),
        ..Default::default()
    }
}

pub fn fades_in() -> Motion {
    arrives_from(0.)
}

pub fn slides() -> Motion {
    slides_in(CHANGE)
}

pub fn slides_in(timing: Timing) -> Motion {
    Motion {
        moves: Some(Moves {
            timing,
            ..Default::default()
        }),
        ..Default::default()
    }
}

pub fn sinks() -> Motion {
    slides_in(SINK)
}

pub fn stands() -> Motion {
    Motion::default()
}

pub fn reorders() -> Motion {
    Motion {
        moves: slides().moves,
        ..changes()
    }
}

pub fn carried(name: impl Into<String>) -> Motion {
    Motion {
        moves: Some(Moves {
            timing: CARRY,
            name: Some(name.into()),
            slides: true,
            ..Default::default()
        }),
        ..appears()
    }
}

/// A line of words that goes from the row it names to the page that opens, cut short in either
/// where there is no room for it.
pub fn goes_on(name: impl Into<String>, words: impl IntoElement) -> Div {
    let words = goes_by(name.into(), true).min_w_0().child(words);
    div().flex().min_w_0().child(words)
}

/// A face that goes there. What moves is cut to its box on the way, so the box is the face's own
/// even in a [`super::lead`], which is narrower than a face under a finger.
pub fn face_goes_on(name: impl Into<String>, face: impl IntoElement) -> Div {
    let face = goes_by(name.into(), false).flex_none().child(face);
    div().flex().min_w_0().child(face)
}

fn goes_by(name: String, line: bool) -> Stateful<Div> {
    let motion = Motion {
        moves: Some(Moves {
            timing: CHANGE,
            name: Some(name.clone()),
            line,
            ..Default::default()
        }),
        ..Default::default()
    };
    div().id(name).motion(motion)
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

pub fn joins(motion: Motion) -> Motion {
    let enter = motion.enter.map(|enter| Enter {
        joining: true,
        ..enter
    });
    Motion { enter, ..motion }
}

pub fn fold_mark(unfolded: bool, size: Rems) -> Stateful<Div> {
    match unfolded {
        true => turned_in("unfolded", super::icon("chevron-down", size), -0.25),
        false => turned_in("folded", super::icon("chevron-right", size), 0.25),
    }
}

pub fn drop_mark(unfolded: bool, size: Rems) -> Stateful<Div> {
    match unfolded {
        true => turned_in("unfolded", super::icon("chevron-up", size), -0.5),
        false => turned_in("folded", super::icon("chevron-down", size), 0.5),
    }
}

pub(super) fn fold_mark_until_it_lasts(size: Rems, mark: impl IntoElement) -> Div {
    let arrow = div()
        .id("until-it-lasts")
        .opacity(0.)
        .motion(fades_from(1., at_once(READ_UNSEEN_MS)))
        .child(super::icon("chevron-down", size));
    let mark = div()
        .id("lasts")
        .absolute()
        .inset_0()
        .motion(shows_if_it_lasts())
        .child(mark);
    div()
        .relative()
        .flex_none()
        .child(turned_in("unfolded", arrow, -0.25))
        .child(mark)
}

fn turned_in(part: &'static str, glyph: impl IntoElement, from: f32) -> Stateful<Div> {
    let turns = Motion {
        enter: Some(Enter {
            pose: Pose {
                rotate_turns: Some(from),
                ..Default::default()
            },
            timing: FOLD,
            ..Default::default()
        }),
        ..Default::default()
    };
    div().id(part).flex_none().motion(joins(turns)).child(glyph)
}

pub fn unfolded(id: impl Into<ElementId>, held: Option<impl IntoElement>) -> Stateful<Div> {
    div().id(id).w_full().motion(folds()).children(held)
}

/// [`unfolded`] in a place that itself unfolds, drawn from when it first holds something there
/// (`has_held` says that it did): an app may take one that never held anything for a height on its way,
/// and the place round it then stands open at once, over what slides out from under it.
pub fn unfolded_within(
    id: impl Into<ElementId>,
    held: Option<impl IntoElement>,
    has_held: bool,
) -> Option<Stateful<Div>> {
    let opens = joins(Motion {
        enter: Some(Enter::default()),
        ..folds()
    });
    let stands = held.is_some() || has_held;
    stands.then(|| unfolded(id, held).motion(opens))
}

pub fn comes_once_open() -> Motion {
    joins(fades_from(0., MET_WHOLE))
}

pub fn ripples(colour: Hsla, rests: Motion) -> Motion {
    let ripple = Ripple {
        style: StyleRefinement {
            background: Some(colour.opacity(RIPPLED).into()),
            ..Default::default()
        },
        timing: RIPPLE,
    };
    Motion {
        press: Some(Press {
            ripple: Some(ripple),
            ..rests.press.unwrap_or_default()
        }),
        ..rests
    }
}

pub(super) fn settles(of: Option<ElementId>, over: Pixels, from: StyleRefinement) -> Motion {
    Motion {
        follows: Some(Follows {
            pose: Pose {
                style: Some(from),
                ..Default::default()
            },
            scroll: Some(Scroll {
                of,
                distance: Some(over.into()),
                from_pose: true,
            }),
            ..Default::default()
        }),
        ..Default::default()
    }
}

pub fn gives() -> Motion {
    Motion {
        press: Some(Press {
            timing: TAP,
            ..Default::default()
        }),
        ..Default::default()
    }
}

pub fn swells() -> Motion {
    Motion {
        enter: Some(Enter {
            pose: Pose {
                scale: Some(0.2),
                ..faded(0.)
            },
            timing: Timing {
                delay_ms: CROSS_IN.delay_ms,
                ..TAP
            },
            ..Default::default()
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
        repeat: Some(Repeat {
            pose: Pose {
                style: Some(StyleRefinement {
                    opacity: Some(0.5),
                    ..Default::default()
                }),
                ..Default::default()
            },
            timing: PULSE,
            alternate: true,
            ..Default::default()
        }),
        ..Default::default()
    }
}

pub fn turns() -> Motion {
    Motion {
        repeat: Some(Repeat {
            pose: Pose {
                rotate_turns: Some(1.),
                ..Default::default()
            },
            timing: TURN,
            ..Default::default()
        }),
        ..Default::default()
    }
}

pub fn changes() -> Motion {
    Motion {
        change: Some(CHANGE),
        press: Some(Press {
            timing: CHANGE,
            ..Default::default()
        }),
        ..Default::default()
    }
}
