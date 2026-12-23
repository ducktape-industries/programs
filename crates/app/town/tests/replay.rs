use abi::session::{Call, Event, Input, Sent};
use program::{Env, MockHost, Principal, Program};
use replay::Error;
use town::{Facing, Intent, Vector, decode_player, encode_intent, player_key, replay};

const A: &[u8] = &[7; 32];
const B: &[u8] = &[8; 32];
fn call(account: u64, tick: u64, event: Event) -> Call {
    Call {
        tick,
        input: Input { account, event },
    }
}
fn sent(key: &[u8], seq: u64, intent: Intent) -> Event {
    Event::Sent(Sent {
        seq,
        body: encode_intent(intent).unwrap(),
        scheme: abi::Scheme::Ed25519,
        key: key.to_vec(),
        proof: vec![],
    })
}
fn right() -> Intent {
    Intent {
        vector: Vector { x: 1, y: 0 },
        facing: Some(Facing::Right),
    }
}
fn env(account: u64) -> Env {
    Env {
        sender: Some(Principal::Account(account)),
        ..MockHost::env(town::PROGRAM).root()
    }
}
fn run(host: &MockHost, account: u64, tick: u64, event: Event) -> Result<(), program::Error> {
    host.attempt(|| town::Town::session(&host.exec(env(account)), call(account, tick, event)))
}
fn player(host: &MockHost, account: u64) -> town::Player {
    let key = player_key(account);
    decode_player(&key, &host.query(env(account)).get(&key).unwrap()).unwrap()
}
fn seq(host: &MockHost, account: u64, signing_key: &[u8]) -> Option<u64> {
    let key = replay::key(account, signing_key);
    host.query(env(account))
        .get(&key)
        .map(|v| replay::decode(&key, &v).unwrap().seq)
}
fn host() -> MockHost {
    let h = MockHost::default();
    run(&h, 98, 0, Event::Joined).unwrap();
    h
}

#[test]
fn zero_valid_once_and_no_motion_still_writes_watermark() {
    let h = host();
    let before = player(&h, 98);
    run(&h, 98, 0, sent(A, 0, Intent::STOP)).unwrap();
    assert_eq!(player(&h, 98), before);
    assert_eq!(seq(&h, 98, A), Some(0));
    assert_eq!(
        run(&h, 98, 1, sent(A, 0, right())).unwrap_err().code,
        program::code::STALE
    );
    run(&h, 98, 0, sent(A, 1, Intent::STOP)).unwrap();
    assert_eq!(player(&h, 98), before);
    assert_eq!(seq(&h, 98, A), Some(1));
}

#[test]
fn duplicate_lower_and_retimestamped_input_write_nothing() {
    let h = host();
    run(&h, 98, 10, sent(A, 9, right())).unwrap();
    let before = h.borrow().state.clone();
    for seq in [0, 8, 9] {
        assert_eq!(
            run(&h, 98, 1000, sent(A, seq, Intent::STOP))
                .unwrap_err()
                .code,
            program::code::STALE
        );
        assert_eq!(h.borrow().state, before);
    }
    run(&h, 98, 20, sent(A, 10, Intent::STOP)).unwrap();
    assert_eq!(
        player(&h, 98).anchor.x,
        town::Position::SPAWN.x + 10 * town::model::AXIAL_PER_TICK
    );
    assert!(h.take_emissions().is_empty());
    assert!(h.take_calls().is_empty());
}

#[test]
fn same_tick_direction_stop_order_has_no_artificial_step() {
    let h = host();
    run(&h, 98, 1, sent(A, 20, right())).unwrap();
    run(&h, 98, 1, sent(A, 21, Intent::STOP)).unwrap();
    assert_eq!(player(&h, 98).anchor, town::Position::SPAWN);
    assert_eq!(player(&h, 98).vector, Vector::ZERO);
    assert_eq!(seq(&h, 98, A), Some(21));
}

#[test]
fn left_rejoin_and_duplicate_presence_preserve_all_device_watermarks() {
    let h = host();
    run(&h, 98, 1, sent(A, 30, right())).unwrap();
    run(&h, 98, 2, sent(B, 3, right())).unwrap();
    for (tick, event) in [
        (11, Event::Left),
        (12, Event::Left),
        (100, Event::Joined),
        (101, Event::Joined),
    ] {
        run(&h, 98, tick, event).unwrap();
        assert_eq!(seq(&h, 98, A), Some(30));
        assert_eq!(seq(&h, 98, B), Some(3));
    }
    assert_eq!(player(&h, 98).vector, Vector::ZERO);
    assert_eq!(
        run(&h, 98, 102, sent(A, 30, right())).unwrap_err().code,
        program::code::STALE
    );
    run(&h, 98, 102, sent(A, 31, right())).unwrap();
}

#[test]
fn invalid_body_stale_tick_offline_and_prejoin_do_not_consume_sequence() {
    let h = host();
    run(&h, 98, 10, sent(A, 4, right())).unwrap();
    let before = h.borrow().state.clone();
    let mut bad = match sent(A, 1000, right()) {
        Event::Sent(s) => s,
        _ => unreachable!(),
    };
    bad.body = vec![255];
    assert_eq!(
        run(&h, 98, 20, Event::Sent(bad)).unwrap_err().code,
        program::code::INVALID_INPUT
    );
    assert_eq!(h.borrow().state, before);
    assert_eq!(
        run(&h, 98, 9, sent(A, 1000, right())).unwrap_err().code,
        program::code::STALE
    );
    assert_eq!(h.borrow().state, before);
    run(&h, 98, 20, Event::Left).unwrap();
    assert_eq!(
        run(&h, 98, 21, sent(A, 1000, right())).unwrap_err().code,
        program::code::WRONG_STATE
    );
    assert_eq!(
        run(&h, 21, 21, sent(B, 1000, right())).unwrap_err().code,
        program::code::WRONG_STATE
    );
    assert_eq!(seq(&h, 21, B), None);
    run(&h, 98, 30, Event::Joined).unwrap();
    run(&h, 98, 31, sent(A, 5, right())).unwrap();
    assert_eq!(seq(&h, 98, A), Some(5));
}

#[test]
fn gaps_and_max_sequence_are_retained_without_wrapping() {
    let h = host();
    run(&h, 98, 1, sent(A, u64::MAX, Intent::STOP)).unwrap();
    for n in [0, 1, u64::MAX - 1, u64::MAX] {
        assert_eq!(
            run(&h, 98, 2, sent(A, n, right())).unwrap_err().code,
            program::code::STALE
        );
    }
    run(&h, 98, 2, Event::Left).unwrap();
    run(&h, 98, 3, Event::Joined).unwrap();
    assert_eq!(seq(&h, 98, A), Some(u64::MAX));
    run(&h, 98, 4, sent(B, 0, right())).unwrap();
    assert_eq!(seq(&h, 98, B), Some(0));
}

#[test]
fn independent_keys_and_accounts_do_not_share_sequence_spaces() {
    let h = host();
    run(&h, 21, 0, Event::Joined).unwrap();
    run(&h, 98, 1, sent(A, 100, right())).unwrap();
    run(&h, 98, 1, sent(B, 0, Intent::STOP)).unwrap();
    run(&h, 21, 1, sent(A, 0, right())).unwrap();
    assert_eq!(seq(&h, 98, A), Some(100));
    assert_eq!(seq(&h, 98, B), Some(0));
    assert_eq!(seq(&h, 21, A), Some(0));
    assert_eq!(player(&h, 98).vector, Vector::ZERO);
    assert_eq!(player(&h, 21).vector, right().vector);
}

#[test]
fn rollback_drops_tail_watermark_and_late_intent_is_accepted_once() {
    let h = host();
    run(&h, 98, 1, sent(A, 10, right())).unwrap();
    let checkpoint = h.borrow().state.clone();
    run(&h, 98, 2, sent(A, 11, Intent::STOP)).unwrap();
    assert_eq!(seq(&h, 98, A), Some(11));
    h.borrow_mut().state = checkpoint;
    run(&h, 98, 3, sent(A, 11, Intent::STOP)).unwrap();
    assert_eq!(
        run(&h, 98, 4, sent(A, 11, right())).unwrap_err().code,
        program::code::STALE
    );
}

#[test]
fn another_devices_stop_does_not_claim_freshness_against_late_tail() {
    let h = host();
    run(&h, 98, 1, sent(A, 10, right())).unwrap();
    run(&h, 98, 2, sent(B, 0, Intent::STOP)).unwrap();
    // Explicit policy: different key's dropped-tail intent may arrive late.
    run(&h, 98, 3, sent(A, 11, right())).unwrap();
    assert_eq!(player(&h, 98).vector, right().vector);
    assert_eq!(seq(&h, 98, B), Some(0));
}

#[test]
fn malformed_or_wrong_watermark_fails_before_motion_write() {
    let source = host();
    run(&source, 98, 1, sent(A, 0, Intent::STOP)).unwrap();
    let valid = source.query(env(98)).get(replay::key(98, A)).unwrap();
    let mut unknown = valid.clone();
    unknown[0] = 9;
    for bytes in [
        vec![],
        vec![255],
        valid[..valid.len() - 1].to_vec(),
        unknown,
    ] {
        let h = host();
        h.exec(env(98)).set(replay::key(98, A), bytes);
        let before = h.borrow().state.clone();
        assert_eq!(
            run(&h, 98, 1, sent(A, 1, right())).unwrap_err().code,
            program::code::CORRUPT
        );
        assert_eq!(h.borrow().state, before);
    }
    for (account, key) in [(21, A), (98, B)] {
        let h = host();
        run(&h, account, 0, Event::Joined).unwrap();
        h.exec(env(account))
            .set(replay::key(account, key), valid.clone());
        assert_eq!(
            run(&h, account, 1, sent(key, 1, right())).unwrap_err().code,
            program::code::CORRUPT
        );
    }
}

#[test]
fn a_watermark_with_a_field_added_later_still_holds_its_sequence() {
    let h = host();
    run(&h, 98, 1, sent(A, 0, Intent::STOP)).unwrap();
    let row = h.query(env(98)).get(replay::key(98, A)).unwrap();
    let grown = [&row[..], b"a field added later"].concat();
    h.exec(env(98)).set(replay::key(98, A), grown);
    assert_eq!(
        run(&h, 98, 2, sent(A, 0, right())).unwrap_err().code,
        program::code::STALE
    );
    run(&h, 98, 2, sent(A, 1, right())).unwrap();
    assert_eq!(seq(&h, 98, A), Some(1));
}

#[test]
fn corrupt_motion_cannot_write_watermark_and_empty_key_is_rejected() {
    let h = host();
    assert_eq!(
        run(&h, 98, 1, sent(&[], 0, right())).unwrap_err().code,
        program::code::INVALID_INPUT
    );
    h.exec(env(98)).set(player_key(98), vec![255]);
    let before = h.borrow().state.clone();
    assert_eq!(
        run(&h, 98, 1, sent(A, 0, right())).unwrap_err().code,
        program::code::CORRUPT
    );
    assert_eq!(h.borrow().state, before);
    assert_eq!(seq(&h, 98, A), None);
}

#[test]
fn key_codec_is_versioned_unambiguous_and_roundtrips() {
    let a = replay::key(98, A);
    assert!(a.starts_with(b"sequence/v1/"));
    let tail = &a[replay::PREFIX.len()..];
    let tuple: (u64, Vec<u8>) = abi::decode(tail).unwrap();
    assert_eq!(tuple, (98, A.to_vec()));
    assert_ne!(a, replay::key(98, B));
    assert_ne!(a, replay::key(21, A));
    assert_ne!(replay::key(1, &[2, 3]), replay::key(12, &[3]));
    assert_ne!(replay::key(u64::MAX, A), replay::key(1, A));
    assert!(!a.starts_with(town::wire::PLAYER_PREFIX));
    let h = host();
    run(&h, 98, 1, sent(A, 0x0102030405060708, right())).unwrap();
    let bytes = h.query(env(98)).get(&a).unwrap();
    assert_eq!(bytes.len(), 1 + 8 + 4 + A.len() + 8);
    assert_eq!(bytes[0], 0);
    assert_eq!(
        replay::decode(&a, &bytes).unwrap(),
        replay::Watermark {
            account: 98,
            key: A.to_vec(),
            seq: 0x0102030405060708
        }
    );
    assert_eq!(
        replay::decode(&replay::key(21, A), &bytes),
        Err(Error::WrongWatermarkKey)
    );
    let mut huge_length = bytes.clone();
    huge_length[9..13].copy_from_slice(&u32::MAX.to_le_bytes());
    assert_eq!(
        replay::decode(&a, &huge_length),
        Err(Error::WrongWatermarkKey)
    );
    let mut bad_key = a.clone();
    bad_key[replay::PREFIX.len() + 8..replay::PREFIX.len() + 12]
        .copy_from_slice(&u32::MAX.to_le_bytes());
    assert_eq!(
        replay::decode(&bad_key, &bytes),
        Err(Error::WrongWatermarkKey)
    );
    assert_eq!(
        replay::decode(replay::PREFIX, &bytes),
        Err(Error::WrongWatermarkKey)
    );
}

#[test]
fn proof_and_scheme_do_not_open_a_second_namespace_for_same_raw_key() {
    let h = host();
    run(&h, 98, 1, sent(A, 5, right())).unwrap();
    let mut changed = match sent(A, 5, Intent::STOP) {
        Event::Sent(s) => s,
        _ => unreachable!(),
    };
    changed.scheme = abi::Scheme::Secp256k1;
    changed.proof = vec![99; 100];
    assert_eq!(
        run(&h, 98, 2, Event::Sent(changed)).unwrap_err().code,
        program::code::STALE
    );
}

#[test]
fn two_writes_are_returned_only_after_every_check_and_presence_never_writes_seq() {
    let h = host();
    let row = h.query(env(98)).get(player_key(98)).unwrap();
    let writes = replay::reduce(Some(&row), None, &call(98, 1, sent(A, 0, right()))).unwrap();
    assert_eq!(writes.len(), 2);
    assert_eq!(writes[0].0, player_key(98));
    assert_eq!(writes[1].0, replay::key(98, A));
    let writes = replay::reduce(Some(&row), None, &call(98, 1, Event::Left)).unwrap();
    assert_eq!(writes.len(), 1);
    assert_eq!(writes[0].0, player_key(98));
    assert!(
        replay::reduce(None, None, &call(98, 0, Event::Left))
            .unwrap()
            .is_empty()
    );
}
