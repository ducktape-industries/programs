//! A node that declines a request hands it to the next node serving its service, and one that
//! lets a request expire unheard is elected no more until it serves again.
use super::*;

fn node(chain: &MockChain, key: [u8; 32]) -> Option<NodeRow> {
    let asked = Query::Node { key: key.to_vec() };
    let Reply::Node(row) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!()
    };
    row
}

fn declined(service: &str) -> Answer {
    Answer::Declined(format!("this node does not serve {service}"))
}

#[test]
fn a_declined_request_goes_to_the_next_node_serving_it_under_the_same_expiry_from_its_handoff() {
    let chain = chain();
    serve(&chain, ADA, &[HTTP, RELAY]).unwrap();
    serve(&chain, BO, &[RELAY]).unwrap();
    ask(&chain, relay(b"ping"));
    let made = request_row(&chain, 1).expect("the request is open");
    assert_eq!(made.node, ADA.to_vec());
    chain.at(2, 0);
    answer(&chain, ADA, 1, declined(RELAY)).unwrap();
    let handed = request_row(&chain, 1).expect("the request is still open");
    assert_eq!(
        (handed.node.as_slice(), handed.made, handed.expiry),
        (BO.as_slice(), 2, made.expiry)
    );
    assert!(entry(&chain, made.expiry).is_some());
    assert!(assigned(&chain, ADA).is_empty());
    assert_eq!(serving(&chain, RELAY), vec![BO.to_vec()]);
    assert_eq!(node(&chain, ADA).unwrap().services, vec![HTTP.to_owned()]);
    assert!(answers(&chain).is_empty());
    let again = answer(&chain, ADA, 1, Answer::Output(Vec::new())).unwrap_err();
    assert_eq!(again.code, code::UNAUTHORIZED);
    chain.at(3, 0);
    answer(&chain, BO, 1, Answer::Output(b"pong".to_vec())).unwrap();
    let [pong] = answers(&chain).try_into().unwrap();
    assert_eq!(pong.unwrap(), b"pong");
}

#[test]
fn a_declined_request_no_other_node_serves_fails_and_cancels_its_expiry() {
    let chain = chain();
    serve(&chain, ADA, &[RELAY]).unwrap();
    ask(&chain, relay(b""));
    let row = request_row(&chain, 1).expect("the request is open");
    chain.at(2, 0);
    answer(&chain, ADA, 1, declined(RELAY)).unwrap();
    let [refused] = answers(&chain).try_into().unwrap();
    let refused = refused.unwrap_err();
    assert_eq!(
        (refused.code.as_str(), refused.message.as_str()),
        (
            code::WRONG_STATE,
            "node 0101010101010101010101010101010101010101010101010101010101010101 failed request 1: this node does not serve relay"
        )
    );
    assert_eq!(request_row(&chain, 1), None);
    assert_eq!(entry(&chain, row.expiry), None);
    assert!(serving(&chain, RELAY).is_empty());
    assert_eq!(node(&chain, ADA), None);
}

#[test]
fn a_node_that_lets_a_request_expire_unheard_is_elected_no_more_until_it_serves_again() {
    let chain = chain();
    serve(&chain, ADA, &[RELAY]).unwrap();
    serve(&chain, BO, &[RELAY]).unwrap();
    ask(&chain, relay(b""));
    chain.at(2 + DEFAULT_WAIT, 0);
    let [expired] = answers(&chain).try_into().unwrap();
    assert_eq!(expired.unwrap_err().code.as_str(), EXPIRED);
    assert_eq!(serving(&chain, RELAY), vec![BO.to_vec()]);
    assert_eq!(node(&chain, ADA), None);
    ask(&chain, relay(b""));
    ask(&chain, relay(b""));
    let bo: Vec<u64> = assigned(&chain, BO).iter().map(|row| row.id).collect();
    assert_eq!(bo, vec![2, 3]);
    serve(&chain, ADA, &[RELAY]).unwrap();
    assert_eq!(serving(&chain, RELAY), vec![ADA.to_vec(), BO.to_vec()]);
}

#[test]
fn a_node_heard_from_keeps_its_service_when_it_declines_late_or_its_request_expires() {
    let chain = chain();
    serve(&chain, ADA, &[HTTP]).unwrap();
    serve(&chain, BO, &[HTTP]).unwrap();
    stream(&chain, http_request(HTTP, MESSAGES, Vec::new()), Some(3));
    stream(&chain, http_request(HTTP, MESSAGES, Vec::new()), Some(3));
    chain.at(2, 0);
    let first_event = |id: u64| {
        Op::Events(vec![Event {
            id,
            seq: 0,
            data: b"data: one".to_vec(),
        }])
    };
    submit(&chain, &ADA, &first_event(1)).unwrap();
    submit(&chain, &BO, &first_event(2)).unwrap();
    answer(&chain, BO, 2, declined(HTTP)).unwrap();
    chain.at(6, 0);
    let [late, expired] = answers(&chain).try_into().unwrap();
    assert_eq!(late.unwrap_err().code.as_str(), code::WRONG_STATE);
    assert_eq!(expired.unwrap_err().code.as_str(), EXPIRED);
    assert_eq!(serving(&chain, HTTP), vec![ADA.to_vec(), BO.to_vec()]);
}

#[test]
fn a_request_that_left_its_node_less_than_the_default_wait_expires_without_taking_it_off() {
    let chain = chain();
    serve(&chain, ADA, &[RELAY]).unwrap();
    serve(&chain, BO, &[RELAY]).unwrap();
    ask_waiting(&chain, relay(b""), Some(3));
    ask(&chain, relay(b""));
    chain.at(DEFAULT_WAIT, 0);
    answer(&chain, BO, 2, declined(RELAY)).unwrap();
    assert_eq!(request_row(&chain, 2).unwrap().node, ADA.to_vec());
    chain.at(2 + DEFAULT_WAIT, 0);
    let expired = answers(&chain);
    assert_eq!(expired.len(), 2);
    for answer in expired {
        assert_eq!(answer.unwrap_err().code.as_str(), EXPIRED);
    }
    assert_eq!(serving(&chain, RELAY), vec![ADA.to_vec()]);
}

#[test]
fn a_node_that_signed_serve_since_it_got_the_request_keeps_its_service_when_it_expires() {
    let chain = chain();
    serve(&chain, ADA, &[RELAY]).unwrap();
    serve(&chain, BO, &[RELAY]).unwrap();
    ask(&chain, relay(b""));
    chain.at(DEFAULT_WAIT, 0);
    serve(&chain, ADA, &[RELAY]).unwrap();
    chain.at(2 + DEFAULT_WAIT, 0);
    let [expired] = answers(&chain).try_into().unwrap();
    assert_eq!(expired.unwrap_err().code.as_str(), EXPIRED);
    assert_eq!(serving(&chain, RELAY), vec![ADA.to_vec(), BO.to_vec()]);
}
