use std::collections::BTreeMap;
use town::model::*;

fn vector(x: i8, y: i8) -> Vector {
    Vector { x, y }
}

fn intent(x: i8, y: i8) -> Intent {
    Intent {
        vector: vector(x, y),
        facing: if y < 0 {
            Some(Facing::Up)
        } else if y > 0 {
            Some(Facing::Down)
        } else if x < 0 {
            Some(Facing::Left)
        } else if x > 0 {
            Some(Facing::Right)
        } else {
            None
        },
    }
}

fn join(account: Account, tick: Tick) -> Player {
    transition(account, None, tick, Event::Joined)
        .unwrap()
        .unwrap()
        .player
}

fn apply(player: Player, tick: Tick, event: Event) -> Player {
    transition(player.account, Some(player), tick, event)
        .unwrap()
        .map_or(player, |w| w.player)
}

fn moving(x: i8, y: i8) -> Player {
    apply(join(98, 0), 0, Event::Sent(intent(x, y)))
}

fn reanchor(mut player: Player, tick: Tick) -> Player {
    let pose = sample(&player, tick).unwrap();
    player.anchor = pose.position;
    player.phase = pose.phase;
    player.anchor_tick = tick;
    player.last_event_tick = tick;
    player
}

#[test]
fn joined_is_visible_before_the_first_movement() {
    let p = join(98, 123);
    assert_eq!(p.account, 98);
    assert_eq!(p.anchor, Position::SPAWN);
    assert_eq!(p.anchor_tick, 123);
    assert_eq!(p.vector, Vector::ZERO);
    let pose = sample(&p, 10_000).unwrap();
    assert!(pose.present);
    assert!(!pose.moving);
    assert_eq!(pose.frame, 0);
    assert_eq!(pose.facing, Facing::Down);
    assert_eq!(pose.position, Position::SPAWN);
}

#[test]
fn only_presence_creates_a_player() {
    assert_eq!(transition(98, None, 0, Event::Left), Ok(None));
    assert_eq!(
        transition(98, None, 0, Event::Sent(intent(1, 0))),
        Err(Error::NotJoined)
    );
    assert_eq!(
        transition(0, None, 0, Event::Joined),
        Err(Error::InvalidAccount)
    );
}

#[test]
fn exact_axial_speed_in_all_four_directions() {
    for (x, y) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
        let p = moving(x, y);
        let pose = sample(&p, 1000).unwrap();
        assert_eq!(
            pose.position.x,
            Position::SPAWN.x + i64::from(x) * 192 * UNITS_PER_PIXEL
        );
        assert_eq!(
            pose.position.y,
            Position::SPAWN.y + i64::from(y) * 192 * UNITS_PER_PIXEL
        );
        assert_eq!(pose.phase, 0); // Twelve frames, three full cycles.
        assert!(pose.moving);
        assert_eq!(p.anchor, Position::SPAWN); // Sampling did not write.
    }
}

#[test]
fn diagonals_have_normalized_speed_and_equal_gait() {
    for (x, y) in [(-1, -1), (-1, 1), (1, -1), (1, 1)] {
        let pose = sample(&moving(x, y), 1000).unwrap();
        let dx = (pose.position.x - Position::SPAWN.x) as f64 / UNITS_PER_PIXEL as f64;
        let dy = (pose.position.y - Position::SPAWN.y) as f64 / UNITS_PER_PIXEL as f64;
        // Float is an independent test observation only; no float in model.
        assert!((dx.hypot(dy) - 192.).abs() < 0.000_001);
        assert_eq!(dx.signum() as i8, x);
        assert_eq!(dy.signum() as i8, y);
        assert_eq!(pose.phase, sample(&moving(1, 0), 1000).unwrap().phase);
    }
}

#[test]
fn every_vector_and_facing_combination_is_validated() {
    for x in -2..=2 {
        for y in -2..=2 {
            for facing in [
                None,
                Some(Facing::Down),
                Some(Facing::Left),
                Some(Facing::Right),
                Some(Facing::Up),
            ] {
                let input = Intent {
                    vector: vector(x, y),
                    facing,
                };
                let expected = (-1..=1).contains(&x)
                    && (-1..=1).contains(&y)
                    && if x == 0 && y == 0 {
                        facing.is_none()
                    } else {
                        facing.is_some_and(|f| match f {
                            Facing::Down => y > 0,
                            Facing::Left => x < 0,
                            Facing::Right => x > 0,
                            Facing::Up => y < 0,
                        })
                    };
                assert_eq!(input.validate().is_ok(), expected, "{input:?}");
            }
        }
    }
    for x in [i8::MIN, i8::MAX] {
        assert_eq!(intent(x, 0).validate(), Err(Error::InvalidVector));
    }
}

#[test]
fn old_vector_integrates_before_new_direction() {
    let p = moving(1, 0);
    let p = apply(p, 10, Event::Sent(intent(1, -1)));
    let p = apply(p, 20, Event::Sent(intent(0, -1)));
    let p = apply(p, 30, Event::Sent(Intent::STOP));
    assert_eq!(
        p.anchor.x,
        Position::SPAWN.x + 10 * (AXIAL_PER_TICK + DIAGONAL_PER_TICK)
    );
    assert_eq!(
        p.anchor.y,
        Position::SPAWN.y - 10 * (AXIAL_PER_TICK + DIAGONAL_PER_TICK)
    );
    assert_eq!(p.facing, Facing::Up);
    let pose = sample(&p, 30).unwrap();
    assert_eq!(sample(&p, u64::MAX).unwrap(), pose);
}

#[test]
fn one_millisecond_tap_moves_without_a_frame_or_minimum_step() {
    let p = apply(join(98, 50), 50, Event::Sent(intent(1, 0)));
    let p = apply(p, 51, Event::Sent(Intent::STOP));
    assert_eq!(p.anchor.x, Position::SPAWN.x + AXIAL_PER_TICK);
    assert_eq!(sample(&p, 51).unwrap(), sample(&p, u64::MAX).unwrap());
}

#[test]
fn same_tick_inputs_preserve_order_without_inventing_elapsed_time() {
    let p = apply(join(98, 50), 50, Event::Sent(intent(1, 0)));
    let p = apply(p, 50, Event::Sent(intent(1, -1)));
    let p = apply(p, 50, Event::Sent(Intent::STOP));
    assert_eq!(p.anchor, Position::SPAWN);
    assert_eq!(p.phase, 0);
    assert_eq!(p.facing, Facing::Up);
    assert!(!sample(&p, 500).unwrap().moving);
}

#[test]
fn same_tick_last_intent_wins() {
    let p = apply(moving(1, 0), 0, Event::Sent(intent(-1, 0)));
    assert_eq!(
        sample(&p, 1).unwrap().position.x,
        Position::SPAWN.x - AXIAL_PER_TICK
    );
    let p = apply(moving(-1, 0), 0, Event::Sent(intent(1, 0)));
    assert_eq!(
        sample(&p, 1).unwrap().position.x,
        Position::SPAWN.x + AXIAL_PER_TICK
    );
}

#[test]
fn facing_only_change_retains_the_motion_anchor() {
    let p = moving(1, -1);
    let next = Intent {
        vector: p.vector,
        facing: Some(Facing::Right),
    };
    let p2 = apply(p, 77, Event::Sent(next));
    assert_eq!(p2.anchor, p.anchor);
    assert_eq!(p2.anchor_tick, p.anchor_tick);
    assert_eq!(p2.phase, p.phase);
    assert_eq!(p2.facing, Facing::Right);
    let before = sample(&p, 555).unwrap();
    let after = sample(&p2, 555).unwrap();
    assert_eq!(before.position, after.position);
    assert_eq!(before.phase, after.phase);
}

#[test]
fn duplicates_cannot_accelerate_or_reset_gait() {
    let p = moving(1, -1);
    let mut repeated = p;
    for tick in 0..=1000 {
        repeated = apply(repeated, tick, Event::Sent(intent(1, -1)));
    }
    assert_eq!(repeated.anchor, p.anchor);
    assert_eq!(repeated.anchor_tick, p.anchor_tick);
    assert_eq!(sample(&repeated, 1000).unwrap(), sample(&p, 1000).unwrap());
    assert_eq!(
        transition(98, Some(repeated), 1000, Event::Sent(intent(1, -1))),
        Ok(None)
    );
}

#[test]
fn stale_events_are_errors_not_clock_rewinds() {
    let p = apply(moving(1, 0), 100, Event::Sent(intent(1, 0)));
    assert_eq!(p.anchor_tick, 0); // watermark, not anchor, guards stale events.
    for event in [Event::Joined, Event::Left, Event::Sent(Intent::STOP)] {
        assert_eq!(transition(98, Some(p), 99, event), Err(Error::StaleTick));
    }
    assert_eq!(sample(&p, 99), Err(Error::StaleTick));
}

#[test]
fn left_integrates_then_stops_and_hides_the_player() {
    let p = apply(moving(1, -1), 100, Event::Left);
    assert!(!p.present);
    assert_eq!(p.vector, Vector::ZERO);
    assert_eq!(p.anchor.x, Position::SPAWN.x + 100 * DIAGONAL_PER_TICK);
    assert_eq!(p.anchor.y, Position::SPAWN.y - 100 * DIAGONAL_PER_TICK);
    assert_eq!(sample(&p, 100).unwrap(), sample(&p, u64::MAX).unwrap());
    let repeated_left = apply(p, 101, Event::Left);
    assert_eq!(repeated_left.last_event_tick, 101);
    assert_eq!(repeated_left.anchor, p.anchor);
    assert_eq!(
        transition(98, Some(repeated_left), 101, Event::Left),
        Ok(None)
    );
    assert_eq!(
        transition(98, Some(p), 101, Event::Sent(intent(-1, 0))),
        Err(Error::NotJoined)
    );
}

#[test]
fn rejoin_keeps_position_but_never_resumes_a_held_key() {
    let left = apply(moving(-1, 1), 123, Event::Left);
    let joined = apply(left, 99_000, Event::Joined);
    assert_eq!(joined.anchor, left.anchor);
    assert_eq!(joined.phase, left.phase);
    assert_eq!(joined.facing, left.facing);
    assert!(joined.present);
    assert_eq!(joined.vector, Vector::ZERO);
    assert!(!sample(&joined, u64::MAX).unwrap().moving);
    let resumed = apply(joined, 99_001, Event::Sent(intent(1, 0)));
    assert_eq!(
        sample(&resumed, 99_002).unwrap().position.x,
        left.anchor.x + AXIAL_PER_TICK
    );
}

#[test]
fn duplicate_join_does_not_cancel_an_existing_walk() {
    let p = moving(1, -1);
    let p2 = apply(p, 500, Event::Joined);
    assert_eq!(sample(&p, 1000).unwrap(), sample(&p2, 1000).unwrap());
    assert_eq!(p2.anchor_tick, 0);
}

#[test]
fn every_edge_clamps_and_blocked_movement_never_animates() {
    for (x, y, anchor, expected) in [
        (
            -1,
            0,
            Position {
                x: LEFT + 3 * UNITS_PER_PIXEL,
                y: Position::SPAWN.y,
            },
            Position {
                x: LEFT,
                y: Position::SPAWN.y,
            },
        ),
        (
            1,
            0,
            Position {
                x: RIGHT - 3 * UNITS_PER_PIXEL,
                y: Position::SPAWN.y,
            },
            Position {
                x: RIGHT,
                y: Position::SPAWN.y,
            },
        ),
        (
            0,
            -1,
            Position {
                x: Position::SPAWN.x,
                y: TOP + 3 * UNITS_PER_PIXEL,
            },
            Position {
                x: Position::SPAWN.x,
                y: TOP,
            },
        ),
        (
            0,
            1,
            Position {
                x: Position::SPAWN.x,
                y: BOTTOM - 3 * UNITS_PER_PIXEL,
            },
            Position {
                x: Position::SPAWN.x,
                y: BOTTOM,
            },
        ),
    ] {
        let p = Player {
            anchor,
            ..moving(x, y)
        };
        let pose = sample(&p, 100).unwrap();
        assert_eq!(pose.position, expected);
        assert_eq!(pose.frame, 0);
        assert!(!pose.moving);
        assert_eq!(sample(&p, u64::MAX).unwrap(), pose);
    }
}

#[test]
fn diagonal_wall_slide_does_not_renormalize_speed() {
    let p = Player {
        anchor: Position {
            x: RIGHT - 3 * UNITS_PER_PIXEL,
            y: Position::SPAWN.y,
        },
        ..moving(1, -1)
    };
    let pose = sample(&p, 1000).unwrap();
    assert_eq!(pose.position.x, RIGHT);
    assert_eq!(
        pose.position.y,
        Position::SPAWN.y - 1000 * DIAGONAL_PER_TICK
    );
    assert!(pose.moving);
    // The first 3px on each axis are diagonal; the remaining y path is axial.
    let expected = 3 * UNITS_PER_PIXEL as u128 * AXIAL_PER_TICK as u128
        + (1000 * DIAGONAL_PER_TICK - 3 * UNITS_PER_PIXEL) as u128 * DIAGONAL_PER_TICK as u128;
    assert_eq!(pose.phase, (expected % PHASE_PER_CYCLE as u128) as u64);
}

#[test]
fn corner_stops_but_a_free_axis_resumes() {
    let p = Player {
        anchor: Position { x: RIGHT, y: TOP },
        ..moving(1, -1)
    };
    let pose = sample(&p, 1000).unwrap();
    assert_eq!(pose.phase, 0);
    assert!(!pose.moving);
    let p = apply(p, 1000, Event::Sent(intent(-1, -1)));
    let pose = sample(&p, 1001).unwrap();
    assert!(pose.moving);
    assert_eq!(pose.position.x, RIGHT - DIAGONAL_PER_TICK);
    assert_eq!(pose.position.y, TOP);
}

#[test]
fn sampling_partition_and_snapshot_reanchoring_do_not_change_position_or_gait() {
    for (x, y) in [
        (-1, -1),
        (-1, 0),
        (-1, 1),
        (0, -1),
        (0, 0),
        (0, 1),
        (1, -1),
        (1, 0),
        (1, 1),
    ] {
        for anchor in [
            Position::SPAWN,
            Position {
                x: RIGHT - 3 * UNITS_PER_PIXEL,
                y: TOP + 7 * UNITS_PER_PIXEL,
            },
            Position {
                x: LEFT + 1,
                y: BOTTOM - 17,
            },
        ] {
            let p = Player {
                anchor,
                ..moving(x, y)
            };
            let expected = sample(&p, 1000).unwrap();
            for partitions in [1, 7, 30, 60, 120, 144, 1000] {
                let mut partitioned = p;
                for n in 1..=partitions {
                    partitioned = reanchor(partitioned, 1000 * n / partitions);
                }
                assert_eq!(
                    sample(&partitioned, 1000).unwrap(),
                    expected,
                    "{x} {y} {anchor:?} {partitions}"
                );
            }
        }
    }
}

#[test]
fn display_reads_cannot_mutate_state_or_change_later_results() {
    let p = moving(1, -1);
    let expected = apply(p, 1000, Event::Sent(Intent::STOP));
    for refresh_rate in [30, 60, 120, 144] {
        for frame in 0..=refresh_rate {
            sample(&p, 1000 * frame / refresh_rate).unwrap();
        }
        assert_eq!(apply(p, 1000, Event::Sent(Intent::STOP)), expected);
    }
}

#[test]
fn max_tick_is_bounded_and_overflow_safe() {
    for x in -1..=1 {
        for y in -1..=1 {
            let p = moving(x, y);
            let pose = sample(&p, u64::MAX).unwrap();
            assert!((LEFT..=RIGHT).contains(&pose.position.x));
            assert!((TOP..=BOTTOM).contains(&pose.position.y));
            assert!(pose.phase < PHASE_PER_CYCLE);
            assert!(!pose.moving);
            let stopped = apply(p, u64::MAX, Event::Sent(Intent::STOP));
            assert_eq!(sample(&stopped, u64::MAX).unwrap().position, pose.position);
        }
    }
    let p = apply(
        join(98, u64::MAX - 1),
        u64::MAX - 1,
        Event::Sent(intent(1, 0)),
    );
    assert_eq!(
        sample(&p, u64::MAX).unwrap().position.x,
        Position::SPAWN.x + AXIAL_PER_TICK
    );
}

#[test]
fn malformed_state_cannot_be_silently_normalized() {
    let p = moving(1, 0);
    for bad in [
        Player { account: 0, ..p },
        Player {
            anchor: Position {
                x: LEFT - 1,
                y: TOP,
            },
            ..p
        },
        Player {
            anchor: Position {
                x: RIGHT + 1,
                y: TOP,
            },
            ..p
        },
        Player {
            anchor: Position {
                x: LEFT,
                y: TOP - 1,
            },
            ..p
        },
        Player {
            anchor: Position {
                x: LEFT,
                y: BOTTOM + 1,
            },
            ..p
        },
        Player {
            vector: vector(2, 0),
            ..p
        },
        Player {
            phase: PHASE_PER_CYCLE,
            ..p
        },
        Player {
            anchor_tick: 2,
            last_event_tick: 1,
            ..p
        },
        Player {
            facing: Facing::Left,
            ..p
        },
        Player {
            present: false,
            ..p
        },
    ] {
        assert_eq!(sample(&bad, 100), Err(Error::InvalidState));
        assert_eq!(
            transition(98, Some(bad), 100, Event::Left),
            Err(Error::InvalidState)
        );
    }
}

#[test]
fn authenticated_account_is_the_only_write_target() {
    let p = join(21, 0);
    assert_eq!(
        transition(98, Some(p), 0, Event::Sent(intent(1, 0))),
        Err(Error::WrongAccount)
    );
    let write = transition(21, Some(p), 0, Event::Sent(intent(1, 0)))
        .unwrap()
        .unwrap();
    assert_eq!(write.account, 21);
    assert_eq!(write.player.account, 21);
}

fn replay(state: &mut BTreeMap<Account, Player>, log: &[(Tick, Account, Event)]) {
    for &(tick, account, event) in log {
        if let Some(write) = transition(account, state.get(&account).copied(), tick, event).unwrap()
        {
            state.insert(write.account, write.player);
        }
    }
}

#[test]
fn multi_player_replay_and_checkpoint_restore_match() {
    let mut log = Vec::new();
    for account in 1..=32 {
        log.push((0, account, Event::Joined));
    }
    for tick in 1..=1000 {
        let account = tick % 32 + 1;
        let (x, y) = [(-1, -1), (-1, 1), (0, 0), (1, -1), (1, 1)][tick as usize % 5];
        log.push((tick, account, Event::Sent(intent(x, y))));
    }
    let mut full = BTreeMap::new();
    replay(&mut full, &log);
    for split in [0, 32, 333, 777, log.len()] {
        let mut checkpoint = BTreeMap::new();
        replay(&mut checkpoint, &log[..split]);
        let mut restored = checkpoint.clone();
        replay(&mut restored, &log[split..]);
        assert_eq!(restored, full);
    }
    // Sampling another player, even far into the future, writes nothing.
    let before = full.clone();
    for player in full.values() {
        sample(player, u64::MAX).unwrap();
    }
    assert_eq!(full, before);
}

#[test]
fn independent_accounts_commute_and_one_player_does_not_advance_another() {
    let mut a = BTreeMap::new();
    let mut b = BTreeMap::new();
    let left = [(0, 98, Event::Joined), (1, 98, Event::Sent(intent(-1, 0)))];
    let right = [(0, 21, Event::Joined), (1, 21, Event::Sent(intent(1, 0)))];
    replay(&mut a, &left);
    replay(&mut a, &right);
    replay(&mut b, &right);
    replay(&mut b, &left);
    assert_eq!(a, b);
    let peer = a[&21];
    replay(&mut a, &[(500, 98, Event::Sent(Intent::STOP))]);
    assert_eq!(a[&21], peer);
    assert_eq!(
        sample(&peer, 501).unwrap().position.x,
        Position::SPAWN.x + 500 * AXIAL_PER_TICK
    );
}

#[test]
fn takeover_discards_tail_and_replaces_instead_of_merging_state() {
    let committed = apply(moving(1, 0), 100, Event::Sent(Intent::STOP));
    let tail = apply(committed, 101, Event::Sent(intent(-1, 0)));
    let tail = apply(tail, 180, Event::Sent(Intent::STOP));
    assert_ne!(tail.anchor, committed.anchor);
    // A new leader restores the checkpoint and starts at to+1; no attempt to
    // feed an older keyframe through transition as though it were an input.
    let restored = apply(committed, 101, Event::Sent(intent(0, -1)));
    assert_eq!(restored.anchor, committed.anchor);
    assert_eq!(
        sample(&restored, 102).unwrap().position.y,
        committed.anchor.y - AXIAL_PER_TICK
    );
    assert_eq!(
        transition(98, Some(tail), 101, Event::Sent(intent(0, -1))),
        Err(Error::StaleTick)
    );
}

#[test]
fn fixed_golden_path_has_an_exact_integer_end_state() {
    let p = apply(moving(1, 0), 100, Event::Sent(intent(1, -1)));
    let p = apply(p, 200, Event::Sent(intent(0, -1)));
    let p = apply(p, 300, Event::Sent(Intent::STOP));
    assert_eq!(
        p.anchor,
        Position {
            x: 992_776_450_200,
            y: 607_223_549_800
        }
    );
    assert_eq!(p.phase, 7_820_035_315_200_000_000);
    assert_eq!(sample(&p, 300).unwrap().frame, 3);
    assert_eq!(p.vector, Vector::ZERO);
    assert_eq!(p.facing, Facing::Up);
}

#[test]
fn duplicate_offline_left_keeps_stale_join_out() {
    let p = apply(moving(1, 0), 10, Event::Left);
    let p = apply(p, 20, Event::Left);
    assert_eq!(p.last_event_tick, 20);
    assert_eq!(
        transition(98, Some(p), 19, Event::Joined),
        Err(Error::StaleTick)
    );
    assert_eq!(sample(&p, 19), Err(Error::StaleTick));
    let joined = apply(p, 20, Event::Joined);
    assert!(joined.present);
    assert_eq!(joined.anchor, p.anchor);
    assert_eq!(joined.vector, Vector::ZERO);
}

#[test]
fn takeover_left_clears_a_moving_checkpoint_before_sampling_future_time() {
    let committed = moving(1, 0); // Last commit to=100; row anchor may be older.
    // The old leader saw Left after tick 100, but that tail was never committed.
    // Successor restores this row, finds no live input track, logs Left at 101.
    let restored = apply(committed, 101, Event::Left);
    assert_eq!(restored.anchor.x, Position::SPAWN.x + 101 * AXIAL_PER_TICK);
    assert!(!restored.present);
    assert_eq!(
        sample(&restored, 101).unwrap(),
        sample(&restored, u64::MAX).unwrap()
    );
}

#[test]
fn reasserted_stop_after_takeover_does_not_resurrect_a_released_key() {
    let committed = moving(1, 0);
    // Stop received at 105 in old tail is gone; checkpoint ends at 100.
    let old_tail = apply(committed, 105, Event::Sent(Intent::STOP));
    // The active controller's current intent is zero. Reassert it to new leader.
    let restored = apply(committed, 101, Event::Sent(Intent::STOP));
    assert_ne!(old_tail.anchor, restored.anchor);
    assert_eq!(restored.anchor.x, Position::SPAWN.x + 101 * AXIAL_PER_TICK);
    assert_eq!(restored.vector, Vector::ZERO);
    assert!(restored.present);
    assert_eq!(
        sample(&restored, 101).unwrap(),
        sample(&restored, u64::MAX).unwrap()
    );
}
