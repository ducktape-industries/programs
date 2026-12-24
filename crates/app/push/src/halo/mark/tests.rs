//! Which alerts leave at once, which wait and for how long, and what a phone that is gone leaves to the
//! one before it.
use notifications_contract::Actor;

use super::*;

fn alerts(changes: &[u64]) -> Vec<(u64, Due)> {
    let of = |seq: &u64| (*seq, Due::Notice);
    changes.iter().map(of).collect()
}

fn ring(seq: u64) -> (u64, Due) {
    let by = Actor::Account(18);
    (seq, Due::Ring { by })
}

fn over(seq: u64, added: u64) -> (u64, Due) {
    (seq, Due::Over { added, rang: false })
}

fn mark(through: u64, waiting: &[u64], went: &[(u64, u64)]) -> Mark {
    let of = |(change, to): &(u64, u64)| Went {
        change: *change,
        to: *to,
    };
    Mark {
        through,
        waiting: waiting.to_vec(),
        went: went.iter().map(of).collect(),
        ..Mark::new("notices")
    }
}

#[test]
fn an_alert_waits_where_another_device_showed_the_one_before_and_goes_where_none_did() {
    let mut up = mark(5, &[], &[]);
    assert!(up.noted(alerts(&[6, 7]), Some(5)).is_empty());
    assert_eq!((up.through, up.waiting), (7, vec![6, 7]));
    for received in [None, Some(4)] {
        let mut alone = mark(5, &[], &[]);
        assert_eq!(alone.noted(alerts(&[6, 7]), received), alerts(&[6, 7]));
        assert!(alone.waiting.is_empty());
    }
}

#[test]
fn an_alert_right_after_one_that_waits_waits_too_and_a_ring_never_does() {
    let mut mark = mark(6, &[6], &[]);
    let page = vec![ring(7), (8, Due::Notice)];
    assert_eq!(mark.noted(page, Some(5)), [ring(7)]);
    assert_eq!((mark.through, mark.waiting), (8, vec![6, 8]));
}

#[test]
fn a_wait_lets_go_of_its_own_alerts_and_of_every_one_where_the_other_device_is_gone() {
    let mut up = mark(8, &[6, 8], &[]);
    assert_eq!(up.waited(7, Some(7)), alerts(&[6]));
    assert_eq!(up.waiting, [8]);
    let mut gone = mark(8, &[6, 8], &[]);
    assert_eq!(gone.waited(7, Some(5)), alerts(&[6, 8]));
    assert!(gone.waited(8, Some(5)).is_empty());
}

#[test]
fn an_alert_seen_or_over_while_it_waits_never_goes_and_one_that_went_is_taken_down() {
    let mut mark = mark(8, &[7, 8], &[(5, 1), (6, 1)]);
    assert!(!mark.seen(7));
    assert!(mark.noted(vec![over(9, 8)], None).is_empty());
    assert!(mark.waited(8, None).is_empty());
    assert!(mark.seen(6));
    assert_eq!(mark.noted(vec![over(10, 5)], None), [over(10, 5)]);
    assert!(mark.went.is_empty(), "neither goes to another phone again");
    assert!(!mark.seen(11), "it was never told of");
}

#[test]
fn what_went_goes_on_from_a_later_phone_to_an_earlier_one_and_never_to_a_newer_one() {
    let went = mark(8, &[], &[(5, 4), (6, 4), (8, 9)]);
    let mut newer = went.clone();
    assert!(newer.left_by_later_phones(12).is_empty());
    assert!(newer.left_by_later_phones(9).is_empty());
    let mut before = went;
    assert_eq!(before.left_by_later_phones(4), [8], "it had the others");
    before.went_to(4, &[(8, Due::Notice), over(10, 7)]);
    assert_eq!(before.left_by_later_phones(2), [5, 6, 8]);
    assert!(before.left_by_later_phones(1).is_empty(), "once");
}

#[test]
fn a_mark_the_sender_passed_by_keeps_no_alert_and_knows_how_far_it_was() {
    let kept = mark(8, &[7], &[(6, 4)]);
    assert_eq!(kept.clone().emptied_through(7), kept);
    for passed in [8, 20] {
        assert_eq!(kept.clone().emptied_through(passed), mark(8, &[], &[]));
    }
}
