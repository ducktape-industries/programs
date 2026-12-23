//! What each change of the record owes a device, and what it no longer owes it.
use super::*;
use notifications_contract::{Object, Reason, Source};
use program::Cause;

fn change(seq: u64, kind: Kind) -> Change {
    Change {
        seq,
        source: Source {
            program: "huddle".into(),
            object: Object::new("ask", "1").unwrap(),
        },
        revision: seq,
        recipient: 18,
        reason: Reason::Mention,
        kind,
        detail: Vec::new(),
        actor: Actor::Account(15),
        cause: Cause::Direct,
        height: 1,
    }
}

fn told(seq: u64, strength: Strength) -> Noted {
    Noted {
        change: change(seq, Kind::Added),
        strength: Some(strength),
        ends: None,
    }
}

fn over(seq: u64, strength: Strength, added: u64) -> Noted {
    Noted {
        change: change(seq, Kind::Withdrawn),
        strength: Some(strength),
        ends: Some(added),
    }
}

fn page(noted: Vec<(Noted, Option<u64>)>) -> Vec<(u64, Due)> {
    let page = Page::after(0, noted).unwrap();
    page.recipients.into_values().flatten().collect()
}

#[test]
fn a_change_owes_a_notice_a_ring_or_the_end_of_the_one_it_takes_back() {
    let ring = Due::Ring {
        by: Actor::Account(15),
    };
    let ended = |rang| Some(Due::Over { added: 3, rang });
    for (noted, due, class) in [
        (told(4, Strength::Alert), Some(Due::Notice), Class::Alert),
        (told(4, Strength::Ring), Some(ring), Class::Ring),
        (over(4, Strength::Alert, 3), ended(false), Class::Withdraw),
        (over(4, Strength::Ring, 3), ended(true), Class::RingOver),
    ] {
        assert_eq!(noted.due(), due);
        assert_eq!(noted.due().map(|due| due.class()), Some(class));
    }
    for strength in [Strength::Present, Strength::Quiet] {
        assert_eq!(told(4, strength).due(), None);
        assert_eq!(over(4, strength, 3).due(), None);
    }
    let ends_nothing = Noted {
        ends: None,
        ..over(4, Strength::Ring, 3)
    };
    assert_eq!(ends_nothing.due(), None);
}

#[test]
fn a_notice_one_device_received_goes_to_no_other_and_its_end_still_takes_it_down() {
    let due = page(vec![
        (told(1, Strength::Alert), Some(1)),
        (told(2, Strength::Alert), Some(1)),
        (over(3, Strength::Alert, 1), Some(9)),
    ]);
    let ended = Due::Over {
        added: 1,
        rang: false,
    };
    assert_eq!(due, [(2, Due::Notice), (3, ended)]);
}

#[test]
fn a_ring_goes_to_the_phone_whatever_another_device_received() {
    let ring = Due::Ring {
        by: Actor::Account(15),
    };
    let received = page(vec![(told(1, Strength::Ring), Some(9))]);
    assert_eq!(received, [(1, ring)]);
}

#[test]
fn what_is_over_before_it_left_wakes_no_device() {
    let due = page(vec![
        (told(1, Strength::Ring), None),
        (over(2, Strength::Ring, 1), None),
        (told(3, Strength::Alert), None),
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

#[test]
fn a_page_is_read_in_sequence_or_not_at_all() {
    assert!(Page::after(0, vec![(told(2, Strength::Alert), None)]).is_err());
    assert!(Page::after(0, Vec::new()).is_err());
}
