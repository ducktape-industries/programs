use abi::session::{Call, Event, Input, Sent};
use std::collections::BTreeMap;
use town::model;
use town::wire::Error;
use town::{model::*, wire::*};

fn call(account: u64, tick: u64, event: Event) -> Call {
    Call {
        tick,
        input: Input { account, event },
    }
}

fn right() -> Intent {
    Intent {
        vector: Vector { x: 1, y: 0 },
        facing: Some(Facing::Right),
    }
}

fn sent(intent: Intent) -> Event {
    Event::Sent(Sent {
        scheme: abi::Scheme::Ed25519,
        key: vec![7; 32],
        seq: 1,
        body: encode_intent(intent).unwrap(),
        proof: vec![],
    })
}

fn joined(account: u64) -> Vec<u8> {
    reduce(None, &call(account, 0, Event::Joined))
        .unwrap()
        .unwrap()
        .1
        .unwrap()
}

#[test]
fn golden_intent_bytes_are_versioned_and_have_no_identity_or_time() {
    assert_eq!(encode_intent(right()).unwrap(), vec![0, 1, 0, 1, 2]);
    assert_eq!(encode_intent(Intent::STOP).unwrap(), vec![0, 0, 0, 0]);
    assert_eq!(decode_intent(&[0, 1, 0, 1, 2]), Ok(right()));
    assert_eq!(decode_intent(&[0, 0, 0, 0]), Ok(Intent::STOP));
}

#[test]
fn malformed_versions_truncation_trailing_bytes_and_huge_input_are_rejected() {
    for bytes in [
        vec![],
        vec![1, 0, 0, 0],
        vec![0, 1, 0, 1],
        vec![0, 1, 0, 1, 9],
        vec![0, 1, 0, 2, 2],
        vec![0, 0, 0, 0, 0],
        vec![0; 64 * 1024],
    ] {
        assert_eq!(decode_intent(&bytes), Err(Error::InvalidBody), "{bytes:?}");
    }
    assert_eq!(
        decode_intent(&[0, 2, 0, 1, 2]),
        Err(Error::Model(model::Error::InvalidVector))
    );
    assert_eq!(
        decode_intent(&[0, 1, 0, 1, 1]),
        Err(Error::Model(model::Error::InvalidFacing))
    );
}

#[test]
fn shared_rows_roundtrip_with_exact_size_and_key() {
    let bytes = joined(98);
    assert_eq!(bytes.len(), PLAYER_BYTES);
    assert_eq!(bytes[0], 0);
    let key = player_key(98);
    assert_eq!(key, b"player/v1/00000000000000000098");
    let player = decode_player(&key, &bytes).unwrap();
    assert_eq!(player.account, 98);
    assert_eq!(player.anchor, Position::SPAWN);
    assert_eq!(encode_player(player).unwrap(), bytes);
    let grown = [&bytes[..], b"a field added later"].concat();
    assert_eq!(decode_player(&key, &grown), Ok(player));
    assert_eq!(
        decode_player(&player_key(21), &bytes),
        Err(Error::WrongRowKey)
    );
    assert_eq!(
        decode_player(b"player/v1/98", &bytes),
        Err(Error::WrongRowKey)
    );
}

#[test]
fn corrupt_stored_rows_never_get_replaced_by_spawn() {
    let valid = joined(98);
    let mut unknown = valid.clone();
    unknown[0] = 1;
    let mut invalid_bool = valid.clone();
    invalid_bool[44] = 2;
    for bytes in [
        vec![],
        valid[..PLAYER_BYTES - 1].to_vec(),
        unknown,
        invalid_bool,
    ] {
        assert_eq!(
            reduce(Some(&bytes), &call(98, 1, Event::Joined)),
            Err(Error::InvalidRow)
        );
    }
    let foreign = joined(21);
    assert_eq!(
        reduce(Some(&foreign), &call(98, 1, Event::Joined)),
        Err(Error::WrongRowKey)
    );
}

#[test]
fn adapter_and_pure_reducer_write_identical_player_bytes() {
    let mut row = None::<Vec<u8>>;
    let mut player = None;
    for (tick, event, native) in [
        (0, Event::Joined, model::Event::Joined),
        (1, sent(right()), model::Event::Sent(right())),
        (11, sent(Intent::STOP), model::Event::Sent(Intent::STOP)),
        (12, Event::Left, model::Event::Left),
        (100, Event::Joined, model::Event::Joined),
    ] {
        let call = call(98, tick, event);
        let write = reduce(row.as_deref(), &call).unwrap();
        let native = transition(98, player, tick, native).unwrap();
        assert_eq!(write.is_some(), native.is_some());
        if let Some((key, bytes)) = write {
            assert_eq!(key, player_key(98));
            row = bytes;
            player = Some(native.unwrap().player);
        }
        assert_eq!(
            row.as_deref()
                .map(|bytes| decode_player(&player_key(98), bytes).unwrap()),
            player
        );
    }
    assert_eq!(
        player.unwrap().anchor.x,
        Position::SPAWN.x + 10 * AXIAL_PER_TICK
    );
}

#[test]
fn body_cannot_submit_presence_or_another_accounts_row() {
    assert_eq!(
        reduce(None, &call(98, 0, sent(right()))),
        Err(Error::Model(model::Error::NotJoined))
    );
    let other_player = joined(21);
    let forged = Event::Sent(Sent {
        scheme: abi::Scheme::Ed25519,
        key: vec![7; 32],
        seq: 1,
        body: other_player,
        proof: vec![],
    });
    assert_eq!(
        reduce(Some(&joined(98)), &call(98, 1, forged)),
        Err(Error::InvalidBody)
    );
    // A wire presence event serialized inside Sent.body is not the Intent body.
    for event in [Event::Joined, Event::Left] {
        let forged = Event::Sent(Sent {
            scheme: abi::Scheme::Ed25519,
            key: vec![7; 32],
            seq: 1,
            body: abi::encode(&event),
            proof: vec![],
        });
        assert_eq!(
            reduce(Some(&joined(98)), &call(98, 1, forged)),
            Err(Error::InvalidBody)
        );
    }
}

#[test]
fn rejected_input_leaves_state_unchanged_and_does_not_poison_the_next_input() {
    let mut state = BTreeMap::new();
    let first = reduce(None, &call(98, 0, Event::Joined)).unwrap().unwrap();
    state.insert(first.0, first.1.unwrap());
    let before = state.clone();
    let bad = Event::Sent(Sent {
        scheme: abi::Scheme::Ed25519,
        key: vec![7; 32],
        seq: 2,
        body: vec![0, 2, 0, 1, 2],
        proof: vec![],
    });
    assert!(
        reduce(
            state.get(&player_key(98)).map(Vec::as_slice),
            &call(98, 1, bad)
        )
        .is_err()
    );
    assert_eq!(state, before);
    let write = reduce(
        state.get(&player_key(98)).map(Vec::as_slice),
        &call(98, 1, sent(right())),
    )
    .unwrap()
    .unwrap();
    assert_eq!(write.0, player_key(98));
    let player = decode_player(&write.0, write.1.as_ref().unwrap()).unwrap();
    assert_eq!(player.vector, right().vector);
}

#[test]
fn motion_codec_does_not_use_sequence_or_proof_as_movement() {
    // Host authenticates proof; replay::reduce (tested separately) enforces seq.
    // This motion-only layer never turns sequence or proof into distance/time.
    let input = |seq, proof| {
        Event::Sent(Sent {
            scheme: abi::Scheme::Ed25519,
            key: vec![7; 32],
            seq,
            body: encode_intent(right()).unwrap(),
            proof,
        })
    };
    let row = joined(98);
    let a = reduce(Some(&row), &call(98, 1, input(1, vec![1]))).unwrap();
    let b = reduce(Some(&row), &call(98, 1, input(u64::MAX, vec![2; 32]))).unwrap();
    assert_eq!(a, b);
}

#[test]
fn redundant_offline_left_keeps_its_ordering_watermark_on_the_wire() {
    let left = reduce(Some(&joined(98)), &call(98, 10, Event::Left))
        .unwrap()
        .unwrap()
        .1
        .unwrap();
    let left = reduce(Some(&left), &call(98, 20, Event::Left))
        .unwrap()
        .unwrap()
        .1
        .unwrap();
    assert_eq!(
        decode_player(&player_key(98), &left)
            .unwrap()
            .last_event_tick,
        20
    );
    assert_eq!(
        reduce(Some(&left), &call(98, 19, Event::Joined)),
        Err(Error::Model(model::Error::StaleTick))
    );
}

#[test]
fn maximum_account_key_roundtrips_without_collision() {
    let row = joined(u64::MAX);
    let key = player_key(u64::MAX);
    assert_eq!(key, b"player/v1/18446744073709551615");
    assert_eq!(decode_player(&key, &row).unwrap().account, u64::MAX);
    assert_ne!(key, player_key(1));
    assert!(player_key(9) < player_key(10));
}

#[test]
fn all_valid_intents_roundtrip_the_one_shared_codec() {
    for x in -1..=1 {
        for y in -1..=1 {
            for facing in [
                None,
                Some(Facing::Down),
                Some(Facing::Left),
                Some(Facing::Right),
                Some(Facing::Up),
            ] {
                let intent = Intent {
                    vector: Vector { x, y },
                    facing,
                };
                if intent.validate().is_ok() {
                    let bytes = encode_intent(intent).unwrap();
                    assert!(bytes.len() <= MAX_INPUT_BYTES);
                    assert_eq!(decode_intent(&bytes), Ok(intent));
                } else {
                    assert!(encode_intent(intent).is_err());
                }
            }
        }
    }
}
