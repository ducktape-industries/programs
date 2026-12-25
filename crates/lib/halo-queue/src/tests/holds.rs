//! What an open request names is held on its own lines from the moment it is taken: queued, handed
//! to a node or put back, and let go in the block it ends, whichever end that is.
use ::program::{BlobId, HashKind};

use super::*;

fn put(chain: &MockChain, body: &[u8]) -> BlobId {
    chain.put_blob("part", body.to_vec()).unwrap()
}

fn held(chain: &MockChain) -> Vec<BlobId> {
    let host = chain.host(WORKER).borrow();
    let lines = host.lines.iter();
    let own = lines.filter(|((holder, _), _)| holder.as_str() == WORKER);
    own.map(|(_, blob)| *blob).collect()
}

fn holds(chain: &MockChain, id: u64, blobs: &[BlobId]) -> Result<Vec<u8>, Error> {
    let blobs = blobs.to_vec();
    work(chain, OWNER_KEY, &Work::Hold { id, blobs })
}

fn done(id: u64) -> Work {
    let answer = Answer::Output(b"done".to_vec());
    Work::Answer { id, answer }
}

#[test]
fn a_request_holds_what_it_names_while_queued_handed_and_put_back_until_it_is_answered() {
    let chain = chain();
    let input = put(&chain, b"input");
    queued(&chain, None, None);
    holds(&chain, 1, &[input, input]).unwrap();
    assert_eq!(held(&chain), [input]);
    chain.at(3, 0);
    work(&chain, NODE, &Work::Claim { id: 1 }).unwrap();
    assert_eq!(held(&chain), [input]);
    chain.at(4, 0);
    work(&chain, NODE, &Work::RequeueUntold { id: 1 }).unwrap();
    assert_eq!(held(&chain), [input]);
    work(&chain, NODE, &Work::Claim { id: 1 }).unwrap();
    chain.at(5, 0);
    work(&chain, NODE, &done(1)).unwrap();
    assert!(held(&chain).is_empty());
}

#[test]
fn a_request_lets_go_of_what_it_names_when_no_node_answers_it() {
    let chain = chain();
    let input = put(&chain, b"input");
    queued(&chain, None, None);
    queued(&chain, Some(3), Some(3));
    ask(&chain, asked(NODE, Delivery::Whole, Some(9)));
    ask(&chain, asked(NODE, Delivery::Whole, None));
    for id in 1..=4 {
        holds(&chain, id, &[input]).unwrap();
    }
    assert_eq!(held(&chain).len(), 4);
    work(&chain, OWNER_KEY, &Work::Withdraw { id: 1 }).unwrap();
    assert_eq!(held(&chain).len(), 3, "withdrawn");
    chain.at(5, 0);
    assert_eq!(held(&chain).len(), 2, "expired unclaimed");
    chain.at(20, 0);
    assert_eq!(held(&chain).len(), 1, "expired at its node");
    work(&chain, NODE, &Work::Lose { id: 4 }).unwrap();
    assert!(held(&chain).is_empty(), "lost by its node");
}

#[test]
fn a_blob_the_network_does_not_hold_is_passed_over() {
    let chain = chain();
    let input = put(&chain, b"input");
    let absent = ::program::blob_id(HashKind::Sha256, "part", b"absent").unwrap();
    queued(&chain, None, None);
    holds(&chain, 1, &[absent, input]).unwrap();
    assert_eq!(held(&chain), [input]);
}
