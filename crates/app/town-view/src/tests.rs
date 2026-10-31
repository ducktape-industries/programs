use super::*;
use crate::movement::Direction;
use std::time::Duration;
use view::testing::{Screen, TestAppContext, screens};
use view::{Keystroke, Modifiers};

fn focused_town() -> (TestAppContext, Entity<Town>) {
    let mut cx = TestAppContext::new();
    let town = cx.open::<Town>();
    cx.simulate_focus("town-scene");
    (cx, town)
}

fn frame(cx: &mut TestAppContext, millis: u64) {
    cx.advance_input_clock(Duration::from_millis(millis));
    cx.simulate_animation_frame(Duration::from_millis(millis));
}

fn key_repeat(cx: &mut TestAppContext, key: &'static str) {
    let event = KeyDownEvent {
        keystroke: Keystroke::parse(key).unwrap(),
        is_held: true,
        prefer_character_input: false,
    };
    cx.simulate_event(view::wire::Event::KeyDown {
        handler: cx.interactivity("town-scene").on_key_down.unwrap(),
        phase: view::wire::DispatchPhase::Bubble,
        event: view::wire::interactivity::KeyDown {
            at_micros: cx.input_clock().as_micros() as u64,
            ..(&event).into()
        },
    });
}

#[test]
fn first_display_frame_moves_and_a_single_press_keeps_walking() {
    let (mut cx, town) = focused_town();
    assert!(!cx.wants_animation_frame());
    cx.simulate_key_down("town-scene", "right");
    assert!(cx.wants_animation_frame());
    frame(&mut cx, 16);
    town.read(|town| assert!((town.hero.x - 963.072).abs() < 0.001));
    frame(&mut cx, 16);
    town.read(|town| assert!((town.hero.x - 966.144).abs() < 0.001));
    cx.simulate_key_up("town-scene", "right");
    assert!(!cx.wants_animation_frame());
    assert!(town.read(|town| town.animation_frame.is_none()));
}

#[test]
fn arrows_and_wasd_walk_in_every_direction_without_os_repeat() {
    for (key, direction, x, y) in [
        ("left", Direction::Left, 940.8, 640.),
        ("a", Direction::Left, 940.8, 640.),
        ("right", Direction::Right, 979.2, 640.),
        ("d", Direction::Right, 979.2, 640.),
        ("up", Direction::Up, 960., 620.8),
        ("w", Direction::Up, 960., 620.8),
        ("down", Direction::Down, 960., 659.2),
        ("s", Direction::Down, 960., 659.2),
    ] {
        let (mut cx, town) = focused_town();
        cx.simulate_key_down("town-scene", key);
        frame(&mut cx, 100);
        town.read(|town| {
            assert!((town.hero.x - x).abs() < 0.001);
            assert!((town.hero.y - y).abs() < 0.001);
            assert_eq!((town.hero.direction, town.hero.frame), (direction, 1));
        });
        cx.simulate_key_up("town-scene", key);
        assert!(!cx.wants_animation_frame());
    }
}

#[test]
fn os_repeats_do_not_override_opposite_key_cancellation() {
    let (mut cx, town) = focused_town();
    cx.simulate_key_down("town-scene", "left");
    cx.simulate_key_down("town-scene", "right");
    let before = town.read(|town| town.hero);
    assert!(!cx.wants_animation_frame());
    for _ in 0..12 {
        key_repeat(&mut cx, "left");
        key_repeat(&mut cx, "right");
    }
    town.read(|town| assert_eq!(town.hero, before));
    assert!(!cx.wants_animation_frame());
    cx.simulate_key_up("town-scene", "right");
    frame(&mut cx, 100);
    town.read(|town| assert!((town.hero.x - 940.8).abs() < 0.001));
    cx.simulate_key_up("town-scene", "left");
    key_repeat(&mut cx, "left");
    assert!(!cx.wants_animation_frame());
}

#[test]
fn aliases_stay_held_independently_and_releasing_an_older_key_keeps_the_request() {
    let (mut cx, town) = focused_town();
    cx.simulate_key_down("town-scene", "a");
    let request = town.read(|town| town.animation_frame);
    cx.simulate_key_down("town-scene", "left");
    assert!(town.read(|town| town.animation_frame == request));
    cx.simulate_key_up("town-scene", "a");
    assert!(town.read(|town| town.animation_frame == request));
    frame(&mut cx, 50);
    town.read(|town| assert!((town.hero.x - 950.4).abs() < 0.001));
    cx.simulate_key_up("town-scene", "left");
    assert!(!cx.wants_animation_frame());
}

#[test]
fn shift_walks_shortcuts_pass_through_and_changed_modifiers_release_the_key() {
    let (mut cx, town) = focused_town();
    for key in ["ctrl-w", "alt-a", "cmd-s", "ctrl-left", "enter", "escape"] {
        cx.simulate_key_down("town-scene", key);
        assert!(!cx.wants_animation_frame());
        town.read(|town| assert_eq!(town.hero, Hero::default()));
    }
    cx.simulate_key_down("town-scene", "shift-up");
    frame(&mut cx, 100);
    town.read(|town| assert!((town.hero.y - 620.8).abs() < 0.001));
    cx.simulate_key_up("town-scene", "up");
    assert!(!cx.wants_animation_frame());
    let consumed: Vec<_> = cx
        .interactivity("town-scene")
        .consumes_keys
        .iter()
        .map(|key| key.as_ref())
        .collect();
    assert_eq!(consumed, WALK_KEYS);
}

#[test]
fn adding_a_shortcut_modifier_cancels_walking_without_resuming_on_release() {
    let (mut cx, town) = focused_town();
    cx.simulate_key_down("town-scene", "a");
    frame(&mut cx, 50);
    cx.simulate_modifiers_changed(
        "town-scene",
        ModifiersChangedEvent {
            modifiers: Modifiers {
                control: true,
                ..Modifiers::default()
            },
            capslock: Default::default(),
        },
    );
    assert!(!cx.wants_animation_frame());
    let stopped = town.read(|town| town.hero);
    cx.simulate_key_up("town-scene", "ctrl-a");
    cx.simulate_modifiers_changed(
        "town-scene",
        ModifiersChangedEvent {
            modifiers: Modifiers::default(),
            capslock: Default::default(),
        },
    );
    key_repeat(&mut cx, "a");
    assert!(!cx.wants_animation_frame());
    town.read(|town| assert_eq!(town.hero, stopped));
}

#[test]
fn unrelated_events_and_cancelled_late_frames_do_not_move_a_stopped_hero() {
    let (mut cx, town) = focused_town();
    cx.simulate_key_down("town-scene", "left");
    frame(&mut cx, 50);
    cx.simulate_key_up("town-scene", "left");
    let stopped = town.read(|town| town.hero);
    cx.run_until_parked();
    cx.simulate_resize(1100., 680.);
    cx.simulate_theme(true);
    cx.tick(vec![]);
    cx.simulate_event(view::wire::Event::AnimationFrame {
        elapsed_micros: 1_000_000,
        requests_through: u64::MAX,
        at_micros: cx.input_clock().as_micros() as u64,
    });
    assert!(!cx.wants_animation_frame());
    town.read(|town| assert_eq!(town.hero, stopped));
}

#[test]
fn blocked_movement_stops_requesting_frames_and_turning_away_restarts_it() {
    let (mut cx, town) = focused_town();
    cx.update(&town, |town, _, cx| {
        town.hero.x = movement::LEFT + 3.;
        town.hero.frame = 2;
        cx.notify();
    });
    cx.tick(vec![]);
    cx.simulate_key_down("town-scene", "left");
    frame(&mut cx, 100);
    town.read(|town| assert_eq!((town.hero.x, town.hero.frame), (movement::LEFT, 2)));
    assert!(!cx.wants_animation_frame());
    key_repeat(&mut cx, "left");
    assert!(!cx.wants_animation_frame());
    cx.simulate_key_up("town-scene", "left");
    cx.simulate_key_down("town-scene", "right");
    assert!(cx.wants_animation_frame());
    frame(&mut cx, 100);
    town.read(|town| assert!((town.hero.x - (movement::LEFT + 19.2)).abs() < 0.001));
}

#[test]
fn synthesized_keyups_stop_all_held_keys_before_a_late_frame() {
    let (mut cx, town) = focused_town();
    cx.simulate_key_down("town-scene", "left");
    cx.simulate_key_down("town-scene", "up");
    frame(&mut cx, 50);
    cx.simulate_key_up("town-scene", "left");
    cx.simulate_key_up("town-scene", "up");
    let stopped = town.read(|town| town.hero);
    cx.simulate_event(view::wire::Event::AnimationFrame {
        elapsed_micros: 5_000_000,
        requests_through: u64::MAX,
        at_micros: cx.input_clock().as_micros() as u64,
    });
    assert!(!cx.wants_animation_frame());
    town.read(|town| assert_eq!(town.hero, stopped));
}

#[test]
fn mobile_cancels_walking_and_preserves_the_hero_for_desktop() {
    let (mut cx, town) = focused_town();
    cx.simulate_key_down("town-scene", "left");
    frame(&mut cx, 50);
    let before = town.read(|town| town.hero);
    cx.simulate_touch(true);
    for (width, height) in [(390., 844.), (1100., 680.)] {
        cx.simulate_resize(width, height);
        assert!(cx.has_text("Desktop only · 데스크톱 전용"));
        for id in [
            "town-scene",
            "town-world",
            "town-hero",
            "town-pad",
            "walk-up",
        ] {
            assert!(cx.find(id).is_none(), "mobile must not expose {id}");
        }
        town.read(|town| assert_eq!(town.hero, before));
        assert!(!cx.wants_animation_frame());
    }
    cx.simulate_event(view::wire::Event::AnimationFrame {
        elapsed_micros: 5_000_000,
        requests_through: u64::MAX,
        at_micros: cx.input_clock().as_micros() as u64,
    });
    cx.simulate_touch(false);
    cx.simulate_focus("town-scene");
    key_repeat(&mut cx, "left");
    assert!(!cx.wants_animation_frame());
    town.read(|town| assert_eq!(town.hero, before));
    cx.simulate_key_down("town-scene", "right");
    frame(&mut cx, 50);
    town.read(|town| assert!((town.hero.x - 960.).abs() < 0.001));
}

#[test]
fn restore_preserves_the_hero_but_not_held_keys_or_pending_frames() {
    let (mut cx, town) = focused_town();
    cx.simulate_key_down("town-scene", "a");
    frame(&mut cx, 50);
    let before = town.read(|town| town.hero);
    let saved = cx.snapshot().unwrap();
    let restored = cx.restore::<Town>(&saved).unwrap();
    restored.read(|town| {
        assert_eq!(town.hero, before);
        assert_eq!(town.walking.direction(), None);
        assert!(town.animation_frame.is_none());
    });
    assert!(!cx.wants_animation_frame());
    assert!(cx.find("town-hero").is_some());
    cx.simulate_focus("town-scene");
    key_repeat(&mut cx, "a");
    assert!(!cx.wants_animation_frame());
    cx.simulate_key_down("town-scene", "d");
    frame(&mut cx, 50);
    restored.read(|town| assert!((town.hero.x - 960.).abs() < 0.001));
}

#[test]
fn release_and_repress_ignore_an_old_frame_without_consuming_the_new_request() {
    let (mut cx, town) = focused_town();
    cx.simulate_key_down("town-scene", "left");
    let old_request = cx.last_frame().animation_frame.unwrap();
    cx.simulate_key_up("town-scene", "left");
    cx.simulate_key_down("town-scene", "right");
    let new_request = cx.last_frame().animation_frame;
    let before = town.read(|town| town.hero);
    cx.simulate_event(view::wire::Event::AnimationFrame {
        elapsed_micros: 5_000_000,
        requests_through: old_request,
        at_micros: cx.input_clock().as_micros() as u64,
    });
    assert_eq!(cx.last_frame().animation_frame, new_request);
    town.read(|town| assert_eq!(town.hero, before));
    frame(&mut cx, 16);
    town.read(|town| assert!((town.hero.x - 963.072).abs() < 0.001));
}

#[test]
fn changing_direction_cancels_the_old_frame_generation() {
    let (mut cx, town) = focused_town();
    cx.simulate_key_down("town-scene", "left");
    let old_request = cx.last_frame().animation_frame.unwrap();
    cx.simulate_key_down("town-scene", "up");
    cx.simulate_event(view::wire::Event::AnimationFrame {
        elapsed_micros: 5_000_000,
        requests_through: old_request,
        at_micros: cx.input_clock().as_micros() as u64,
    });
    town.read(|town| assert_eq!((town.hero.x, town.hero.y), (960., 640.)));
    frame(&mut cx, 16);
    town.read(|town| {
        let component = 3.072 / 2_f32.sqrt();
        assert!((town.hero.x - (960. - component)).abs() < 0.001);
        assert!((town.hero.y - (640. - component)).abs() < 0.001);
    });
}

#[test]
fn every_direction_and_phase_selects_its_own_embedded_image() {
    let mut cx = TestAppContext::new();
    let town = cx.open::<Town>();
    let mut hashes = std::collections::HashSet::new();
    for direction in [
        Direction::Down,
        Direction::Left,
        Direction::Right,
        Direction::Up,
    ] {
        for frame in 0..4 {
            cx.update(&town, |town, _, cx| {
                town.hero.direction = direction;
                town.hero.frame = frame;
                cx.notify();
            });
            cx.tick(vec![]);
            match cx.node("town-hero") {
                view::wire::Node::Image { hash, .. } => assert!(hashes.insert(*hash)),
                other => panic!("hero should be an image, got {other:?}"),
            }
        }
    }
    assert_eq!(hashes.len(), 16);
}

#[test]
fn resizing_across_world_dimensions_keeps_the_hero_state() {
    let mut cx = TestAppContext::new();
    let town = cx.open::<Town>();
    let hero = town.read(|town| town.hero);
    for (width, height) in [(390., 844.), (1920., 1280.), (2100., 1500.), (1100., 680.)] {
        cx.simulate_resize(width, height);
        town.read(|town| assert_eq!(town.hero, hero));
        let expected_x = -camera_axis(width, WORLD_WIDTH, hero.x);
        let expected_y = -camera_axis(height, WORLD_HEIGHT, hero.y);
        let style = cx.style("town-world");
        assert_eq!(style.inset.left, Some(px(expected_x).into()));
        assert_eq!(style.inset.top, Some(px(expected_y).into()));
        let ground = cx.style("town-ground");
        assert_eq!(ground.size.width, Some(px(WORLD_WIDTH).into()));
        assert_eq!(ground.size.height, Some(px(WORLD_HEIGHT).into()));
    }
}

fn screen_state(state: &str) -> TestAppContext {
    let mut cx = TestAppContext::new();
    let town = cx.open::<Town>();
    cx.update(&town, |town, _, cx| {
        match state {
            "empty" => {}
            "left-stride" => {
                town.hero.x -= movement::STEP;
                town.hero.direction = Direction::Left;
                town.hero.frame = 1;
            }
            "right-stride" => {
                town.hero.x += movement::STEP;
                town.hero.direction = Direction::Right;
                town.hero.frame = 1;
            }
            "top-left" => {
                town.hero.x = movement::LEFT;
                town.hero.y = movement::TOP;
            }
            "bottom-right" => {
                town.hero.x = movement::RIGHT;
                town.hero.y = movement::BOTTOM;
            }
            other => panic!("unknown town screen {other}"),
        }
        cx.notify();
    });
    cx.tick(vec![]);
    cx
}

const SCREENS: &[Screen] = &[
    Screen {
        name: "desktop-empty",
        state: "empty",
        width: 1100,
        height: 680,
        touch: false,
    },
    Screen {
        name: "phone-desktop-only",
        state: "empty",
        width: 390,
        height: 844,
        touch: true,
    },
    Screen {
        name: "desktop-left-stride",
        state: "left-stride",
        width: 1100,
        height: 680,
        touch: false,
    },
    Screen {
        name: "desktop-bottom-right",
        state: "bottom-right",
        width: 1100,
        height: 680,
        touch: false,
    },
    Screen {
        name: "desktop-world-centred",
        state: "empty",
        width: 2100,
        height: 1500,
        touch: false,
    },
];

fn image_complete_frame(cx: &mut TestAppContext, blocked: bool) -> view::wire::Frame {
    cx.simulate_resync();
    let frame = cx.whole_frame();
    let mut needed = std::collections::HashSet::new();
    let mut supplied = std::collections::HashSet::new();
    let mut count = 0;
    fn collect(
        node: &view::wire::Node,
        needed: &mut std::collections::HashSet<u64>,
        supplied: &mut std::collections::HashSet<u64>,
        count: &mut usize,
    ) {
        if let view::wire::Node::Image { hash, data, .. } = node {
            *count += 1;
            needed.insert(*hash);
            if data.is_some() {
                supplied.insert(*hash);
            }
        }
        for child in node.children() {
            collect(child, needed, supplied, count);
        }
    }
    collect(
        frame.root.as_ref().unwrap(),
        &mut needed,
        &mut supplied,
        &mut count,
    );
    let expected = if blocked { 0 } else { 2 };
    assert_eq!(count, expected);
    assert_eq!(needed.len(), expected);
    assert_eq!(
        needed, supplied,
        "a cold renderer needs pixels for every hash"
    );
    frame
}

#[test]
fn export_town_screens_with_all_image_payloads() {
    let out = screens("TOWN_SCREEN_EXPORT", "town-screens");
    let mut manifest = Vec::new();
    for screen in SCREENS {
        for dark in [false, true] {
            let mut cx = screen_state(screen.state);
            cx.simulate_touch(screen.touch);
            cx.simulate_resize(screen.width as f32, screen.height as f32);
            cx.simulate_theme(dark);
            let frame = image_complete_frame(&mut cx, screen.touch);
            let theme = if dark { "dark" } else { "light" };
            let name = format!("{}-{theme}", screen.name);
            if let Some(out) = &out {
                std::fs::write(
                    out.join(format!("{name}.json")),
                    serde_json::to_vec(&frame).unwrap(),
                )
                .unwrap();
            }
            manifest.push(serde_json::json!({
                "name": name, "theme": theme, "width": screen.width,
                "height": screen.height, "touch": screen.touch,
            }));
        }
    }
    if let Some(out) = &out {
        std::fs::write(
            out.join("manifest.json"),
            serde_json::to_vec_pretty(&manifest).unwrap(),
        )
        .unwrap();
    }
}

#[test]
fn diagonal_press_release_and_all_four_keys_keep_normalized_movement() {
    let (mut cx, town) = focused_town();
    cx.simulate_key_down("town-scene", "up");
    cx.simulate_key_down("town-scene", "right");
    frame(&mut cx, 100);
    let diagonal = town.read(|town| town.hero);
    let component = 19.2 / 2_f32.sqrt();
    assert!((diagonal.x - (960. + component)).abs() < 0.001);
    assert!((diagonal.y - (640. - component)).abs() < 0.001);
    assert_eq!(diagonal.direction, Direction::Right);
    cx.simulate_key_up("town-scene", "right");
    frame(&mut cx, 100);
    town.read(|town| {
        assert_eq!(town.hero.x, diagonal.x);
        assert!((town.hero.y - (diagonal.y - 19.2)).abs() < 0.001);
        assert_eq!(town.hero.direction, Direction::Up);
    });
    cx.simulate_key_down("town-scene", "down");
    cx.simulate_key_down("town-scene", "left");
    let pending = cx.last_frame().animation_frame.unwrap();
    cx.simulate_key_down("town-scene", "right");
    assert!(!cx.wants_animation_frame());
    let stopped = town.read(|town| town.hero);
    cx.simulate_event(view::wire::Event::AnimationFrame {
        elapsed_micros: 1_000_000,
        requests_through: pending,
        at_micros: cx.input_clock().as_micros() as u64,
    });
    town.read(|town| assert_eq!(town.hero, stopped));
    cx.simulate_key_up("town-scene", "left");
    assert!(cx.wants_animation_frame());
    frame(&mut cx, 100);
    town.read(|town| {
        assert!((town.hero.x - (stopped.x + 19.2)).abs() < 0.001);
        assert_eq!(town.hero.y, stopped.y);
    });
    for key in ["right", "up", "down"] {
        cx.simulate_key_up("town-scene", key);
    }
    assert!(!cx.wants_animation_frame());
}

#[test]
fn changing_vector_with_the_same_facing_replaces_the_pending_frame() {
    let (mut cx, town) = focused_town();
    cx.simulate_key_down("town-scene", "up");
    cx.simulate_key_down("town-scene", "right");
    let old_request = cx.last_frame().animation_frame.unwrap();
    town.read(|town| assert_eq!(town.hero.direction, Direction::Right));
    cx.simulate_key_up("town-scene", "up");
    let new_request = cx.last_frame().animation_frame.unwrap();
    assert_ne!(new_request, old_request);
    cx.simulate_event(view::wire::Event::AnimationFrame {
        elapsed_micros: 5_000_000,
        requests_through: old_request,
        at_micros: cx.input_clock().as_micros() as u64,
    });
    town.read(|town| assert_eq!((town.hero.x, town.hero.y), (960., 640.)));
    frame(&mut cx, 16);
    town.read(|town| {
        assert!((town.hero.x - 963.072).abs() < 0.001);
        assert_eq!(town.hero.y, 640.);
    });
}

#[test]
fn diagonal_slides_along_an_edge_and_stops_requesting_at_the_corner() {
    let (mut cx, town) = focused_town();
    cx.update(&town, |town, _, cx| {
        town.hero.x = movement::RIGHT;
        town.hero.y = movement::TOP + 3.;
        cx.notify();
    });
    cx.tick(vec![]);
    cx.simulate_key_down("town-scene", "right");
    assert!(!cx.wants_animation_frame());
    cx.simulate_key_down("town-scene", "up");
    assert!(cx.wants_animation_frame());
    frame(&mut cx, 100);
    town.read(|town| assert_eq!((town.hero.x, town.hero.y), (movement::RIGHT, movement::TOP)));
    assert!(!cx.wants_animation_frame());
}

// Explicit host timestamps let several input changes happen between display frames.
// These tests exercise the real SDK dispatch and Town listeners, not just the model.
fn press_at(cx: &mut TestAppContext, key: &'static str, at_micros: u64, repeated: bool) {
    cx.set_input_clock(Duration::from_micros(at_micros));
    let event = KeyDownEvent {
        keystroke: Keystroke::parse(key).unwrap(),
        is_held: repeated,
        prefer_character_input: false,
    };
    cx.simulate_event(view::wire::Event::KeyDown {
        handler: cx.interactivity("town-scene").on_key_down.unwrap(),
        phase: view::wire::DispatchPhase::Bubble,
        event: view::wire::interactivity::KeyDown {
            at_micros,
            ..(&event).into()
        },
    });
}

fn release_at(cx: &mut TestAppContext, key: &str, at_micros: u64) {
    cx.set_input_clock(Duration::from_micros(at_micros));
    cx.simulate_key_up("town-scene", key);
}

fn frame_at(cx: &mut TestAppContext, at_micros: u64) {
    cx.set_input_clock(Duration::from_micros(at_micros));
    cx.simulate_event(view::wire::Event::AnimationFrame {
        // Town must use the common timestamp, not this request-scoped delta.
        elapsed_micros: 7_000_000,
        requests_through: cx.last_frame().animation_frame.unwrap(),
        at_micros,
    });
}

#[test]
fn five_millisecond_tap_moves_on_release_without_leaving_a_frame() {
    let (mut cx, town) = focused_town();
    press_at(&mut cx, "d", 1_000_000, false);
    let request = cx.last_frame().animation_frame.unwrap();
    release_at(&mut cx, "d", 1_005_000);
    town.read(|town| assert!((town.hero.x - 960.96).abs() < 0.001));
    assert!(!cx.wants_animation_frame());
    let stopped = town.read(|town| town.hero);
    cx.simulate_event(view::wire::Event::AnimationFrame {
        elapsed_micros: 5_000_000,
        requests_through: request,
        at_micros: 6_000_000,
    });
    town.read(|town| assert_eq!(town.hero, stopped));
    assert!(!cx.wants_animation_frame());
}

#[test]
fn all_subframe_direction_intervals_are_preserved_before_first_draw() {
    let (mut cx, town) = focused_town();
    press_at(&mut cx, "d", 1_000_000, false);
    press_at(&mut cx, "w", 1_010_000, false);
    release_at(&mut cx, "d", 1_020_000);
    release_at(&mut cx, "w", 1_030_000);
    let component = 1.92 / 2_f64.sqrt();
    town.read(|town| {
        assert!((f64::from(town.hero.x) - (960. + 1.92 + component)).abs() < 0.001);
        assert!((f64::from(town.hero.y) - (640. - 1.92 - component)).abs() < 0.001);
        assert_eq!(town.walking.vector(), (0, 0));
    });
    assert!(!cx.wants_animation_frame());
}

#[test]
fn display_repeat_and_release_share_one_clock_without_double_counting() {
    let (mut cx, town) = focused_town();
    press_at(&mut cx, "right", 1_000_000, false);
    frame_at(&mut cx, 1_010_000);
    let pending = cx.last_frame().animation_frame;
    press_at(&mut cx, "right", 1_012_000, true);
    assert_eq!(cx.last_frame().animation_frame, pending);
    frame_at(&mut cx, 1_016_000);
    release_at(&mut cx, "right", 1_020_000);
    town.read(|town| assert!((town.hero.x - 963.84).abs() < 0.001));
    assert!(!cx.wants_animation_frame());
}

#[test]
fn alias_release_settles_time_but_keeps_the_other_key_and_frame() {
    let (mut cx, town) = focused_town();
    press_at(&mut cx, "a", 1_000_000, false);
    let pending = cx.last_frame().animation_frame;
    press_at(&mut cx, "left", 1_005_000, false);
    release_at(&mut cx, "a", 1_010_000);
    assert_eq!(cx.last_frame().animation_frame, pending);
    frame_at(&mut cx, 1_016_000);
    release_at(&mut cx, "left", 1_020_000);
    town.read(|town| assert!((town.hero.x - 956.16).abs() < 0.001));
    assert!(!cx.wants_animation_frame());
}

#[test]
fn same_timestamp_synthetic_releases_settle_the_diagonal_only_once() {
    let (mut cx, town) = focused_town();
    press_at(&mut cx, "d", 1_000_000, false);
    press_at(&mut cx, "w", 1_000_000, false);
    frame_at(&mut cx, 1_010_000);
    // The host sends one release per held key, with the same focus-loss instant.
    release_at(&mut cx, "d", 1_015_000);
    release_at(&mut cx, "w", 1_015_000);
    let component = 2.88 / 2_f64.sqrt();
    town.read(|town| {
        assert!((f64::from(town.hero.x) - (960. + component)).abs() < 0.001);
        assert!((f64::from(town.hero.y) - (640. - component)).abs() < 0.001);
    });
    assert!(!cx.wants_animation_frame());
    let stopped = town.read(|town| town.hero);
    cx.simulate_event(view::wire::Event::AnimationFrame {
        elapsed_micros: 5_000_000,
        requests_through: u64::MAX,
        at_micros: 6_000_000,
    });
    town.read(|town| assert_eq!(town.hero, stopped));
}

#[test]
fn repress_after_a_long_idle_counts_only_the_new_hold_and_ignores_old_frames() {
    let (mut cx, town) = focused_town();
    press_at(&mut cx, "d", 1_000_000, false);
    let old = cx.last_frame().animation_frame.unwrap();
    release_at(&mut cx, "d", 1_005_000);
    press_at(&mut cx, "d", 9_000_000, false);
    let new = cx.last_frame().animation_frame;
    cx.simulate_event(view::wire::Event::AnimationFrame {
        elapsed_micros: 9_000_000,
        requests_through: old,
        at_micros: 1_016_000,
    });
    assert_eq!(cx.last_frame().animation_frame, new);
    frame_at(&mut cx, 9_005_000);
    release_at(&mut cx, "d", 9_010_000);
    town.read(|town| assert!((town.hero.x - 962.88).abs() < 0.001));
    assert!(!cx.wants_animation_frame());
}

#[test]
fn shortcut_modifier_settles_its_last_interval_and_never_resumes_old_input() {
    let (mut cx, town) = focused_town();
    press_at(&mut cx, "d", 1_000_000, false);
    cx.set_input_clock(Duration::from_micros(1_005_000));
    cx.simulate_modifiers_changed(
        "town-scene",
        ModifiersChangedEvent {
            modifiers: Modifiers {
                control: true,
                ..Modifiers::default()
            },
            capslock: Default::default(),
        },
    );
    town.read(|town| assert!((town.hero.x - 960.96).abs() < 0.001));
    assert!(!cx.wants_animation_frame());
    release_at(&mut cx, "ctrl-d", 1_010_000);
    cx.set_input_clock(Duration::from_micros(1_020_000));
    cx.simulate_modifiers_changed(
        "town-scene",
        ModifiersChangedEvent {
            modifiers: Modifiers::default(),
            capslock: Default::default(),
        },
    );
    press_at(&mut cx, "d", 1_025_000, true);
    town.read(|town| assert!((town.hero.x - 960.96).abs() < 0.001));
    assert!(!cx.wants_animation_frame());
    press_at(&mut cx, "d", 1_030_000, false);
    release_at(&mut cx, "d", 1_035_000);
    town.read(|town| assert!((town.hero.x - 961.92).abs() < 0.001));
}

#[test]
fn one_tick_can_hold_a_complete_tap_and_direction_change_without_a_draw() {
    let (mut cx, town) = focused_town();
    let handlers = cx.interactivity("town-scene").clone();
    let down = |key: &'static str, at_micros| {
        let event = KeyDownEvent {
            keystroke: Keystroke::parse(key).unwrap(),
            is_held: false,
            prefer_character_input: false,
        };
        view::wire::Event::KeyDown {
            handler: handlers.on_key_down.unwrap(),
            phase: view::wire::DispatchPhase::Bubble,
            event: view::wire::interactivity::KeyDown {
                at_micros,
                ..(&event).into()
            },
        }
    };
    let up = |key: &'static str, at_micros| {
        let event = KeyUpEvent {
            keystroke: Keystroke::parse(key).unwrap(),
        };
        view::wire::Event::KeyUp {
            handler: handlers.on_key_up.unwrap(),
            phase: view::wire::DispatchPhase::Bubble,
            event: view::wire::interactivity::KeyUp {
                at_micros,
                ..(&event).into()
            },
        }
    };
    cx.tick(vec![
        down("d", 1_000_000),
        down("w", 1_010_000),
        up("d", 1_020_000),
        up("w", 1_030_000),
    ]);
    let component = 1.92 / 2_f64.sqrt();
    town.read(|town| {
        assert!((f64::from(town.hero.x) - (960. + 1.92 + component)).abs() < 0.001);
        assert!((f64::from(town.hero.y) - (640. - 1.92 - component)).abs() < 0.001);
        assert_eq!(town.walking.vector(), (0, 0));
    });
    assert!(!cx.wants_animation_frame());
}
