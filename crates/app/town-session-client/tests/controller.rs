use abi::session::{Call, Event, Input, Sent};
use std::collections::BTreeMap;
use town::{Facing, Intent, Player, Position, Vector, model, replay, wire};
use town_session_client::Mirror;
use town_session_client::controller::{Controller, Error, Send};
use view_wire::methods::{
    Queued, SessionEntry, SessionEvent as E, SessionInput as I, SessionItem, SessionWrite,
};
const A: &[u8] = &[7; 32];
fn right() -> Intent {
    Intent {
        vector: Vector { x: 1, y: 0 },
        facing: Some(Facing::Right),
    }
}
fn player(account: u64, tick: u64) -> Player {
    model::transition(account, None, tick, model::Event::Joined)
        .unwrap()
        .unwrap()
        .player
}
fn reset(tick: u64, players: Vec<Player>, at: u64) -> SessionItem {
    SessionItem::Reset {
        tick,
        state: players
            .into_iter()
            .map(|p| SessionEntry {
                key: wire::player_key(p.account),
                value: wire::encode_player(p).unwrap(),
            })
            .collect(),
        at_micros: at,
    }
}
fn fresh() -> Controller {
    Controller::new(98).unwrap()
}
fn ready() -> Controller {
    let mut c = fresh();
    assert_eq!(c.apply(&reset(0, vec![player(98, 0)], 0)), Ok(None));
    c
}
fn receipt(c: &mut Controller, s: &Send, seq: u64) {
    c.queued(
        s.token,
        Queued {
            key: A.to_vec(),
            seq,
        },
    )
    .unwrap();
}
fn sent(account: u64, seq: u64, body: Vec<u8>) -> I {
    I {
        account,
        event: E::Sent {
            seq,
            key: A.to_vec(),
            body,
        },
    }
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
fn tick(c: &Controller, at: u64, inputs: Vec<I>, receipt: u64) -> SessionItem {
    let mut state = held(c.mirror(), &inputs);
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
        let key = match &i.event {
            E::Sent { key, .. } => Some(replay::key(i.account, key)),
            _ => None,
        };
        if let Ok(changes) = replay::reduce(
            state.get(&wire::player_key(i.account)).map(Vec::as_slice),
            key.as_ref().and_then(|k| state.get(k)).map(Vec::as_slice),
            &Call {
                tick: at,
                input: Input {
                    account: i.account,
                    event,
                },
            },
        ) {
            for (k, v) in changes {
                if let Some(bytes) = &v {
                    state.insert(k.clone(), bytes.clone());
                } else {
                    state.remove(&k);
                }
                writes.insert(k, v);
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
fn run(c: &mut Controller, at: u64, inputs: Vec<I>, receipt: u64) -> Result<Option<Send>, Error> {
    let item = tick(c, at, inputs, receipt);
    c.apply(&item)
}

#[test]
fn initial_reset_never_sends_and_pre_ready_keys_do_not_queue() {
    let mut c = fresh();
    assert_eq!(c.press("right", false, 0), Ok(None));
    assert_eq!(c.intent(), Intent::STOP);
    assert_eq!(c.apply(&reset(0, vec![player(98, 0)], 1000)), Ok(None));
    assert!(!c.activated());
    assert_eq!(c.pending(), 0);
    let send = c.press("right", false, 2000).unwrap().unwrap();
    assert_eq!(wire::decode_intent(&send.body), Ok(right()));
    assert!(c.activated());
}
#[test]
fn short_tap_without_frame_predicts_exact_elapsed_then_receipts_rebase() {
    let mut c = ready();
    let down = c.press("right", false, 5_000).unwrap().unwrap();
    let up = c.release("right", 12_000).unwrap().unwrap();
    let pose = c.sample(100_000).unwrap()[0].1;
    assert_eq!(
        pose.position.x,
        Position::SPAWN.x + 7 * model::AXIAL_PER_TICK
    );
    assert!(!pose.moving);
    receipt(&mut c, &down, 0);
    receipt(&mut c, &up, 1);
    run(&mut c, 5, vec![sent(98, 0, down.body)], 100_000).unwrap();
    assert_eq!(c.pending(), 1);
    run(&mut c, 12, vec![sent(98, 1, up.body)], 101_000).unwrap();
    assert_eq!(c.pending(), 0);
    assert_eq!(c.sample(101_000).unwrap()[0].1.position, pose.position);
}
#[test]
fn tick_before_queued_callback_clears_pending_on_callback() {
    let mut c = ready();
    let s = c.press("right", false, 1000).unwrap().unwrap();
    run(&mut c, 1, vec![sent(98, 0, s.body.clone())], 2000).unwrap();
    assert_eq!(c.pending(), 1);
    receipt(&mut c, &s, 0);
    assert_eq!(c.pending(), 0);
    assert_eq!(c.mirror().player(98).unwrap().vector, right().vector);
}
#[test]
fn reset_reasserts_physical_stop_after_discarded_release() {
    let mut c = ready();
    c.press("right", false, 0).unwrap();
    c.release("right", 10_000).unwrap();
    let moving = model::transition(98, Some(player(98, 0)), 0, model::Event::Sent(right()))
        .unwrap()
        .unwrap()
        .player;
    let stop = c.apply(&reset(5, vec![moving], 20_000)).unwrap().unwrap();
    assert_eq!(wire::decode_intent(&stop.body), Ok(Intent::STOP));
    assert_eq!(c.pending(), 1);
    let pose = c.sample(20_000).unwrap()[0].1;
    assert!(!pose.moving);
    assert_eq!(
        pose.position.x,
        Position::SPAWN.x + 5 * model::AXIAL_PER_TICK
    );
}
#[test]
fn reset_while_held_reasserts_once_and_old_callback_is_ignored() {
    let mut c = ready();
    let old = c.press("right", false, 0).unwrap().unwrap();
    let reassert = c
        .apply(&reset(0, vec![player(98, 0)], 100_000))
        .unwrap()
        .unwrap();
    assert_ne!(old.token, reassert.token);
    receipt(&mut c, &old, 0);
    assert_eq!(c.pending(), 1);
    assert_eq!(wire::decode_intent(&reassert.body), Ok(right()));
    assert_eq!(run(&mut c, 1, vec![], 101_000), Ok(None));
}
#[test]
fn typed_reopening_pauses_without_losing_activation_and_physical_release() {
    let mut c = ready();
    c.press("right", false, 0).unwrap();
    assert_eq!(c.apply(&SessionItem::Reopening), Ok(None));
    assert!(!c.ready());
    assert!(c.activated());
    assert_eq!(c.pending(), 0);
    assert!(c.sample(100_000).is_err());
    assert_eq!(c.release("right", 100_000), Ok(None));
    let stop = c
        .apply(&reset(0, vec![player(98, 0)], 200_000))
        .unwrap()
        .unwrap();
    assert_eq!(wire::decode_intent(&stop.body), Ok(Intent::STOP));
}
#[test]
fn reopening_keeps_only_current_intent_not_intermediate_history() {
    let mut c = ready();
    c.press("right", false, 0).unwrap();
    c.apply(&SessionItem::Reopening).unwrap();
    c.press("up", false, 10).unwrap();
    c.release("right", 20).unwrap();
    assert_eq!(c.pending(), 0);
    let s = c
        .apply(&reset(0, vec![player(98, 0)], 30))
        .unwrap()
        .unwrap();
    assert_eq!(
        wire::decode_intent(&s.body).unwrap().vector,
        Vector { x: 0, y: -1 }
    );
    assert_eq!(c.pending(), 1);
}
#[test]
fn reassert_defers_until_joined_but_initial_join_does_not_activate() {
    let mut c = ready();
    c.press("right", false, 0).unwrap();
    assert_eq!(c.apply(&reset(0, vec![], 1000)), Ok(None));
    let send = run(
        &mut c,
        1,
        vec![I {
            account: 98,
            event: E::Joined,
        }],
        2000,
    )
    .unwrap()
    .unwrap();
    assert_eq!(wire::decode_intent(&send.body), Ok(right()));
    let mut fresh = fresh();
    fresh.apply(&reset(0, vec![], 0)).unwrap();
    assert_eq!(fresh.press("right", false, 1), Ok(None));
    assert_eq!(
        run(
            &mut fresh,
            1,
            vec![I {
                account: 98,
                event: E::Joined
            }],
            1000
        ),
        Ok(None)
    );
    assert!(!fresh.activated());
}
#[test]
fn aliases_repeats_facing_and_synthetic_release_send_only_full_changes() {
    let mut c = ready();
    c.press("right", false, 0).unwrap();
    assert_eq!(c.press("d", false, 1000), Ok(None));
    assert_eq!(c.press("right", true, 2000), Ok(None));
    c.press("up", false, 3000).unwrap();
    let face = c.release("up", 4000).unwrap().unwrap();
    assert_eq!(wire::decode_intent(&face.body), Ok(right()));
    assert_eq!(c.release("right", 5000), Ok(None));
    let stop = c.release_all(6000).unwrap().unwrap();
    assert_eq!(wire::decode_intent(&stop.body), Ok(Intent::STOP));
    assert_eq!(c.release_all(7000), Ok(None));
}
#[test]
fn peer_movement_and_offline_local_never_get_local_prediction() {
    let mut c = ready();
    c.press("right", false, 0).unwrap();
    run(
        &mut c,
        1,
        vec![
            I {
                account: 24,
                event: E::Joined,
            },
            sent(24, 0, wire::encode_intent(right()).unwrap()),
            I {
                account: 98,
                event: E::Left,
            },
        ],
        1000,
    )
    .unwrap();
    assert_eq!(c.pending(), 0);
    let poses = c.sample(2000).unwrap();
    assert_eq!(poses.len(), 1);
    assert_eq!(poses[0].0, 24);
}
#[test]
fn terminal_rejection_is_not_inferred_as_reopening_and_close_requires_new_gesture() {
    let mut c = ready();
    let old = c.press("right", false, 0).unwrap().unwrap();
    assert_eq!(
        c.apply(&SessionItem::Rejected {
            reason: "reopened".into()
        }),
        Err(Error::Rejected("reopened".into()))
    );
    c.close();
    assert!(!c.activated());
    assert_eq!(c.intent(), Intent::STOP);
    assert_eq!(c.pending(), 0);
    receipt(&mut c, &old, 0);
    assert_eq!(c.apply(&reset(0, vec![player(98, 0)], 1000)), Ok(None));
    assert_eq!(c.press("right", true, 2000), Ok(None));
    assert!(c.press("right", false, 3000).unwrap().is_some());
}
#[test]
fn accepted_higher_seq_supersedes_lower_pending_without_claiming_execution() {
    let mut c = ready();
    let first = c.press("right", false, 0).unwrap().unwrap();
    receipt(&mut c, &first, 1);
    run(&mut c, 0, vec![sent(98, 1, first.body)], 0).unwrap();
    let stop = c.release("right", 1000).unwrap().unwrap();
    receipt(&mut c, &stop, 0);
    assert_eq!(c.pending(), 0); // impossible seq, not executed STOP
    assert_eq!(c.mirror().player(98).unwrap().vector, right().vector);
    assert_eq!(run(&mut c, 1, vec![sent(98, 0, stop.body)], 1000), Ok(None));
}
#[test]
fn visibility_zero_has_no_fabricated_motion_timestamp() {
    let mut c = ready();
    c.press("right", false, 1000).unwrap();
    c.release("right", 6000).unwrap();
    let before = c.sample(6000).unwrap();
    let stop = c.hidden().unwrap().unwrap();
    assert_eq!(wire::decode_intent(&stop.body), Ok(Intent::STOP));
    assert_eq!(c.intent(), Intent::STOP);
    assert_eq!(c.sample(6000).unwrap(), before);
    assert_eq!(c.pending(), 3);
    assert!(c.activated());
    assert!(c.ready());
    c.close();
    assert_eq!(c.hidden(), Ok(None));
}
#[test]
fn no_ui_timeout_or_idle_frame_needed_to_keep_pending_stop() {
    let mut c = ready();
    c.press("right", false, 1000).unwrap();
    c.release("right", 6000).unwrap();
    assert!(!c.sample(u64::MAX).unwrap()[0].1.moving);
    assert_eq!(c.pending(), 2);
    assert!(c.ready());
    c.apply(&SessionItem::Reopening).unwrap();
    assert_eq!(c.pending(), 0);
}
#[test]
fn higher_refused_input_does_not_supersede_valid_pending() {
    let mut c = ready();
    let down = c.press("right", false, 0).unwrap().unwrap();
    receipt(&mut c, &down, 1);
    run(&mut c, 1, vec![sent(98, 100, vec![255])], 1000).unwrap();
    assert_eq!(c.pending(), 1);
    run(
        &mut c,
        2,
        vec![sent(98, 2, wire::encode_intent(Intent::STOP).unwrap())],
        2000,
    )
    .unwrap();
    assert_eq!(c.pending(), 0);
    assert_eq!(c.mirror().player(98).unwrap().vector, Vector::ZERO);
}
#[test]
fn higher_other_key_does_not_supersede_and_late_queued_uses_current_watermark() {
    let mut c = ready();
    let down = c.press("right", false, 0).unwrap().unwrap();
    let other = I {
        account: 98,
        event: E::Sent {
            seq: 100,
            key: vec![8; 32],
            body: wire::encode_intent(Intent::STOP).unwrap(),
        },
    };
    run(&mut c, 1, vec![other], 1000).unwrap();
    receipt(&mut c, &down, 1);
    assert_eq!(c.pending(), 1);
    let up = c.release("right", 2000).unwrap().unwrap();
    run(
        &mut c,
        2,
        vec![sent(98, 3, wire::encode_intent(Intent::STOP).unwrap())],
        2000,
    )
    .unwrap();
    assert_eq!(c.pending(), 1); // only unknown receipt remains
    receipt(&mut c, &up, 2);
    assert_eq!(c.pending(), 0);
}
#[test]
fn own_input_is_predicted_at_the_learned_leader_tick_so_its_confirmation_does_not_move_it() {
    let mut c = ready();
    let down = c.press("right", false, 5_000).unwrap().unwrap();
    receipt(&mut c, &down, 0);
    run(&mut c, 9, vec![sent(98, 0, down.body)], 10_000).unwrap();
    assert_eq!(c.pending(), 0);
    let up = c.release("right", 12_000).unwrap().unwrap();
    receipt(&mut c, &up, 1);
    let before = c.sample(14_000).unwrap()[0].1;
    run(&mut c, 15, vec![sent(98, 1, up.body)], 16_000).unwrap();
    assert_eq!(c.pending(), 0);
    let after = c.sample(16_000).unwrap()[0].1;
    assert_eq!(before.position, after.position);
    assert_eq!(
        after.position.x,
        Position::SPAWN.x + 6 * model::AXIAL_PER_TICK
    );
    assert!(!after.moving);
}
#[test]
fn a_lead_that_falls_after_a_slow_confirmation_keeps_the_own_player_moving() {
    let mut c = ready();
    let down = c.press("right", false, 5_000).unwrap().unwrap();
    receipt(&mut c, &down, 0);
    run(&mut c, 45, vec![sent(98, 0, down.body)], 50_000).unwrap();
    let up = c.release("right", 52_000).unwrap().unwrap();
    receipt(&mut c, &up, 1);
    c.sample(52_000).unwrap();
    run(&mut c, 50, vec![sent(98, 1, up.body)], 53_000).unwrap();
    assert_eq!(c.pending(), 0);
    let again = c.press("right", false, 60_000).unwrap().unwrap();
    receipt(&mut c, &again, 2);
    let x = |c: &mut Controller, at| c.sample(at).unwrap()[0].1.position.x;
    let travelled = |ticks: i64| Position::SPAWN.x + ticks * model::AXIAL_PER_TICK;
    assert_eq!(x(&mut c, 61_000), travelled(6));
    run(&mut c, 60, vec![sent(98, 2, again.body)], 63_000).unwrap();
    assert_eq!(c.pending(), 0);
    assert_eq!(x(&mut c, 63_000), travelled(8));
    assert_eq!(x(&mut c, 70_000), travelled(15));
}
