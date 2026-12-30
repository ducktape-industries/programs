//! What each notice owes a device, and what it no longer owes it.
use abi::open::Open;

use super::*;

fn told(number: u64, strength: Strength) -> Carried {
    Carried {
        number,
        account: 18,
        strength,
        ends: None,
        actor: Actor::Account(15),
        height: 1,
    }
}

fn over(number: u64, strength: Strength, added: u64) -> Carried {
    Carried {
        ends: Some(added),
        ..told(number, strength)
    }
}

fn page(told: &[Carried]) -> Vec<(u64, Due)> {
    let page = ToCarry {
        items: told.iter().map(Open::of).collect(),
        ..ToCarry::default()
    };
    recipients(page).into_values().flatten().collect()
}

#[test]
fn a_change_owes_a_notice_a_ring_or_the_end_of_the_one_it_takes_back() {
    let ring = Due::Ring {
        by: Actor::Account(15),
    };
    let ended = |rang| Some(Due::Over { added: 3, rang });
    for (told, due, class) in [
        (told(4, Strength::Alert), Some(Due::Notice), Class::Alert),
        (told(4, Strength::Ring), Some(ring), Class::Ring),
        (over(4, Strength::Alert, 3), ended(false), Class::Withdraw),
        (over(4, Strength::Ring, 3), ended(true), Class::RingOver),
    ] {
        assert_eq!(Due::of(&told), due);
        assert_eq!(due.map(|due| due.class()), Some(class));
    }
    for strength in [Strength::Present, Strength::Quiet] {
        assert_eq!(Due::of(&told(4, strength)), None);
        assert_eq!(Due::of(&over(4, strength, 3)), None);
    }
}

#[test]
fn what_is_over_before_it_left_wakes_no_device() {
    let due = page(&[
        told(1, Strength::Ring),
        over(2, Strength::Ring, 1),
        told(3, Strength::Alert),
    ]);
    assert_eq!(owed(due, 0), [(3, Due::Notice)]);
}

#[test]
fn the_end_of_a_notice_reaches_only_a_device_that_was_handed_it() {
    let end = vec![(
        8,
        Due::Over {
            added: 5,
            rang: true,
        },
    )];
    assert_eq!(owed(end.clone(), 5), end);
    assert!(owed(end, 4).is_empty());
}
