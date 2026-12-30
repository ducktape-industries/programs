use super::*;

mod before;

fn styled(style: u32) -> Pose {
    Pose {
        style: Some(StyleId(style)),
        scale: Some(f32::NAN),
        ..Default::default()
    }
}

fn bent() -> Timing {
    Timing {
        duration_ms: 200,
        delay_ms: 0,
        curve: Curve {
            bezier: Some([f32::NAN, 0.7, 0.1, 1.0]),
            spring_damping: Some(f32::NAN),
            steps: None,
        },
    }
}

fn every_field() -> Motion {
    Motion {
        enter: Some(Enter {
            pose: Pose {
                rotate_turns: Some(f32::INFINITY),
                translate: Some([f32::NEG_INFINITY, 2.0]),
                ..styled(1)
            },
            timing: bent(),
            joining: true,
        }),
        exit: Some(Exit {
            pose: styled(2),
            timing: bent(),
            dust: true,
        }),
        change: Some(bent()),
        height: Some(bent()),
        press: Some(Press {
            timing: bent(),
            ripple: Some(Ripple {
                style: Some(StyleId(3)),
                timing: bent(),
            }),
        }),
        repeat: Some(Repeat {
            pose: styled(4),
            timing: bent(),
            alternate: true,
            light: Some(Light {
                rest: f32::NAN,
                reach: f32::INFINITY,
            }),
        }),
        moves: Some(Moves {
            timing: bent(),
            name: Some("cover".into()),
            slides: true,
            line: true,
            above: true,
        }),
        follows: Some(Follows {
            pose: styled(5),
            scroll: Some(Scroll {
                of: None,
                distance: Some(f32::NAN),
                from_pose: true,
            }),
            voice: Some(LiveTrack {
                room: "team".into(),
                name: "mic/7".into(),
            }),
            plays: Some(ElementIdWire::Name("film".into())),
        }),
    }
}

#[test]
fn sanitize_makes_every_float_finite() {
    let mut motion = every_field();
    motion.sanitize();
    let wrote = serde_json::to_string(&motion).unwrap();
    assert!(!wrote.contains("null"), "{wrote}");
}

#[test]
fn every_look_a_motion_names_is_a_style_slot() {
    let mut motion = every_field();
    let mut slots: Vec<StyleId> = motion.style_slots().map(|style| *style).collect();
    slots.sort_by_key(|style| style.0);
    assert_eq!(slots, [1, 2, 3, 4, 5].map(StyleId));
}

#[test]
fn a_motion_reads_back_as_it_was_written() {
    let mut motion = every_field();
    motion.sanitize();
    let read: Motion = crate::decode(&crate::encode(&motion)).unwrap();
    assert_eq!(read, motion);
}

fn lasts(duration_ms: u32) -> Timing {
    Timing {
        duration_ms,
        ..Default::default()
    }
}

fn faint() -> Pose {
    Pose {
        scale: Some(0.5),
        ..Default::default()
    }
}

fn leg(timing: Timing) -> before::Leg {
    before::Leg {
        pose: faint(),
        timing,
        alternate: false,
    }
}

fn read(sent: before::Motion) -> Motion {
    crate::decode(&crate::encode(&sent)).unwrap()
}

#[test]
fn a_motion_a_view_built_before_sent_reads_as_what_took_each_of_its_fields() {
    let read = read(before::Motion {
        enter: Some(leg(lasts(90))),
        later: true,
        dust: Some(lasts(900)),
        change: Some(lasts(80)),
        height: Some(lasts(70)),
        press: Some(lasts(60)),
        ripple: Some(before::Leg {
            pose: Pose {
                style: Some(StyleId(3)),
                ..Default::default()
            },
            ..leg(lasts(300))
        }),
        light: Some(before::Light {
            rest: 0.5,
            reach: 54.,
            timing: lasts(800),
        }),
        scrolled: Some(before::Scrolled {
            of: Some(ElementIdWire::Name("rooms".into())),
            over: Some(56.),
            pose: faint(),
            leaves: true,
        }),
        goes: Some(lasts(500)),
        shared: Some("cover".into()),
        line: true,
        over: true,
        ..Default::default()
    });
    let now = Motion {
        enter: Some(Enter {
            pose: faint(),
            timing: lasts(90),
            joining: true,
        }),
        exit: Some(Exit {
            pose: Pose::default(),
            timing: lasts(900),
            dust: true,
        }),
        change: Some(lasts(80)),
        height: Some(lasts(70)),
        press: Some(Press {
            timing: lasts(60),
            ripple: Some(Ripple {
                style: Some(StyleId(3)),
                timing: lasts(300),
            }),
        }),
        repeat: Some(Repeat {
            timing: lasts(800),
            light: Some(Light {
                rest: 0.5,
                reach: 54.,
            }),
            ..Default::default()
        }),
        moves: Some(Moves {
            timing: lasts(500),
            name: Some("cover".into()),
            slides: false,
            line: true,
            above: true,
        }),
        follows: Some(Follows {
            pose: faint(),
            scroll: Some(Scroll {
                of: Some(ElementIdWire::Name("rooms".into())),
                distance: Some(56.),
                from_pose: true,
            }),
            ..Follows::default()
        }),
    };
    assert_eq!(read, now);
}

#[test]
fn a_leg_a_view_built_before_sent_reads_as_the_same_one() {
    let read = read(before::Motion {
        exit: Some(leg(lasts(90))),
        repeat: Some(before::Leg {
            alternate: true,
            ..leg(lasts(800))
        }),
        ..Default::default()
    });
    let now = Motion {
        exit: Some(Exit {
            pose: faint(),
            timing: lasts(90),
            dust: false,
        }),
        repeat: Some(Repeat {
            pose: faint(),
            timing: lasts(800),
            alternate: true,
            light: None,
        }),
        ..Default::default()
    };
    assert_eq!(read, now);
}

#[test]
fn a_node_that_slid_where_it_was_laid_still_does_with_its_name_or_without() {
    let slid = |shared: Option<&str>| {
        let read = read(before::Motion {
            layout: Some(lasts(200)),
            shared: shared.map(Into::into),
            ..Default::default()
        });
        read.moves.unwrap()
    };
    let moves = Moves {
        timing: lasts(200),
        ..Default::default()
    };
    assert_eq!(slid(None), moves);
    let carried = Moves {
        name: Some("room".into()),
        slides: true,
        ..moves
    };
    assert_eq!(slid(Some("room")), carried);
}

#[test]
fn a_node_that_followed_a_voice_still_does() {
    let track = LiveTrack {
        room: "team".into(),
        name: "mic/7".into(),
    };
    let read = read(before::Motion {
        voice: Some(before::Voiced {
            track: Some(track.clone()),
            pose: faint(),
        }),
        ..Default::default()
    });
    let follows = Follows {
        pose: faint(),
        voice: Some(track),
        ..Follows::default()
    };
    assert_eq!(read.follows, Some(follows));
}
