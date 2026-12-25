//! Typing grants follow who reads a conversation and who its program lets post: anyone in an
//! open one, the members a members-kept one asks for, nobody in a closed one, peers alone in a
//! direct one.
use super::*;
use program::live::{Grant, key as grant_key};

fn grant(talk: &Talk, id: &str, account: Option<u64>) -> Grant {
    talk.reads()
        .record(grant_key(&crate::typing_room(&room(id)), account))
        .unwrap()
        .unwrap_or_default()
}

fn prepare(talk: &mut Talk, who: &Principal, id: &str) {
    talk.ok(who, Op::PrepareLive { resource: room(id) });
}

#[test]
fn typing_grants_follow_posting_seats_and_closing() {
    let mut talk = Talk::with_room(Posting::Anyone);
    prepare(&mut talk, &ADA, GENERAL);
    assert!(!grant(&talk, GENERAL, None).publish.is_empty());
    talk.set_posting(GENERAL, Posting::Asked);
    assert!(grant(&talk, GENERAL, None).publish.is_empty());
    assert!(!grant(&talk, GENERAL, None).subscribe.is_empty());
    assert!(!grant(&talk, GENERAL, Some(1)).publish.is_empty());
    talk.seat(GENERAL, &BO, true);
    assert!(!grant(&talk, GENERAL, Some(2)).publish.is_empty());
    talk.archive(GENERAL, true);
    assert!(grant(&talk, GENERAL, Some(2)).publish.is_empty());
    assert!(!grant(&talk, GENERAL, Some(2)).subscribe.is_empty());
    talk.seat(GENERAL, &BO, false);
    assert!(grant(&talk, GENERAL, Some(2)).publish.is_empty());
    talk.archive(GENERAL, false);
    assert!(!grant(&talk, GENERAL, Some(1)).publish.is_empty());
    assert!(grant(&talk, GENERAL, Some(2)).publish.is_empty());
    talk.set_posting(GENERAL, Posting::Anyone);
    assert!(
        talk.reads()
            .record::<Grant>(grant_key(&crate::typing_room(&room(GENERAL)), Some(2)))
            .unwrap()
            .is_none()
    );
    assert!(!grant(&talk, GENERAL, None).publish.is_empty());
}

#[test]
fn direct_typing_is_visible_only_to_its_peers() {
    let mut talk = Talk::default();
    let dm = talk.open_dm(1, 2);
    prepare(&mut talk, &CY, &dm);
    let other = grant(&talk, &dm, None);
    assert!(other.publish.is_empty());
    assert!(other.subscribe.is_empty());
    for account in [1, 2] {
        let peer = grant(&talk, &dm, Some(account));
        assert!(!peer.publish.is_empty());
        assert!(!peer.subscribe.is_empty());
    }
}

#[test]
fn preparing_a_conversation_follows_no_one() {
    let mut talk = Talk::with_room(Posting::Asked);
    prepare(&mut talk, &CY, GENERAL);
    assert!(!grant(&talk, GENERAL, Some(1)).publish.is_empty());
    let following = crate::state::FOLLOWING.has(&talk.reads(), &(key(GENERAL), 3));
    assert!(!following);
}

#[test]
fn a_resource_and_its_parts_share_one_bounded_live_room_each_part_marked() {
    let mut long = room(GENERAL);
    long.id = "x".repeat(program::live::MAX_NAMESPACE + 1);
    assert_ne!(
        crate::typing_room(&room(GENERAL)),
        crate::typing_room(&long)
    );
    assert!(crate::typing_room(&long).len() < program::live::MAX_NAMESPACE);
    let under = |part: &str| {
        let part = crate::Part::new("block", part);
        crate::typing_part(&crate::Address::at(room(GENERAL), vec![part]))
    };
    assert_eq!(crate::typing_part(&crate::Address::of(room(GENERAL))), "");
    assert_ne!(under("5"), under("6"));
    let longest = format!("typing/{}/{}/{}foot", u64::MAX, "f".repeat(64), under("5"));
    assert!(longest.len() <= program::live::MAX_TRACK_NAME, "{longest}");
}
