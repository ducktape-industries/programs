use abi::session::{Call, Event, Input, Sent};
use std::collections::BTreeMap;
use town::{Facing, Intent, Player, Position, Vector, model, replay, wire};
use town_session_client::{Error, Executed, Mirror, Outcome, Update, clock};
use view_wire::methods::{
    SessionEntry, SessionEvent as E, SessionInput as I, SessionItem, SessionWrite,
};

const A: &[u8] = &[7; 32];
const B: &[u8] = &[8; 32];
fn right() -> Intent {
    Intent {
        vector: Vector { x: 1, y: 0 },
        facing: Some(Facing::Right),
    }
}
fn input(account: u64, event: E) -> I {
    I { account, event }
}
fn sent(account: u64, key: &[u8], seq: u64, intent: Intent) -> I {
    input(
        account,
        E::Sent {
            seq,
            key: key.to_vec(),
            body: wire::encode_intent(intent).unwrap(),
        },
    )
}
fn player(account: u64, tick: u64) -> Player {
    model::transition(account, None, tick, model::Event::Joined)
        .unwrap()
        .unwrap()
        .player
}
fn entry(p: Player) -> SessionEntry {
    SessionEntry {
        key: wire::player_key(p.account),
        value: wire::encode_player(p).unwrap(),
    }
}
fn reset(tick: u64, state: Vec<SessionEntry>, at_micros: u64) -> SessionItem {
    SessionItem::Reset {
        tick,
        state,
        at_micros,
    }
}
fn ready() -> Mirror {
    let mut m = Mirror::new();
    m.apply(&reset(0, vec![entry(player(98, 0))], 0)).unwrap();
    m
}
fn mark(account: u64, key: &[u8], seq: u64) -> (Vec<u8>, Vec<u8>) {
    let key = replay::key(account, key);
    let mut value = vec![0];
    value.extend(&key[replay::PREFIX.len()..]);
    value.extend(seq.to_le_bytes());
    (key, value)
}
fn held(m: &Mirror, inputs: &[I]) -> BTreeMap<Vec<u8>, Vec<u8>> {
    let players = m.players().map(|p| {
        (
            wire::player_key(p.account),
            wire::encode_player(*p).unwrap(),
        )
    });
    let marks = inputs.iter().filter_map(|input| {
        let E::Sent { key, .. } = &input.event else {
            return None;
        };
        Some(mark(input.account, key, m.watermark(input.account, key)?))
    });
    players.chain(marks).collect()
}
fn tick(m: &Mirror, at: u64, inputs: Vec<I>, receipt: u64) -> SessionItem {
    let mut state = held(m, &inputs);
    let mut writes = BTreeMap::new();
    for i in &inputs {
        let event = match &i.event {
            E::Joined => Event::Joined,
            E::Left => Event::Left,
            E::Sent { seq, key, body } => Event::Sent(Sent {
                seq: *seq,
                key: key.clone(),
                body: body.clone(),
                scheme: abi::Scheme::Ed25519,
                proof: vec![],
            }),
        };
        let k = match &i.event {
            E::Sent { key, .. } => Some(replay::key(i.account, key)),
            _ => None,
        };
        let changes = replay::reduce(
            state.get(&wire::player_key(i.account)).map(Vec::as_slice),
            k.as_ref().and_then(|k| state.get(k)).map(Vec::as_slice),
            &Call {
                tick: at,
                input: Input {
                    account: i.account,
                    event,
                },
            },
        );
        if let Ok(changes) = changes {
            for (key, value) in changes {
                match &value {
                    Some(v) => {
                        state.insert(key.clone(), v.clone());
                    }
                    None => {
                        state.remove(&key);
                    }
                }
                writes.insert(key, value);
            }
        }
    }
    SessionItem::Tick {
        tick: at,
        inputs,
        writes: writes
            .into_iter()
            .map(|(key, value)| SessionWrite { key, value })
            .collect(),
        at_micros: receipt,
    }
}
fn writes(item: &mut SessionItem) -> &mut Vec<SessionWrite> {
    match item {
        SessionItem::Tick { writes, .. } => writes,
        _ => panic!("not tick"),
    }
}
fn run(m: &mut Mirror, at: u64, inputs: Vec<I>, receipt: u64) -> Vec<Executed> {
    let item = tick(m, at, inputs, receipt);
    match m.apply(&item).unwrap() {
        Update::Tick { executed } => executed,
        _ => panic!("not tick"),
    }
}
fn atomic_error(m: &mut Mirror, item: SessionItem, expected: Error) {
    let before = m.clone();
    assert_eq!(m.apply(&item), Err(expected));
    assert_eq!(*m, before);
}

#[test]
fn tick_requires_reset_rejection_does_not_create_authority() {
    let mut m = Mirror::new();
    assert_eq!(
        m.apply(&SessionItem::Rejected {
            reason: "bad signature".into()
        }),
        Ok(Update::Rejected("bad signature".into()))
    );
    let item = tick(&m, 0, vec![input(98, E::Joined)], 0);
    atomic_error(&mut m, item, Error::Clock(clock::Error::NotReady));
    assert_eq!(m.sample(0), Err(Error::Clock(clock::Error::NotReady)));
}

#[test]
fn reset_replaces_old_tail_peers_watermarks_and_clock_even_backwards() {
    let mut m = ready();
    run(
        &mut m,
        10,
        vec![input(24, E::Joined), sent(98, A, 12, right())],
        10_000,
    );
    m.sample(1_000_000).unwrap();
    m.apply(&reset(1, vec![entry(player(21, 1))], 5_000_000))
        .unwrap();
    assert_eq!(m.tick(), Some(1));
    assert!(m.player(98).is_none());
    assert!(m.player(24).is_none());
    assert_eq!(m.watermark(98, A), None);
    assert_eq!(m.presentation_tick(5_000_000), Ok(1));
    assert_eq!(m.sample(5_000_000).unwrap().len(), 1);
}

#[test]
fn two_peers_left_and_rejoin_are_authoritative_not_local_camera_state() {
    let mut m = ready();
    run(
        &mut m,
        0,
        vec![
            input(24, E::Joined),
            sent(24, B, 0, right()),
            sent(98, A, 0, Intent::STOP),
        ],
        0,
    );
    assert_eq!(m.sample(1_000_000).unwrap().len(), 2);
    assert_eq!(m.player(98).unwrap().anchor, Position::SPAWN);
    run(&mut m, 1000, vec![input(24, E::Left)], 1_000_000);
    assert_eq!(m.sample(1_000_000).unwrap().len(), 1);
    let stopped = *m.player(24).unwrap();
    run(&mut m, 2000, vec![input(24, E::Joined)], 2_000_000);
    assert_eq!(m.player(24).unwrap().anchor, stopped.anchor);
    assert_eq!(m.player(24).unwrap().vector, Vector::ZERO);
    assert_eq!(m.watermark(24, B), Some(0));
}

#[test]
fn short_tap_without_any_draw_settles_old_interval() {
    let mut m = ready();
    run(&mut m, 5, vec![sent(98, A, 0, right())], 5_000);
    run(&mut m, 12, vec![sent(98, A, 1, Intent::STOP)], 12_000);
    let pose = m.sample(100_000).unwrap()[0].1;
    assert_eq!(
        pose.position.x,
        Position::SPAWN.x + 7 * model::AXIAL_PER_TICK
    );
    assert!(!pose.moving);
}

#[test]
fn same_tick_order_and_accepted_noop_do_not_invent_movement() {
    let mut m = ready();
    let out = run(
        &mut m,
        0,
        vec![
            sent(98, A, 0, right()),
            sent(98, A, 1, Intent::STOP),
            sent(98, A, 2, Intent::STOP),
        ],
        0,
    );
    assert_eq!(
        out.iter().map(|e| e.outcome).collect::<Vec<_>>(),
        vec![Outcome::Landed; 3]
    );
    assert_eq!(m.player(98).unwrap().anchor, Position::SPAWN);
    assert_eq!(m.watermark(98, A), Some(2));
}

#[test]
fn included_but_refused_input_is_not_acknowledged_as_executed() {
    let mut m = ready();
    let bad = input(
        98,
        E::Sent {
            seq: 100,
            key: A.to_vec(),
            body: vec![255],
        },
    );
    let out = run(
        &mut m,
        1,
        vec![bad, sent(98, A, 0, right()), sent(98, A, 1, Intent::STOP)],
        1000,
    );
    assert_eq!(
        out[0],
        Executed {
            index: 0,
            outcome: Outcome::Refused
        }
    );
    assert_eq!(out[1].outcome, Outcome::Landed);
    assert_eq!(out[2].outcome, Outcome::Landed);
    assert_eq!(m.watermark(98, A), Some(1));
}

#[test]
fn delta_order_is_not_input_order_and_canonical_rows_are_not_copied_from_prediction() {
    let mut m = ready();
    let mut item = tick(
        &m,
        0,
        vec![
            input(24, E::Joined),
            sent(98, A, 0, right()),
            sent(24, B, 0, right()),
        ],
        0,
    );
    writes(&mut item).reverse();
    assert!(m.apply(&item).is_ok());
    let before: Vec<Player> = m.players().copied().collect();
    let poses = m.sample(1_000_000).unwrap();
    assert!(poses.iter().all(|(_, p)| p.position.x > Position::SPAWN.x));
    assert_eq!(m.players().copied().collect::<Vec<_>>(), before);
}

#[test]
fn monotonic_presentation_late_receipt_and_stale_tick_atomicity() {
    let mut m = ready();
    run(&mut m, 10, vec![sent(98, A, 0, right())], 10_000);
    assert_eq!(m.presentation_tick(100_000), Ok(100));
    run(&mut m, 80, vec![sent(98, A, 1, right())], 100_000);
    assert_eq!(m.presentation_tick(100_000), Ok(100));
    let stale = tick(&m, 79, vec![], 101_000);
    atomic_error(&mut m, stale, Error::Clock(clock::Error::StaleTick));
    let stale = tick(&m, 81, vec![], 99_000);
    atomic_error(&mut m, stale, Error::Clock(clock::Error::StaleReceipt));
    run(&mut m, 80, vec![], 100_000);
}

#[test]
fn rejected_is_nonterminal_and_disconnect_needs_new_reset() {
    let mut m = ready();
    run(&mut m, 0, vec![sent(98, A, 0, right())], 0);
    let before = m.clone();
    assert_eq!(
        m.apply(&SessionItem::Rejected {
            reason: "not published".into()
        }),
        Ok(Update::Rejected("not published".into()))
    );
    assert_eq!(m, before);
    m.disconnect();
    assert!(m.player(98).is_some());
    let item = tick(&m, 100, vec![sent(98, A, 1, Intent::STOP)], 100_000);
    atomic_error(&mut m, item, Error::Clock(clock::Error::NotReady));
    m.apply(&reset(10, vec![entry(player(24, 10))], 9_000_000))
        .unwrap();
    assert_eq!(m.presentation_tick(9_000_000), Ok(10));
}

#[test]
fn rollback_tail_and_second_key_follow_the_explicit_freshness_policy() {
    let mut m = ready();
    run(&mut m, 0, vec![sent(98, A, 0, right())], 0);
    let saved = held(&m, &[sent(98, A, 0, right())])
        .into_iter()
        .map(|(key, value)| SessionEntry { key, value })
        .collect();
    run(&mut m, 10, vec![sent(98, A, 1, Intent::STOP)], 10_000);
    m.apply(&reset(0, saved, 20_000)).unwrap();
    run(&mut m, 1, vec![sent(98, B, 0, Intent::STOP)], 21_000);
    let out = run(&mut m, 2, vec![sent(98, A, 1, right())], 22_000);
    assert_eq!(out[0].outcome, Outcome::Landed);
    assert_eq!(m.player(98).unwrap().vector, right().vector);
    assert_eq!(
        run(&mut m, 3, vec![sent(98, A, 1, Intent::STOP)], 23_000)[0].outcome,
        Outcome::Superseded
    );
}

#[test]
fn first_peer_after_idle_and_blocked_corner_need_no_invented_motion() {
    let mut m = Mirror::new();
    m.apply(&reset(0, vec![], 0)).unwrap();
    run(
        &mut m,
        1,
        vec![input(24, E::Joined), sent(24, B, 0, right())],
        60_000_000,
    );
    assert_eq!(m.sample(60_000_000).unwrap()[0].1.position, Position::SPAWN);
    assert_eq!(m.sample(u64::MAX).unwrap()[0].1.position.x, model::RIGHT);
    assert!(!m.sample(u64::MAX).unwrap()[0].1.moving);
}

#[test]
fn rows_a_later_town_adds_or_grows_never_stop_an_earlier_view() {
    let mut m = ready();
    let hat = SessionEntry {
        key: b"hat/v1/98".to_vec(),
        value: vec![7],
    };
    let mut grown = entry(player(24, 0));
    grown.value.extend([1, 2, 3]);
    let mut unread = entry(player(21, 0));
    unread.value[0] = 255;
    let state = vec![entry(player(98, 0)), hat, grown, unread];
    m.apply(&reset(0, state, 0)).unwrap();
    assert_eq!(m.player(24), Some(&player(24, 0)));
    assert_eq!(m.player(21), None);
    let mut item = tick(&m, 1, vec![sent(98, A, 0, right())], 1000);
    writes(&mut item).push(SessionWrite {
        key: b"hat/v1/98".to_vec(),
        value: Some(vec![8]),
    });
    writes(&mut item).push(SessionWrite {
        key: wire::player_key(24),
        value: None,
    });
    m.apply(&item).unwrap();
    assert_eq!(m.player(98).unwrap().vector, right().vector);
    assert_eq!(m.player(24), None, "a row the leader deletes is gone");
}

#[test]
fn a_rule_the_leader_changed_is_followed_and_its_own_words_say_what_landed() {
    let mut m = ready();
    let mut item = tick(&m, 1, vec![sent(98, A, 0, right())], 1000);
    let mut elsewhere = player(98, 1);
    elsewhere.facing = Facing::Up;
    let row = entry(elsewhere);
    for write in writes(&mut item) {
        if write.key == row.key {
            write.value = Some(row.value.clone());
        }
    }
    let Update::Tick { executed } = m.apply(&item).unwrap() else {
        panic!("not tick")
    };
    assert_eq!(executed[0].outcome, Outcome::Landed);
    assert_eq!(m.player(98), Some(&elsewhere));
    let mut refused = tick(&m, 2, vec![sent(98, A, 1, Intent::STOP)], 2000);
    writes(&mut refused).clear();
    let Update::Tick { executed } = m.apply(&refused).unwrap() else {
        panic!("not tick")
    };
    assert_eq!(executed[0].outcome, Outcome::Refused);
}
