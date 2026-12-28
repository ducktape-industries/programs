//! Rows the forge before this cut wrote (a change with its chat channel and seq, a review with its
//! message id, at their ends), frozen as bytes in fixtures/, read as the rows forge keeps now.

use crate::common;
use common::story::*;
use common::*;
use forge::{OpReply, Query, Verdict};

const OLDER_CHANGE: &[u8] = include_bytes!("../fixtures/older-change.bin");
const OLDER_REVIEW: &[u8] = include_bytes!("../fixtures/older-review.bin");

fn replaced(rig: &Rig, key: Vec<u8>, older: &[u8]) {
    let mut forge = rig.sandbox.forge.borrow_mut();
    let row = forge.state.get_mut(&key).expect("forge keeps the row");
    assert_ne!(row.as_slice(), older, "the frozen row is the longer shape");
    *row = older.to_vec();
}

fn read(rig: &Rig, id: u64) -> [Vec<u8>; 3] {
    let review = Query::Review {
        repo: REPO.into(),
        n: 1,
        id,
    };
    [change(1), changes(), review].map(|query| rig.query(&query).unwrap())
}

#[test]
fn a_change_and_a_review_an_older_forge_wrote_read_as_they_do_now() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    rig.execute(&story.open("Feature")).unwrap();
    let reviewed = rig
        .execute(&review(&story.feature, &story.root, Verdict::Comment))
        .unwrap();
    let OpReply::Review { id, .. } = abi::decode(&reviewed).unwrap() else {
        panic!("a review answers Review")
    };
    let now = read(&rig, id);
    let change_key = forge::tables::CHANGES.key(&(REPO.to_owned(), 1u64));
    replaced(&rig, change_key, OLDER_CHANGE);
    let review_key = forge::tables::REVIEWS.key(&(REPO.to_owned(), 1u64, id));
    replaced(&rig, review_key, OLDER_REVIEW);
    assert_eq!(read(&rig, id), now);
}
