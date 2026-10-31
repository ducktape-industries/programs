use super::*;
use std::{cell::Cell, rc::Rc, time::Duration};
use view::testing::{FakeHost, TestAppContext};
fn session(account: u64) -> Session {
    Session {
        connected: true,
        chain_id: "test#pond".into(),
        signer: format!("key-{account}"),
        account: Some(account),
        endpoint: "test".into(),
    }
}
fn player(account: u64) -> town::Player {
    model::transition(account, None, 0, model::Event::Joined)
        .unwrap()
        .unwrap()
        .player
}
fn reset(players: Vec<town::Player>, tick: u64, at: u64) -> SessionItem {
    SessionItem::Reset {
        tick,
        state: players
            .into_iter()
            .map(|p| SessionEntry {
                key: town::player_key(p.account),
                value: town::encode_player(p).unwrap(),
            })
            .collect(),
        at_micros: at,
    }
}
fn prepare_host(host: &FakeHost) {
    let next = Rc::new(Cell::new(0));
    host.handle::<SessionSendInput>(move |_| {
        let seq = next.get();
        next.set(seq + 1);
        Ok(Queued {
            key: vec![7; 32],
            seq,
        })
    });
}
fn joined() -> (TestAppContext, Entity<Town>) {
    let mut cx = TestAppContext::new();
    prepare_host(&cx.host());
    let town = cx.open::<Town>();
    cx.host().stream::<HostSession>().send(session(98));
    cx.host().stream::<HostVisible>().send(true);
    cx.run_until_parked();
    cx.host()
        .stream::<SessionWatch>()
        .send(reset(vec![player(98)], 0, 0));
    cx.run_until_parked();
    cx.simulate_focus("town-scene");
    (cx, town)
}
fn at(cx: &mut TestAppContext, micros: u64) {
    cx.set_input_clock(Duration::from_micros(micros));
}
fn frame(cx: &mut TestAppContext, micros: u64) {
    at(cx, micros);
    cx.simulate_animation_frame(Duration::from_micros(16_667));
}
fn pose(town: &Entity<Town>) -> Pose {
    town.read(|t| t.runtime.poses.iter().find(|(a, _)| *a == 98).unwrap().1)
}
#[test]
fn waits_for_verified_reset_and_never_sends_initial_position() {
    let mut cx = TestAppContext::new();
    prepare_host(&cx.host());
    let town = cx.open::<Town>();
    cx.host().stream::<HostSession>().send(session(98));
    cx.host().stream::<HostVisible>().send(true);
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<SessionWatch>(),
        vec![town::ROOM.to_string()]
    );
    assert!(cx.find("town-hero").is_none());
    assert!(!cx.wants_animation_frame());
    assert!(cx.host().requests::<SessionSendInput>().is_empty());
    cx.host()
        .stream::<SessionWatch>()
        .send(reset(vec![player(98)], 0, 0));
    cx.run_until_parked();
    assert!(cx.find("town-hero").is_some());
    assert_eq!(pose(&town).position, Position::SPAWN);
}
#[test]
fn short_tap_uses_event_timestamps_without_display_frame() {
    let (mut cx, town) = joined();
    at(&mut cx, 1_000_000);
    cx.simulate_key_down("town-scene", "d");
    at(&mut cx, 1_005_000);
    cx.simulate_key_up("town-scene", "d");
    assert_eq!(
        pose(&town).position.x,
        Position::SPAWN.x + 5 * model::AXIAL_PER_TICK
    );
    assert!(!pose(&town).moving);
    let sent = cx.host().requests::<SessionSendInput>();
    assert_eq!(sent.len(), 2);
    assert_eq!(town::decode_intent(&sent[1].body), Ok(town::Intent::STOP));
    // Pending STOP does not create an animation/timer loop.
    assert!(!cx.wants_animation_frame());
}
#[test]
fn continuous_integer_motion_draws_peers_but_only_local_drives_camera() {
    let (mut cx, town) = joined();
    let mut peer = player(24);
    peer.anchor.x = model::RIGHT;
    cx.host()
        .stream::<SessionWatch>()
        .send(reset(vec![player(98), peer], 0, 0));
    cx.run_until_parked();
    assert!(cx.find("town-peer-24").is_some());
    assert!(cx.has_text("#24"));
    assert!(cx.has_text("You · #98"));
    let before = cx.style("town-world").inset.left;
    at(&mut cx, 0);
    cx.simulate_key_down("town-scene", "right");
    frame(&mut cx, 100_000);
    assert_eq!(
        pose(&town).position.x,
        Position::SPAWN.x + 100 * model::AXIAL_PER_TICK
    );
    assert_ne!(cx.style("town-world").inset.left, before);
}
#[test]
fn aliases_and_repeat_do_not_send_duplicate_vectors() {
    let (mut cx, _) = joined();
    cx.simulate_key_down("town-scene", "right");
    cx.simulate_key_down("town-scene", "d");
    cx.simulate_key_up("town-scene", "right");
    assert_eq!(cx.host().requests::<SessionSendInput>().len(), 1);
    cx.simulate_key_up("town-scene", "d");
    assert_eq!(cx.host().requests::<SessionSendInput>().len(), 2);
}
#[test]
fn reset_reasserts_stop_and_discards_old_prediction() {
    let (mut cx, town) = joined();
    cx.simulate_key_down("town-scene", "right");
    at(&mut cx, 5000);
    cx.simulate_key_up("town-scene", "right");
    let p = model::transition(
        98,
        Some(player(98)),
        0,
        model::Event::Sent(town::Intent {
            vector: town::Vector { x: 1, y: 0 },
            facing: Some(Facing::Right),
        }),
    )
    .unwrap()
    .unwrap()
    .player;
    cx.host()
        .stream::<SessionWatch>()
        .send(reset(vec![p], 1, 10_000));
    cx.run_until_parked();
    let sends = cx.host().requests::<SessionSendInput>();
    assert_eq!(sends.len(), 3);
    assert_eq!(
        town::decode_intent(&sends.last().unwrap().body),
        Ok(town::Intent::STOP)
    );
    assert!(!pose(&town).moving);
}
#[test]
fn reopening_cancels_frames_then_reset_restores_current_intent() {
    let (mut cx, _) = joined();
    cx.simulate_key_down("town-scene", "right");
    assert!(cx.wants_animation_frame());
    cx.host()
        .stream::<SessionWatch>()
        .send(SessionItem::Reopening);
    cx.run_until_parked();
    assert!(!cx.wants_animation_frame());
    at(&mut cx, 1000);
    cx.simulate_key_up("town-scene", "right");
    cx.host()
        .stream::<SessionWatch>()
        .send(reset(vec![player(98)], 0, 2000));
    cx.run_until_parked();
    assert_eq!(
        town::decode_intent(
            &cx.host()
                .requests::<SessionSendInput>()
                .last()
                .unwrap()
                .body
        ),
        Ok(town::Intent::STOP)
    );
}
#[test]
fn hidden_sends_zero_once_keeps_watch_and_cancels_frames() {
    let (mut cx, town) = joined();
    cx.simulate_key_down("town-scene", "right");
    frame(&mut cx, 5000);
    cx.simulate_key_up("town-scene", "right");
    let before = pose(&town);
    cx.host().stream::<HostVisible>().send(false);
    cx.run_until_parked();
    assert!(!cx.wants_animation_frame());
    assert_eq!(pose(&town), before);
    let count = cx.host().requests::<SessionSendInput>().len();
    assert_eq!(count, 3);
    cx.host().stream::<HostVisible>().send(false);
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<SessionSendInput>().len(), count);
    assert!(town.read(|t| t.runtime.watch.is_some()));
    cx.host().stream::<HostVisible>().send(true);
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<SessionWatch>().len(), 1);
}
#[test]
fn rejected_diagnostic_closes_watch_and_never_means_typed_reopen() {
    let (mut cx, town) = joined();
    cx.simulate_key_down("town-scene", "right");
    cx.host()
        .stream::<SessionWatch>()
        .send(SessionItem::Rejected {
            reason: "reopened".into(),
        });
    cx.run_until_parked();
    assert!(town.read(|t| t.runtime.failed && t.runtime.watch.is_none()));
    assert!(!cx.wants_animation_frame());
    assert!(cx.find("town-retry").is_some());
}
#[test]
fn send_failure_surfaces_loss_of_control_instead_of_private_only_walk() {
    let (mut cx, town) = joined();
    cx.host()
        .refuse::<SessionSendInput>("store_failed", "counter unavailable");
    cx.simulate_key_down("town-scene", "right");
    assert!(town.read(|t| t.runtime.failed));
    assert!(!cx.wants_animation_frame());
    assert!(town.read(|t| t.runtime.status.contains("Input not queued")));
}
#[test]
fn unresolved_stop_has_no_ui_timeout_or_pending_only_animation() {
    let (mut cx, town) = joined();
    cx.host().never::<SessionSendInput>();
    at(&mut cx, 1000);
    cx.simulate_key_down("town-scene", "right");
    at(&mut cx, 2000);
    cx.simulate_key_up("town-scene", "right");
    assert!(!cx.wants_animation_frame());
    assert!(!town.read(|t| t.runtime.failed));
    assert!(town.read(|t| t.runtime.watch.is_some()));
}
#[test]
fn changing_account_drops_old_controller_and_saved_state_contains_no_coordinates() {
    let (mut cx, town) = joined();
    cx.simulate_key_down("town-scene", "right");
    frame(&mut cx, 100_000);
    let saved = town.read(|t| serde_json::to_value(t).unwrap());
    assert_eq!(saved, serde_json::json!({}));
    cx.host().stream::<HostSession>().send(session(24));
    cx.run_until_parked();
    assert!(town.read(|t| t.runtime.poses.is_empty()));
    cx.host()
        .stream::<SessionWatch>()
        .send(reset(vec![player(24)], 0, 200_000));
    cx.run_until_parked();
    assert!(!town.read(|t| t.runtime.controller.as_ref().unwrap().activated()));
}
#[test]
fn mobile_is_explicitly_unsupported_and_drops_controller() {
    let (mut cx, town) = joined();
    cx.simulate_key_down("town-scene", "right");
    cx.simulate_touch(true);
    assert!(cx.has_text("Desktop only · 데스크톱 전용"));
    assert!(cx.find("town-scene").is_none());
    assert!(!cx.wants_animation_frame());
    assert!(town.read(|t| t.runtime.watch.is_none()));
}
#[test]
fn invalid_reset_never_draws_partial_peer_and_stops_control() {
    let (mut cx, town) = joined();
    let good = player(24);
    let mut item = reset(vec![good, player(21)], 0, 0);
    if let SessionItem::Reset { state, .. } = &mut item {
        state[1].value[0] = 255;
    }
    cx.host().stream::<SessionWatch>().send(item);
    cx.run_until_parked();
    assert!(town.read(|t| t.runtime.failed));
    assert!(cx.find("town-peer-24").is_none());
}
#[test]
fn world_camera_centres_on_large_viewports_and_never_follows_remote_only() {
    let (mut cx, _) = joined();
    cx.simulate_resize(2100., 1500.);
    assert_eq!(cx.style("town-world").inset.left, Some(px(90.).into()));
    assert_eq!(cx.style("town-world").inset.top, Some(px(110.).into()));
    let mut peer = player(24);
    peer.anchor.x = model::RIGHT;
    cx.host()
        .stream::<SessionWatch>()
        .send(reset(vec![peer], 0, 0));
    cx.run_until_parked();
    assert!(cx.find("town-hero").is_none());
    assert_eq!(cx.style("town-world").inset.left, Some(px(90.).into()));
}

// Actual view dispatch fixtures. The public reducer builds host-verified deltas;
// this is a consumer/lifetime test, not an independent engine or signature test.
use abi::session::{Call, Event as LogEvent, Input, Sent};
use view::methods::{SessionEvent as SE, SessionInput as SI};

struct Authority(BTreeMap<Vec<u8>, Vec<u8>>);
impl Authority {
    fn new(players: Vec<town::Player>) -> Self {
        Self(
            players
                .into_iter()
                .map(|p| (town::player_key(p.account), town::encode_player(p).unwrap()))
                .collect(),
        )
    }
    fn tick(&mut self, tick: u64, inputs: Vec<SI>, at_micros: u64) -> SessionItem {
        let mut writes = BTreeMap::new();
        for i in &inputs {
            let event = match &i.event {
                SE::Joined => LogEvent::Joined,
                SE::Left => LogEvent::Left,
                SE::Sent { seq, key, body } => LogEvent::Sent(Sent {
                    seq: *seq,
                    key: key.clone(),
                    body: body.clone(),
                    scheme: abi::Scheme::Ed25519,
                    proof: vec![],
                }),
            };
            let sequence_key = match &i.event {
                SE::Sent { key, .. } => Some(town::replay::key(i.account, key)),
                _ => None,
            };
            if let Ok(changes) = town::replay::reduce(
                self.0.get(&town::player_key(i.account)).map(Vec::as_slice),
                sequence_key
                    .as_ref()
                    .and_then(|k| self.0.get(k))
                    .map(Vec::as_slice),
                &Call {
                    tick,
                    input: Input {
                        account: i.account,
                        event,
                    },
                },
            ) {
                for (key, value) in changes {
                    if let Some(v) = &value {
                        self.0.insert(key.clone(), v.clone());
                    } else {
                        self.0.remove(&key);
                    }
                    writes.insert(key, value);
                }
            }
        }
        SessionItem::Tick {
            tick,
            inputs,
            writes: writes
                .into_iter()
                .map(|(key, value)| SessionWrite { key, value })
                .collect(),
            at_micros,
        }
    }
}
fn right() -> town::Intent {
    town::Intent {
        vector: town::Vector { x: 1, y: 0 },
        facing: Some(Facing::Right),
    }
}
fn sent(account: u64, seq: u64, intent: town::Intent) -> SI {
    SI {
        account,
        event: SE::Sent {
            seq,
            key: vec![7; 32],
            body: town::encode_intent(intent).unwrap(),
        },
    }
}
fn deliver(cx: &mut TestAppContext, item: SessionItem) {
    cx.host().stream::<SessionWatch>().send(item);
    cx.run_until_parked();
}
fn pending(town: &Entity<Town>) -> usize {
    town.read(|t| t.runtime.controller.as_ref().unwrap().pending())
}

#[test]
fn ordered_ticks_rebase_prediction_and_resolve_queued_move_then_stop() {
    let (mut cx, town) = joined();
    let mut authority = Authority::new(vec![player(98)]);
    cx.simulate_key_down("town-scene", "right");
    assert_eq!(pending(&town), 1);
    deliver(
        &mut cx,
        authority.tick(10, vec![sent(98, 0, right())], 10_000),
    );
    assert_eq!(pending(&town), 0);
    frame(&mut cx, 20_000);
    // Authority started at tick 10, not the locally predicted tick 0.
    assert_eq!(
        pose(&town).position.x,
        Position::SPAWN.x + 10 * model::AXIAL_PER_TICK
    );
    cx.simulate_key_up("town-scene", "right");
    assert!(!cx.wants_animation_frame());
    deliver(
        &mut cx,
        authority.tick(25, vec![sent(98, 1, town::Intent::STOP)], 25_000),
    );
    assert_eq!(pending(&town), 0);
    assert_eq!(
        pose(&town).position.x,
        Position::SPAWN.x + 15 * model::AXIAL_PER_TICK
    );
    assert!(!pose(&town).moving);
    assert!(!cx.wants_animation_frame());
    assert_eq!(cx.host().requests::<SessionSendInput>().len(), 2);
}
#[test]
fn tick_before_queued_matches_exact_receipt_without_claiming_queue_is_execution() {
    let (mut cx, town) = joined();
    cx.host().never::<SessionSendInput>();
    let mut authority = Authority::new(vec![player(98)]);
    cx.simulate_key_down("town-scene", "right");
    deliver(
        &mut cx,
        authority.tick(10, vec![sent(98, 0, right())], 10_000),
    );
    assert_eq!(pending(&town), 1); // No raw-key/seq receipt yet.
    prepare_host(&cx.host());
    cx.host().answer_held::<SessionSendInput>();
    cx.run_until_parked();
    assert_eq!(pending(&town), 0);
    assert!(town.read(|t| t.runtime.sends.is_empty()));
    frame(&mut cx, 20_000);
    assert_eq!(
        pose(&town).position.x,
        Position::SPAWN.x + 10 * model::AXIAL_PER_TICK
    );
}
#[test]
fn accepted_higher_stop_supersedes_lower_move_and_late_stale_copy_is_benign() {
    let (mut cx, town) = joined();
    let mut authority = Authority::new(vec![player(98)]);
    cx.simulate_key_down("town-scene", "right");
    at(&mut cx, 5_000);
    cx.simulate_key_up("town-scene", "right");
    deliver(
        &mut cx,
        authority.tick(10, vec![sent(98, 1, town::Intent::STOP)], 10_000),
    );
    assert_eq!(pending(&town), 0);
    assert_eq!(pose(&town).position, Position::SPAWN);
    deliver(
        &mut cx,
        authority.tick(11, vec![sent(98, 0, right())], 11_000),
    );
    assert!(!town.read(|t| t.runtime.failed));
    assert!(!cx.wants_animation_frame());
}
#[test]
fn own_refused_input_after_left_voluntarily_closes_control() {
    let (mut cx, town) = joined();
    let mut authority = Authority::new(vec![player(98)]);
    cx.simulate_key_down("town-scene", "right");
    deliver(
        &mut cx,
        authority.tick(
            10,
            vec![
                SI {
                    account: 98,
                    event: SE::Left,
                },
                sent(98, 0, right()),
            ],
            10_000,
        ),
    );
    assert!(town.read(|t| t.runtime.failed && t.runtime.watch.is_none()));
    assert!(town.read(|t| t.runtime.status.contains("Refused")));
    assert!(!cx.wants_animation_frame());
    assert!(!cx.host().stream::<SessionWatch>().subscribed());
}
#[test]
fn remote_refusal_does_not_poison_later_valid_input_in_the_same_tick() {
    let (mut cx, town) = joined();
    let mut authority = Authority::new(vec![player(98)]);
    let mut invalid = sent(24, 0, right());
    if let SE::Sent { body, .. } = &mut invalid.event {
        *body = vec![255];
    }
    deliver(
        &mut cx,
        authority.tick(
            10,
            vec![
                SI {
                    account: 24,
                    event: SE::Joined,
                },
                invalid,
                sent(24, 0, right()),
            ],
            10_000,
        ),
    );
    assert!(!town.read(|t| t.runtime.failed));
    assert!(cx.find("town-peer-24").is_some());
    assert!(cx.wants_animation_frame());
    assert!(cx.host().requests::<SessionSendInput>().is_empty());
    assert!(!town.read(|t| t.runtime.controller.as_ref().unwrap().activated()));
}
#[test]
fn hidden_peer_ticks_update_authority_and_show_refreshes_frame_need() {
    let (mut cx, town) = joined();
    let mut authority = Authority::new(vec![player(98)]);
    cx.host().stream::<HostVisible>().send(false);
    cx.run_until_parked();
    deliver(
        &mut cx,
        authority.tick(
            10,
            vec![
                SI {
                    account: 24,
                    event: SE::Joined,
                },
                sent(24, 0, right()),
            ],
            10_000,
        ),
    );
    assert!(!cx.wants_animation_frame());
    assert!(cx.find("town-peer-24").is_none()); // Frozen last visible scene.
    cx.host().stream::<HostVisible>().send(true);
    cx.run_until_parked();
    assert!(cx.find("town-peer-24").is_some());
    assert!(cx.wants_animation_frame());
    frame(&mut cx, 20_000);
    assert_eq!(pose(&town).position, Position::SPAWN); // Never follows peer.
    cx.host().stream::<HostVisible>().send(false);
    cx.run_until_parked();
    deliver(
        &mut cx,
        authority.tick(30, vec![sent(24, 1, town::Intent::STOP)], 30_000),
    );
    cx.host().stream::<HostVisible>().send(true);
    cx.run_until_parked();
    assert!(!cx.wants_animation_frame());
    assert_eq!(cx.host().requests::<SessionWatch>().len(), 1);
    assert!(cx.host().requests::<SessionSendInput>().is_empty());
}
#[test]
fn late_send_error_after_reset_cannot_close_replacement_prediction() {
    let (mut cx, town) = joined();
    cx.host().never::<SessionSendInput>();
    cx.simulate_key_down("town-scene", "right");
    // Only the old ask is held. New Reset reassertion is answered normally.
    prepare_host(&cx.host());
    deliver(&mut cx, reset(vec![player(98)], 0, 10_000));
    assert_eq!(pending(&town), 1);
    cx.host()
        .refuse::<SessionSendInput>("old_error", "discarded tail");
    cx.host().answer_held::<SessionSendInput>();
    cx.run_until_parked();
    assert!(!town.read(|t| t.runtime.failed));
    assert_eq!(pending(&town), 1);
    assert!(cx.wants_animation_frame());
}
#[test]
fn late_send_error_after_identity_change_cannot_close_new_account_watch() {
    let (mut cx, town) = joined();
    cx.host().never::<SessionSendInput>();
    cx.simulate_key_down("town-scene", "right");
    cx.host().stream::<HostSession>().send(session(24));
    cx.run_until_parked();
    deliver(&mut cx, reset(vec![player(24)], 0, 10_000));
    cx.host()
        .refuse::<SessionSendInput>("old_error", "old identity");
    cx.host().answer_held::<SessionSendInput>();
    cx.run_until_parked();
    assert!(!town.read(|t| t.runtime.failed));
    assert!(!town.read(|t| t.runtime.controller.as_ref().unwrap().activated()));
    assert_eq!(pending(&town), 0);
    assert!(town.read(|t| t.runtime.watch.is_some()));
}
#[test]
fn stale_frame_after_reset_does_not_consume_new_frame_or_move_player() {
    let (mut cx, town) = joined();
    cx.simulate_key_down("town-scene", "right");
    let old = cx.last_frame().animation_frame.unwrap();
    deliver(&mut cx, reset(vec![player(98)], 0, 10_000));
    let new = cx.last_frame().animation_frame.unwrap();
    assert!(new > old);
    let before = pose(&town);
    cx.tick(vec![view::wire::Event::AnimationFrame {
        elapsed_micros: 16_667,
        requests_through: old,
        at_micros: 20_000,
    }]);
    assert_eq!(pose(&town), before);
    assert_eq!(cx.last_frame().animation_frame, Some(new));
    frame(&mut cx, 30_000);
    assert_eq!(
        pose(&town).position.x,
        Position::SPAWN.x + 20 * model::AXIAL_PER_TICK
    );
}
#[test]
fn retry_opens_new_watch_but_reset_does_not_reactivate_old_keys() {
    let (mut cx, town) = joined();
    cx.simulate_key_down("town-scene", "right");
    deliver(
        &mut cx,
        SessionItem::Rejected {
            reason: "bad state object".into(),
        },
    );
    assert!(!cx.host().stream::<SessionWatch>().subscribed());
    cx.simulate_click("town-retry");
    assert!(cx.host().stream::<SessionWatch>().subscribed());
    deliver(&mut cx, reset(vec![player(98)], 0, 10_000));
    assert_eq!(cx.host().requests::<SessionWatch>().len(), 2);
    assert_eq!(cx.host().requests::<SessionSendInput>().len(), 1);
    assert!(!town.read(|t| t.runtime.controller.as_ref().unwrap().activated()));
    assert!(!cx.wants_animation_frame());
}
#[test]
fn restored_view_requires_new_reset_and_gesture_not_saved_coordinates() {
    let (mut cx, town) = joined();
    cx.simulate_key_down("town-scene", "right");
    frame(&mut cx, 100_000);
    let saved = cx.snapshot().unwrap();
    drop(town);
    let town = cx.restore::<Town>(&saved).unwrap();
    assert!(town.read(|t| t.runtime.poses.is_empty()));
    cx.host().stream::<HostSession>().send(session(98));
    cx.host().stream::<HostVisible>().send(true);
    cx.run_until_parked();
    deliver(&mut cx, reset(vec![player(98)], 0, 200_000));
    assert_eq!(pose(&town).position, Position::SPAWN);
    assert!(!town.read(|t| t.runtime.controller.as_ref().unwrap().activated()));
    assert!(!cx.wants_animation_frame());
}
#[test]
fn all_sixteen_authoritative_sprite_poses_have_distinct_image_hashes() {
    let (mut cx, _) = joined();
    let mut hashes = std::collections::HashSet::new();
    for facing in [Facing::Down, Facing::Left, Facing::Right, Facing::Up] {
        for index in 0..4 {
            let mut p = player(98);
            p.facing = facing;
            p.phase = index * model::PHASE_PER_FRAME;
            deliver(&mut cx, reset(vec![p], 0, 0));
            match cx.node("town-hero") {
                view::wire::Node::Image { hash, .. } => assert!(hashes.insert(*hash)),
                other => panic!("expected hero image, got {other:?}"),
            }
        }
    }
    assert_eq!(hashes.len(), 16);
}
fn multiplayer_screen(state: &str) -> TestAppContext {
    let (mut cx, _) = joined();
    let mut local = player(98);
    let mut peer = player(24);
    peer.anchor.x += 160 * model::UNITS_PER_PIXEL;
    peer.anchor.y += 32 * model::UNITS_PER_PIXEL;
    peer.facing = Facing::Left;
    peer.phase = model::PHASE_PER_FRAME;
    if state == "edge" {
        local.anchor.x = model::RIGHT;
        local.anchor.y = model::BOTTOM;
        peer.anchor.x = model::RIGHT - 160 * model::UNITS_PER_PIXEL;
        peer.anchor.y = model::BOTTOM - 80 * model::UNITS_PER_PIXEL;
    }
    deliver(&mut cx, reset(vec![local, peer], 0, 0));
    if state == "reconnecting" {
        deliver(&mut cx, SessionItem::Reopening);
    }
    if state == "failed" {
        deliver(
            &mut cx,
            SessionItem::Rejected {
                reason: "State verification failed".into(),
            },
        );
    }
    cx
}
#[test]
fn export_town_screens() {
    use view::testing::{Screen, screens};
    let Some(out) = screens("TOWN_SCREEN_EXPORT", "town-screens") else {
        return;
    };
    let shown = [
        Screen {
            name: "desktop-peers",
            state: "peers",
            width: 1100,
            height: 680,
            touch: false,
        },
        Screen {
            name: "desktop-edge",
            state: "edge",
            width: 1100,
            height: 680,
            touch: false,
        },
        Screen {
            name: "desktop-reconnecting",
            state: "reconnecting",
            width: 1100,
            height: 680,
            touch: false,
        },
        Screen {
            name: "desktop-failed",
            state: "failed",
            width: 1100,
            height: 680,
            touch: false,
        },
        Screen {
            name: "world-centred",
            state: "peers",
            width: 2100,
            height: 1500,
            touch: false,
        },
        Screen {
            name: "phone-unsupported",
            state: "peers",
            width: 390,
            height: 844,
            touch: true,
        },
    ];
    let mut manifest = Vec::new();
    for screen in shown {
        for dark in [false, true] {
            let mut cx = multiplayer_screen(screen.state);
            cx.simulate_touch(screen.touch);
            cx.simulate_resize(screen.width as f32, screen.height as f32);
            if dark {
                cx.set_global(Theme::dark());
            }
            cx.run_until_parked();
            let frame = cold_frame(&mut cx);
            let theme = if dark { "dark" } else { "light" };
            let name = format!("{}-{theme}", screen.name);
            std::fs::write(
                out.join(format!("{name}.json")),
                serde_json::to_vec(&frame).unwrap(),
            )
            .unwrap();
            manifest.push(serde_json::json!({ "name": name, "width": screen.width, "height": screen.height, "theme": theme, "touch": screen.touch }));
        }
    }
    std::fs::write(
        out.join("manifest.json"),
        serde_json::to_vec_pretty(&manifest).unwrap(),
    )
    .unwrap();
}
fn cold_frame(cx: &mut TestAppContext) -> view::wire::Frame {
    cx.simulate_resync();
    let mut frame = cx.whole_frame();
    let mut needed = std::collections::HashSet::new();
    let mut provided = std::collections::HashSet::new();
    frame.root.as_mut().unwrap().for_each_mut(&mut |node| {
        if let view::wire::Node::Image { hash, data, .. } = node {
            needed.insert(*hash);
            if data.is_some() {
                provided.insert(*hash);
            }
        }
    });
    assert!(
        needed.is_subset(&provided),
        "cold renderer missing image payloads"
    );
    frame
}
#[test]
fn every_multiplayer_fixture_supplies_all_cold_image_payloads() {
    for state in ["peers", "edge", "reconnecting", "failed"] {
        let mut cx = multiplayer_screen(state);
        cold_frame(&mut cx);
    }
}
