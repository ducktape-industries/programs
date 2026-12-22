//! A node that answers nothing gets no more while its request is open, and one that lost egress's
//! placement is elected no more and what it held expires.
use super::*;

#[test]
fn a_silent_node_is_given_no_more_until_its_request_expires_and_none_once_unplaced() {
    let chain = chain();
    runs_egress(&chain, ADA);
    runs_egress(&chain, BO);
    ask(&chain, relay(b""));
    assert_eq!(request_row(&chain, 1).unwrap().node, ADA.to_vec());
    for id in 2..6 {
        ask(&chain, relay(b""));
        chain.at(id, 0);
        assert_eq!(request_row(&chain, id).unwrap().node, BO.to_vec());
        answer(&chain, BO, id, Answer::Output(Vec::new())).unwrap();
    }
    assert_eq!(
        assigned(&chain, ADA).len(),
        1,
        "the silent node got no more"
    );
    chain.at(2 + DEFAULT_WAIT, 0);
    ask(&chain, relay(b""));
    assert_eq!(request_row(&chain, 6).unwrap().node, ADA.to_vec());
    unplace(&chain, 0);
    ask(&chain, relay(b""));
    assert_eq!(request_row(&chain, 7).unwrap().node, BO.to_vec());
}

#[test]
fn a_node_that_left_is_elected_no_more_and_what_it_held_expires() {
    let chain = chain();
    runs_egress(&chain, ADA);
    for _ in 0..3 {
        ask(&chain, relay(b""));
    }
    assert_eq!(assigned(&chain, ADA).len(), 3);
    unplace(&chain, 0);
    assert!(serving(&chain, RELAY).is_empty());
    ask(&chain, relay(b""));
    chain.at(2 + DEFAULT_WAIT, 0);
    let codes: Vec<String> = (answers(&chain).into_iter())
        .map(|answer| answer.unwrap_err().code.as_str().to_owned())
        .collect();
    assert_eq!(codes, [code::NOT_FOUND, EXPIRED, EXPIRED, EXPIRED]);
}
