use super::*;
use view::testing::{Screen, TestAppContext, screens};

#[test]
fn focused_arrows_and_wasd_each_move_and_choose_one_frame() {
    let mut cx = TestAppContext::new();
    let town = cx.open::<Town>();
    cx.simulate_focus("town-scene");
    for (key, direction, x, y, frame) in [
        ("left", Direction::Left, 944., 640., 1),
        ("w", Direction::Up, 944., 624., 2),
        ("right", Direction::Right, 960., 624., 3),
        ("s", Direction::Down, 960., 640., 0),
        ("a", Direction::Left, 944., 640., 1),
        ("up", Direction::Up, 944., 624., 2),
        ("d", Direction::Right, 960., 624., 3),
        ("down", Direction::Down, 960., 640., 0),
    ] {
        cx.simulate_key_down("town-scene", key);
        town.read(|town| {
            assert_eq!(
                town.hero,
                Hero {
                    x,
                    y,
                    direction,
                    frame
                }
            )
        });
    }
}

#[test]
fn shift_walks_while_shortcuts_and_unrelated_keys_leave_the_hero_alone() {
    let mut cx = TestAppContext::new();
    let town = cx.open::<Town>();
    cx.simulate_focus("town-scene");
    for key in [
        "ctrl-w",
        "alt-a",
        "cmd-s",
        "ctrl-left",
        "alt-up",
        "cmd-right",
        "enter",
        "escape",
    ] {
        cx.simulate_key_down("town-scene", key);
        town.read(|town| assert_eq!(town.hero, Hero::default()));
    }
    cx.simulate_key_down("town-scene", "shift-up");
    cx.simulate_key_down("town-scene", "shift-d");
    town.read(|town| {
        assert_eq!((town.hero.x, town.hero.y, town.hero.frame), (976., 624., 2));
    });
    let consumed: Vec<_> = cx
        .interactivity("town-scene")
        .consumes_keys
        .iter()
        .map(|key| key.as_ref())
        .collect();
    assert_eq!(consumed, WALK_KEYS);
}

#[test]
fn unrelated_events_do_not_keep_walking() {
    let mut cx = TestAppContext::new();
    let town = cx.open::<Town>();
    cx.simulate_focus("town-scene");
    cx.simulate_key_down("town-scene", "left");
    let stopped = town.read(|town| town.hero);
    cx.run_until_parked();
    cx.simulate_resize(1100., 680.);
    cx.simulate_theme(true);
    cx.tick(vec![]);
    town.read(|town| assert_eq!(town.hero, stopped));
}

#[test]
fn repeated_key_events_are_individual_steps_and_blocked_events_do_not_cycle() {
    let mut cx = TestAppContext::new();
    let town = cx.open::<Town>();
    cx.simulate_focus("town-scene");
    cx.update(&town, |town, _, cx| {
        town.hero.x = movement::LEFT + movement::STEP;
        town.hero.frame = 2;
        cx.notify();
    });
    cx.tick(vec![]);
    cx.simulate_key_down("town-scene", "left");
    town.read(|town| assert_eq!((town.hero.x, town.hero.frame), (movement::LEFT, 3)));
    cx.simulate_key_down("town-scene", "left");
    cx.simulate_key_down("town-scene", "left");
    town.read(|town| assert_eq!((town.hero.x, town.hero.frame), (movement::LEFT, 3)));
    cx.simulate_key_down("town-scene", "right");
    town.read(|town| {
        assert_eq!(
            (town.hero.x, town.hero.frame),
            (movement::LEFT + movement::STEP, 0)
        )
    });
}

#[test]
fn mobile_blocks_the_scene_and_preserves_walk_state_for_desktop() {
    let mut cx = TestAppContext::new();
    let town = cx.open::<Town>();
    cx.simulate_focus("town-scene");
    cx.simulate_key_down("town-scene", "left");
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
    }
    let saved = cx.snapshot().unwrap();
    let restored = cx.restore::<Town>(&saved).unwrap();
    assert!(cx.find("town-scene").is_none());
    restored.read(|town| assert_eq!(town.hero, before));
    cx.simulate_touch(false);
    cx.simulate_focus("town-scene");
    cx.simulate_key_down("town-scene", "right");
    restored.read(|town| assert_eq!((town.hero.x, town.hero.y), (960., 640.)));
}

#[test]
fn restore_preserves_position_facing_and_frame_and_reload_embeds_the_art() {
    let mut cx = TestAppContext::new();
    let town = cx.open::<Town>();
    cx.simulate_focus("town-scene");
    cx.simulate_key_down("town-scene", "a");
    cx.simulate_key_down("town-scene", "w");
    let before = town.read(|town| town.hero);
    let saved = cx.snapshot().unwrap();
    let restored = cx.restore::<Town>(&saved).unwrap();
    restored.read(|town| assert_eq!(town.hero, before));
    assert!(cx.find("town-hero").is_some());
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
                town.hero.step(Direction::Left);
            }
            "right-stride" => {
                town.hero.step(Direction::Right);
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
