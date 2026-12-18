//! Unread answers, for each place a device read to, whether a room the reader follows or a
//! discussion it takes part in holds a message from someone else past that position, tagged or not.
use std::collections::BTreeMap;

use super::{ADA, BO, CY, GENERAL, Principal, Talk, at};
use crate::{Posting, Query, ReadPosition, Reply};
use ::program::Program;

fn talk() -> Talk {
    let talk = Talk::with_room(Posting::Anyone);
    identity_contract::mock::HostIdentity::identity(
        &talk.store,
        identity_contract::mock::Roster {
            keys: (1u64..=3).map(|n| (n.to_be_bytes().to_vec(), n)).collect(),
            profiles: super::roster().into_iter().map(|p| (p.number, p)).collect(),
        },
    );
    talk
}

fn read_to(since: u64, threads: &[(u64, u64)]) -> ReadPosition {
    ReadPosition {
        since,
        timeline: since,
        threads: threads.iter().copied().collect::<BTreeMap<_, _>>(),
    }
}

fn unread(talk: &Talk, who: &Principal, read: ReadPosition) -> bool {
    let reads = talk.store.query(talk.env(super::signer(who), None));
    let asked = Query::Unread {
        places: vec![(at(GENERAL, None), read)],
    };
    let Ok(Reply::Unread(lit)) = crate::Conversations::query(&reads, asked) else {
        panic!("Unread answers one bool a place");
    };
    lit[0]
}

#[test]
fn an_untagged_post_in_a_room_the_reader_sits_in_is_unread_until_read_to() {
    let mut talk = talk();
    talk.seat(GENERAL, &BO, true);
    talk.post(&ADA, "m1", "no tag here", None);
    assert!(
        unread(&talk, &BO, read_to(0, &[])),
        "a member's room lights"
    );
    assert!(
        !unread(&talk, &BO, read_to(1, &[])),
        "read through it, it is dark"
    );
    assert!(
        !unread(&talk, &ADA, read_to(0, &[])),
        "the author's own post lights nothing"
    );
    assert!(
        !unread(&talk, &CY, read_to(0, &[])),
        "one who neither sits in the room nor takes part is not involved"
    );
}

#[test]
fn an_untagged_reply_lights_a_thread_the_reader_took_part_in_and_no_other() {
    let mut talk = talk();
    talk.post(&ADA, "m1", "a root", None);
    talk.post(&CY, "m2", "joining", Some(1));
    talk.post(&ADA, "m3", "an untagged answer", Some(1));
    assert!(
        unread(&talk, &CY, read_to(1, &[(1, 2)])),
        "the reply past CY's read lights"
    );
    assert!(
        !unread(&talk, &CY, read_to(1, &[(1, 3)])),
        "read to it, it is dark"
    );
    talk.post(&BO, "m4", "another root", None);
    talk.post(&BO, "m5", "its reply", Some(4));
    assert!(
        !unread(&talk, &CY, read_to(1, &[(1, 3)])),
        "a thread CY never joined, in a room CY does not sit in, stays dark"
    );
}
