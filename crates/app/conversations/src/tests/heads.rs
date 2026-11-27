//! Heads answers the newest seq of each asked conversation, its replies counted, in the order
//! asked, and leaves out one with no message yet.
use super::{ADA, GENERAL, Talk, post, room};
use crate::{Posting, Query, Reply};

fn heads(talk: &Talk, ids: &[&str]) -> Vec<(crate::Resource, u64)> {
    let resources = ids.iter().map(|id| room(id)).collect();
    let Reply::Heads(heads) = talk.ask(Query::Heads { resources }) else {
        panic!("Heads answers heads");
    };
    heads
}

#[test]
fn heads_answer_each_conversations_newest_seq_and_skip_the_silent() {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.open_room("quiet", Posting::Anyone);
    assert_eq!(heads(&talk, &[GENERAL, "quiet", "absent"]), vec![]);
    talk.post(&ADA, "m1", "first", None);
    talk.post(&ADA, "m2", "a reply", Some(1));
    assert_eq!(
        heads(&talk, &[GENERAL, "quiet", "absent"]),
        vec![(room(GENERAL), 2)]
    );
    talk.ok(&ADA, post("quiet", "m3", "now", None));
    assert_eq!(
        heads(&talk, &["quiet", GENERAL]),
        vec![(room("quiet"), 1), (room(GENERAL), 2)]
    );
}
