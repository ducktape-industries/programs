use town::{Facing, Intent, Vector, replay, wire};
use town_session_client::{
    Executed,
    receipts::{Error, MAX_EARLY, MAX_PENDING, Receipts},
};
use view_wire::methods::{Queued, SessionEvent, SessionInput};
const A: &[u8] = &[7; 32];
const B: &[u8] = &[8; 32];
fn right() -> Intent {
    Intent {
        vector: Vector { x: 1, y: 0 },
        facing: Some(Facing::Right),
    }
}
fn q(key: &[u8], seq: u64) -> Queued {
    Queued {
        key: key.to_vec(),
        seq,
    }
}
fn input(account: u64, key: &[u8], seq: u64, intent: Intent) -> SessionInput {
    SessionInput {
        account,
        event: SessionEvent::Sent {
            key: key.to_vec(),
            seq,
            body: wire::encode_intent(intent).unwrap(),
        },
    }
}
fn success(n: usize) -> Vec<Executed> {
    (0..n)
        .map(|index| Executed {
            index,
            result: Ok(()),
        })
        .collect()
}
fn r() -> Receipts {
    Receipts::new(98).unwrap()
}

#[test]
fn queued_is_not_execution_and_tick_matches_exact_receipt() {
    let mut r = r();
    let token = r.begin(right(), 1000).unwrap();
    assert_eq!(r.queued(token, q(A, 42)), Ok(None));
    assert_eq!(r.pending().count(), 1);
    assert!(
        r.observed(
            10,
            &[input(98, B, 42, right()), input(24, A, 42, right())],
            &success(2)
        )
        .unwrap()
        .is_empty()
    );
    assert_eq!(r.pending().count(), 1);
    let out = r
        .observed(11, &[input(98, A, 42, right())], &success(1))
        .unwrap();
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].request.token, token);
    assert_eq!(out[0].request.at_micros, 1000);
    assert_eq!(out[0].tick, 11);
    assert_eq!(out[0].result, Ok(()));
    assert_eq!(r.pending().count(), 0);
}

#[test]
fn tick_before_queued_callback_resolves_identically() {
    let mut r = r();
    let token = r.begin(right(), 1000).unwrap();
    assert!(
        r.observed(11, &[input(98, A, 42, right())], &success(1))
            .unwrap()
            .is_empty()
    );
    let out = r.queued(token, q(A, 42)).unwrap().unwrap();
    assert_eq!(out.request.token, token);
    assert_eq!(out.tick, 11);
    assert_eq!(out.result, Ok(()));
    assert_eq!(r.pending().count(), 0);
}

#[test]
fn repeated_same_body_is_never_a_receipt_match() {
    let mut r = r();
    let a = r.begin(right(), 1).unwrap();
    let b = r.begin(right(), 2).unwrap();
    r.queued(a, q(A, 10)).unwrap();
    r.queued(b, q(A, 11)).unwrap();
    let out = r
        .observed(3, &[input(98, A, 11, right())], &success(1))
        .unwrap();
    assert_eq!(out[0].request.token, b);
    assert_eq!(r.pending().next().unwrap().token, a);
}

#[test]
fn multiple_transition_callbacks_can_arrive_out_of_order() {
    let mut r = r();
    let a = r.begin(right(), 1).unwrap();
    let b = r.begin(Intent::STOP, 2).unwrap();
    r.observed(
        3,
        &[input(98, A, 10, right()), input(98, A, 11, Intent::STOP)],
        &success(2),
    )
    .unwrap();
    assert_eq!(r.queued(b, q(A, 11)).unwrap().unwrap().request.token, b);
    assert_eq!(r.queued(a, q(A, 10)).unwrap().unwrap().request.token, a);
    assert_eq!(r.pending().count(), 0);
}

#[test]
fn rejected_input_in_tick_resolves_as_refusal_not_success() {
    let mut r = r();
    let t = r.begin(right(), 1).unwrap();
    r.queued(t, q(A, 10)).unwrap();
    let out = r
        .observed(
            3,
            &[input(98, A, 10, right())],
            &[Executed {
                index: 0,
                result: Err(replay::Error::StaleSequence),
            }],
        )
        .unwrap();
    assert_eq!(out[0].result, Err(replay::Error::StaleSequence));
    assert_eq!(r.pending().count(), 0);
}

#[test]
fn duplicate_replay_does_not_downgrade_accepted_observation() {
    let mut r = r();
    let t = r.begin(right(), 1).unwrap();
    let i = input(98, A, 10, right());
    let bad = Executed {
        index: 1,
        result: Err(replay::Error::StaleSequence),
    };
    r.observed(3, &[i.clone(), i.clone()], &[success(1)[0].clone(), bad])
        .unwrap();
    r.observed(
        4,
        &[i],
        &[Executed {
            index: 0,
            result: Err(replay::Error::StaleSequence),
        }],
    )
    .unwrap();
    let out = r.queued(t, q(A, 10)).unwrap().unwrap();
    assert_eq!(out.result, Ok(()));
    assert_eq!(out.tick, 3);
}

#[test]
fn reset_clear_ignores_old_callbacks_and_does_not_reuse_ids() {
    let mut r = r();
    let old = r.begin(right(), 1).unwrap();
    r.observed(3, &[input(98, A, 10, right())], &success(1))
        .unwrap();
    r.clear();
    let new = r.begin(Intent::STOP, 4).unwrap();
    assert_ne!(old, new);
    assert_eq!(r.queued(old, q(A, 10)), Ok(None));
    assert_eq!(r.pending().count(), 1);
    assert_eq!(r.queued(new, q(A, 11)), Ok(None));
    let out = r
        .observed(5, &[input(98, A, 11, Intent::STOP)], &success(1))
        .unwrap();
    assert_eq!(out[0].request.token, new);
}

#[test]
fn early_observation_cannot_resolve_request_created_after_it() {
    let mut r = r();
    let old = r.begin(right(), 1).unwrap();
    r.observed(3, &[input(98, B, 99, Intent::STOP)], &success(1))
        .unwrap();
    let new = r.begin(Intent::STOP, 4).unwrap();
    // Even a bad host receipt with the same key/seq cannot turn a prior
    // observation into execution of a request that did not exist then.
    assert_eq!(r.queued(new, q(B, 99)), Ok(None));
    assert_eq!(r.pending().count(), 2);
    r.cancel(old);
    r.cancel(new);
    assert_eq!(r.pending().count(), 0);
}

#[test]
fn wrong_body_for_exact_receipt_fails_atomically_in_both_orders() {
    for early in [false, true] {
        let mut r = r();
        let t = r.begin(right(), 1).unwrap();
        let inputs = [input(98, A, 10, Intent::STOP)];
        if early {
            r.observed(3, &inputs, &success(1)).unwrap();
            let before = r.clone();
            assert_eq!(r.queued(t, q(A, 10)), Err(Error::BodyMismatch));
            assert_eq!(r, before);
        } else {
            r.queued(t, q(A, 10)).unwrap();
            let before = r.clone();
            assert_eq!(
                r.observed(3, &inputs, &success(1)),
                Err(Error::BodyMismatch)
            );
            assert_eq!(r, before);
        }
    }
}

#[test]
fn empty_changed_and_duplicate_receipt_fail_atomically() {
    let mut r = r();
    let a = r.begin(right(), 1).unwrap();
    let b = r.begin(Intent::STOP, 2).unwrap();
    let before = r.clone();
    assert_eq!(r.queued(a, q(&[], 0)), Err(Error::EmptyKey));
    assert_eq!(r, before);
    r.queued(a, q(A, 10)).unwrap();
    let before = r.clone();
    assert_eq!(r.queued(a, q(B, 10)), Err(Error::ReceiptChanged));
    assert_eq!(r, before);
    assert_eq!(r.queued(b, q(A, 10)), Err(Error::DuplicateReceipt));
    assert_eq!(r, before);
    assert_eq!(r.queued(a, q(A, 10)), Ok(None));
    assert_eq!(r, before);
}

#[test]
fn invalid_outcome_mapping_never_resolves_anything() {
    let mut r = r();
    let a = r.begin(right(), 1).unwrap();
    r.queued(a, q(A, 10)).unwrap();
    let before = r.clone();
    let input = input(98, A, 10, right());
    assert_eq!(
        r.observed(2, std::slice::from_ref(&input), &[]),
        Err(Error::BadOutcomes)
    );
    assert_eq!(r, before);
    assert_eq!(
        r.observed(
            2,
            &[input],
            &[Executed {
                index: 4,
                result: Ok(())
            }]
        ),
        Err(Error::BadOutcomes)
    );
    assert_eq!(r, before);
}

#[test]
fn pending_bound_backpressures_instead_of_dropping_stop() {
    let mut r = r();
    for i in 0..MAX_PENDING {
        r.begin(right(), i as u64).unwrap();
    }
    let before = r.clone();
    assert_eq!(r.begin(Intent::STOP, 999), Err(Error::TooManyPending));
    assert_eq!(r, before);
    r.clear();
    assert!(r.begin(Intent::STOP, 1000).is_ok());
}

#[test]
fn early_bound_is_atomic_and_unrelated_accounts_do_not_fill_it() {
    let mut r = r();
    let t = r.begin(right(), 1).unwrap();
    let peers: Vec<_> = (0..MAX_EARLY + 1)
        .map(|i| input(24, A, i as u64, right()))
        .collect();
    assert!(
        r.observed(3, &peers, &success(peers.len()))
            .unwrap()
            .is_empty()
    );
    let local: Vec<_> = (0..MAX_EARLY)
        .map(|i| input(98, B, i as u64, right()))
        .collect();
    r.observed(4, &local, &success(local.len())).unwrap();
    let before = r.clone();
    assert_eq!(
        r.observed(5, &[input(98, B, MAX_EARLY as u64, right())], &success(1)),
        Err(Error::TooManyEarly)
    );
    assert_eq!(r, before);
    r.cancel(t);
    let new = r.begin(right(), 6).unwrap();
    assert!(
        r.observed(7, &[input(98, A, 42, right())], &success(1))
            .is_ok()
    );
    assert!(r.queued(new, q(A, 42)).unwrap().is_some());
}

#[test]
fn validation_and_cancel_before_callback_are_safe() {
    assert_eq!(Receipts::new(0), Err(Error::InvalidAccount));
    let mut r = r();
    let invalid = Intent {
        vector: Vector { x: 2, y: 0 },
        facing: Some(Facing::Right),
    };
    assert!(matches!(r.begin(invalid, 0), Err(Error::InvalidIntent(_))));
    let token = r.begin(right(), 1).unwrap();
    r.cancel(token);
    assert_eq!(r.queued(token, q(A, 9)), Ok(None));
    assert!(r.pending().next().is_none());
}

#[test]
fn refusal_then_success_same_receipt_uses_success_not_first_occurrence() {
    for early in [false, true] {
        let mut r = r();
        let t = r.begin(right(), 1).unwrap();
        if !early {
            r.queued(t, q(A, 10)).unwrap();
        }
        let i = input(98, A, 10, right());
        let outcomes = [
            Executed {
                index: 0,
                result: Err(replay::Error::Wire(wire::Error::Model(
                    town::model::Error::NotJoined,
                ))),
            },
            Executed {
                index: 1,
                result: Ok(()),
            },
        ];
        let out = r.observed(3, &[i.clone(), i], &outcomes).unwrap();
        let result = if early {
            r.queued(t, q(A, 10)).unwrap().unwrap()
        } else {
            out.into_iter().next().unwrap()
        };
        assert_eq!(result.result, Ok(()));
    }
}

#[test]
fn early_refusal_then_later_success_before_callback_keeps_success() {
    let mut r = r();
    let t = r.begin(right(), 1).unwrap();
    let i = input(98, A, 10, right());
    r.observed(
        3,
        std::slice::from_ref(&i),
        &[Executed {
            index: 0,
            result: Err(replay::Error::Wire(wire::Error::Model(
                town::model::Error::NotJoined,
            ))),
        }],
    )
    .unwrap();
    r.observed(4, &[i], &success(1)).unwrap();
    let out = r.queued(t, q(A, 10)).unwrap().unwrap();
    assert_eq!(out.result, Ok(()));
    assert_eq!(out.tick, 4);
}
