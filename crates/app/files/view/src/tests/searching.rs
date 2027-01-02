//! What a company node's answer on `files/search` means to the asking view: its sealed
//! hits, the reason it gave for failing, or bytes that are no answer at all.
use files_sealed::asking::{Answer, Sealed};

use crate::searching::answered;

fn sealed() -> Sealed {
    Sealed {
        wrapped: vec![1],
        nonce: [2; 24],
        body: vec![3],
    }
}

#[test]
fn a_node_answering_hits_is_its_sealed_page() {
    let answer = borsh::to_vec(&Answer::Hits(sealed())).unwrap();
    assert_eq!(answered(&answer).unwrap(), sealed());
}

#[test]
fn a_node_answering_failed_is_refused_with_its_reason() {
    let why = "account 2 does not read /shared/acme";
    let answer = borsh::to_vec(&Answer::Failed(why.into())).unwrap();
    assert_eq!(answered(&answer).unwrap_err().message, why);
}

#[test]
fn bytes_that_are_no_answer_are_refused_as_garbled() {
    let refused = answered(&[9, 9, 9]).unwrap_err();
    assert_eq!(refused.message, say!(your_companys_node_answered_something));
}
