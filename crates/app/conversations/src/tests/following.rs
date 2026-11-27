//! Following a resource covers every conversation inside it: a new reply in any of its threads
//! is unread for each follower, whoever opened the thread and whether or not the follower wrote there.
use super::*;

fn unread_for(talk: &Talk, account: u64, read_to: u64) -> u64 {
    let Reply::ReadCounts(counts) = talk.ask(Query::ReadCounts {
        account,
        places: vec![(room(GENERAL), crate::ReadPosition::at(read_to))],
    }) else {
        panic!("ReadCounts answers counts");
    };
    counts[0].unread
}

#[test]
fn a_reply_in_a_thread_someone_else_opened_is_unread_for_a_follower_who_never_wrote_there() {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.ok(
        &CY,
        Op::Follow {
            resource: room(GENERAL),
            account: 3,
            following: true,
        },
    );
    talk.post(&BO, "m1", "a question on the page", None);
    assert_eq!(unread_for(&talk, 3, 1), 0);
    talk.post(&ADA, "m2", "the answer, in Bo's thread", Some(1));
    assert_eq!(unread_for(&talk, 3, 1), 1);
    talk.post(&BO, "m3", "and another note", Some(1));
    assert_eq!(unread_for(&talk, 3, 1), 2);
}
