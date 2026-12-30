//! What a device says its person saw, whom that is kept for, and the wait the sender alone books.
use push_contract::{SeenAt, WAIT_MS, Waiting};

use super::*;
use crate::devices::seen_to;
use crate::seen::{SEEN, WAITED, seen, taken_in, wait, waited};

fn kept(host: &MockHost) -> Vec<(u64, u64)> {
    let rows = SEEN.all(&host.query(env())).unwrap();
    rows.into_iter().map(|(at, _)| at).collect()
}

#[test]
fn what_was_seen_is_kept_for_the_sender_while_another_device_is_registered_with_it() {
    let host = world();
    let phone = host.exec(env().signed(vec![9; 32], Some(OWNER)));
    let computer = host.exec(env().signed(vec![1; 32], Some(OWNER)));
    let sender = host.exec(env().signed(KEY.to_vec(), None));
    let reads = |key: u8| seen_to(&host.query(env()), OWNER, &[key; 32]).unwrap();
    assert_eq!(reads(1), None);
    seen(&computer, [7; 32], vec![1]).unwrap();
    assert!(kept(&host).is_empty(), "no device of theirs is woken");

    register(&phone, KEY, vec![1]).unwrap();
    assert_eq!((reads(1), reads(9)), (Some(KEY), None));
    assert!(seen(&computer, [7; 32], vec![1]).is_err());
    let stranger = host.exec(env().signed(vec![1; 32], Some(GUEST)));
    assert!(seen(&stranger, KEY, vec![1]).is_err());
    seen(&phone, KEY, vec![1]).unwrap();
    seen(&computer, KEY, vec![1]).unwrap();
    assert_eq!(kept(&host), [(OWNER, 2)]);

    let seen = [SeenAt {
        account: OWNER,
        order: 2,
    }];
    assert!(taken_in(&computer, &seen).is_err());
    taken_in(&sender, &seen).unwrap();
    assert!(kept(&host).is_empty());
}

#[test]
fn a_wait_is_booked_by_the_sender_and_ends_in_the_programs_own_scheduled_run_alone() {
    let host = world();
    let waits = vec![Waiting {
        account: OWNER,
        through: 42,
    }];
    let device = host.exec(env().signed(vec![9; 32], Some(OWNER)));
    assert!(wait(&device, waits.clone()).is_err());
    let sender = host.exec(env().signed(KEY.to_vec(), None));
    wait(&sender, waits.clone()).unwrap();
    let booked = host.take_emissions();
    let [booking] = &booked[..] else {
        panic!("one booking for every account of a page")
    };
    let booked: scheduler_role::Op = abi::decode(&booking.payload).unwrap();
    let expected = scheduler_role::Op::Book {
        when: scheduler_role::When::Time(env().time + WAIT_MS),
        target: "renamed".into(),
        payload: abi::encode(&Op::Waited {
            waits: waits.clone(),
        }),
        told: None,
    };
    assert_eq!(booked, expected);

    let own = env().from_program("renamed", None);
    let scheduled = |env: Env| Env {
        cause: Cause::Scheduled { entry: 1 },
        ..env
    };
    let another = scheduled(env().from_program("other", None));
    for refused in [own.clone(), another] {
        assert!(waited(&host.exec(refused), &waits).is_err());
    }
    waited(&host.exec(scheduled(own)), &waits).unwrap();
    let ended = WAITED.get(&host.query(env()), &OWNER).unwrap();
    assert_eq!(ended, Some(42));
}
