use mls_member::Member;

use super::*;

const DEVICES: &str = "devices/chat/1/0";

fn group_of(chain: &[u8], place: &str) -> Vec<u8> {
    [chain, place.as_bytes()].concat()
}

fn seeded() {
    if !mls_member::random::seeded() {
        mls_member::random::seed([7; 32]);
    }
}

#[test]
fn the_chain_walks_from_a_newer_archive_key_down_to_an_older_one() {
    seeded();
    let keys: Vec<[u8; KEY]> = (0..4u8).map(|n| [n; KEY]).collect();
    let links: BTreeMap<u64, Vec<u8>> = (1..4u64)
        .map(|epoch| {
            let label = chain_label(DEVICES, epoch);
            let sealed = seal(&keys[epoch as usize], &label, &keys[epoch as usize - 1]).unwrap();
            (epoch, sealed)
        })
        .collect();
    assert_eq!(walk(DEVICES, keys[3], 3, 0, &links).unwrap(), keys[0]);
    assert_eq!(walk(DEVICES, keys[3], 3, 3, &links).unwrap(), keys[3]);
    let mut gap = links.clone();
    gap.remove(&2);
    assert!(
        walk(DEVICES, keys[3], 3, 0, &gap).is_none(),
        "a missing link stops the walk"
    );
    assert!(
        walk(DEVICES, keys[2], 3, 0, &links).is_none(),
        "a link opens only under the key of its own epoch"
    );
}

#[test]
fn a_device_group_place_reads_under_any_name_its_program_is_kept_under() {
    for program in ["chat", "ducktape-industries/chat"] {
        let place = devices_place(program, 7, 2);
        let read = Some((program.to_owned(), 7, 2));
        assert_eq!(devices_of(&place), read, "{place}");
    }
    for place in [
        "devices/chat/x/2",
        "devices/7/2",
        "general",
        "/chat room general",
    ] {
        assert_eq!(devices_of(place), None, "{place}");
    }
}

#[test]
fn a_founder_carries_the_earlier_generations_key_under_the_new_groups_first_key_alone() {
    seeded();
    let mut ada = Member::new(b"net", 1, group_of).unwrap();
    let earlier = "devices/chat/1/3";
    let next = "devices/chat/1/4";
    ada.found(earlier).unwrap();
    ada.found(next).unwrap();
    let kept = as_key(ada.export(earlier, ARCHIVE_LABEL, KEY).unwrap()).unwrap();
    let first = as_key(ada.export(next, ARCHIVE_LABEL, KEY).unwrap()).unwrap();
    let sealed = seal(&first, &chain_label(next, 0), &carried(3, 5, &kept)).unwrap();
    assert_eq!(carry_open(&first, next, &sealed).unwrap(), (3, 5, kept));
    assert!(
        carry_open(&kept, next, &sealed).is_none(),
        "only the new group's first key opens it"
    );
    assert!(
        carry_open(&first, earlier, &sealed).is_none(),
        "a carry opens only as its own group's"
    );
    let short = seal(&first, &chain_label(next, 0), &kept).unwrap();
    assert!(
        carry_open(&first, next, &short).is_none(),
        "a link of epoch 0 that is no carry"
    );
}

#[cfg(feature = "view")]
#[test]
fn a_press_lets_a_waiting_device_in_once_and_none_that_was_within() {
    let refused = Entering::Refused("no answer".to_owned());
    let mut press = Press::given();
    for (ended, uses_it) in [
        (refused, false),
        (Entering::Waiting, true),
        (Entering::Waiting, false),
        (Entering::Taken, false),
    ] {
        assert_eq!(press.is_used_by(&ended), uses_it, "{ended:?}");
    }
    let mut press = Press::given();
    for (ended, uses_it) in [(Entering::Taken, true), (Entering::Taken, false)] {
        assert_eq!(press.is_used_by(&ended), uses_it, "{ended:?}");
    }
    let mut press = Press::given();
    for ended in [Entering::Within, Entering::Waiting, Entering::Taken] {
        assert!(!press.is_used_by(&ended), "{ended:?}");
    }
}
