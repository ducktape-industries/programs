//! A company search's steps (J-997): what each read of files-search means once the search was
//! sent, before and after a block holds it.
use files_search::{Answer, Asked, Sealed, Search};

use crate::searching::{Step, step};

fn pending() -> Search {
    Search::Pending(Asked {
        id: 3,
        folder: "/shared/acme".into(),
        asker: 40,
        node: vec![7; 32],
        to: [5; 32],
        query: Sealed {
            wrapped: Vec::new(),
            nonce: [0; 24],
            body: Vec::new(),
        },
        asked: 310,
        expires: 374,
    })
}

#[test]
fn a_search_no_block_holds_yet_is_waited_on_until_its_frame_lapses() {
    assert_eq!(step(None, false, false, false), Step::Wait);
    assert_eq!(step(None, true, false, false), Step::Unsent);
}

#[test]
fn a_landed_search_read_as_none_before_a_pending_read_is_waited_on_and_after_one_lapsed() {
    assert_eq!(step(Some(None), false, false, false), Step::Wait);
    assert_eq!(
        step(Some(Some(pending())), false, false, false),
        Step::Pending
    );
    assert_eq!(step(Some(None), false, true, false), Step::Lapsed);
}

#[test]
fn a_landed_search_answered_is_its_answer() {
    let failed = Search::Answered {
        asker: 40,
        answer: Answer::Failed("the folder is no company folder".into()),
    };
    let answer = Answer::Failed("the folder is no company folder".into());
    assert_eq!(
        step(Some(Some(failed)), true, true, false),
        Step::Answered(answer)
    );
}

#[test]
fn a_landed_search_never_read_pending_past_its_wait_says_its_answer_ran_out() {
    assert_eq!(step(Some(None), false, false, true), Step::Expired);
    assert_eq!(step(Some(None), false, true, true), Step::Lapsed);
    assert_eq!(
        step(Some(Some(pending())), false, false, true),
        Step::Pending
    );
}
