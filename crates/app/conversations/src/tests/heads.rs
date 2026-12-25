//! Heads answers the newest seq of each asked conversation, its replies counted, in the order
//! asked, and leaves out one with no message yet; Newest also says whether the asker wrote it, and
//! SpokenAt when it was said.
use super::{ADA, BO, GENERAL, Principal, Talk, post, room};
use crate::{Posting, Query, Reply};
use ::program::Program;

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

#[test]
fn a_plain_message_is_the_newest_and_listed_from_the_nodes_prediction() {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.post(&ADA, "m1", "first", None);
    talk.store.predicting();
    talk.post(&ADA, "m2", "second", None);
    assert_eq!(heads(&talk, &[GENERAL]), vec![(room(GENERAL), 2)]);
    let asked = Query::Roots {
        at: super::at(GENERAL, None),
        viewer: vec![],
        page: super::PageRequest::every(),
    };
    let Reply::Roots(page) = talk.ask(asked) else {
        panic!("Roots answers roots");
    };
    let seqs: Vec<u64> = page.items.into_iter().map(|row| row.seq).collect();
    assert_eq!(seqs, [2, 1]);
}

#[test]
fn spoken_at_answers_when_each_conversations_newest_message_was_said() {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.open_room("quiet", Posting::Anyone);
    let asked = |talk: &Talk| {
        let resources = [GENERAL, "quiet", "absent"].map(room).to_vec();
        match talk.ask(Query::SpokenAt { resources }) {
            Reply::SpokenAt(spoken) => spoken,
            other => panic!("SpokenAt answers times, not {other:?}"),
        }
    };
    assert_eq!(asked(&talk), vec![]);
    talk.post(&ADA, "m1", "first", None);
    talk.post(&ADA, "m2", "a reply", Some(1));
    let said = talk.message(2).time;
    assert_eq!(asked(&talk), vec![(room(GENERAL), said)]);
}

fn newest(talk: &Talk, who: &Principal, ids: &[&str]) -> Vec<(crate::Resource, u64, bool)> {
    let resources = ids.iter().map(|id| room(id)).collect();
    let reads = talk.store.query(talk.env(super::signer(who), None));
    let asked = crate::Conversations::query(&reads, Query::Newest { resources });
    let Ok(Reply::Newest(newest)) = asked else {
        panic!("Newest answers each head");
    };
    newest
}

#[test]
fn newest_answers_each_head_and_whether_the_asking_reader_wrote_it() {
    let mut talk = Talk::with_room(Posting::Anyone);
    identity_contract::mock::HostIdentity::identity(
        &talk.store,
        identity_contract::mock::Roster {
            keys: (1u64..=2).map(|n| (n.to_be_bytes().to_vec(), n)).collect(),
            profiles: super::roster().into_iter().map(|p| (p.number, p)).collect(),
        },
    );
    talk.open_room("quiet", Posting::Anyone);
    assert_eq!(newest(&talk, &ADA, &[GENERAL, "quiet"]), vec![]);
    talk.post(&ADA, "m1", "first", None);
    talk.post(&BO, "m2", "a reply", Some(1));
    talk.ok(&ADA, post("quiet", "m3", "now", None));
    let both = [GENERAL, "quiet"];
    assert_eq!(
        newest(&talk, &ADA, &both),
        vec![(room(GENERAL), 2, false), (room("quiet"), 1, true)]
    );
    assert_eq!(
        newest(&talk, &BO, &both),
        vec![(room(GENERAL), 2, true), (room("quiet"), 1, false)]
    );
}
