//! A node that lost egress's placement answers nothing more, and its open requests end.
use super::*;

fn lost(chain: &MockChain, key: [u8; 32], limit: u64) -> bool {
    let node = key.to_vec();
    let left = submit(chain, &STRANGER, &Op::Lost { node, limit }).unwrap();
    abi::decode(&left).unwrap()
}

#[test]
fn a_node_with_a_request_open_is_passed_over_while_another_has_fewer() {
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
}

#[test]
fn a_node_that_left_answers_nothing_and_its_requests_end_lost_a_page_at_a_time() {
    let chain = chain();
    runs_egress(&chain, ADA);
    for _ in 0..3 {
        ask(&chain, relay(b""));
    }
    assert!(!lost(&chain, ADA, 10), "a placed node loses nothing");
    assert_eq!(assigned(&chain, ADA).len(), 3);
    unplace(&chain, 0);
    ask(&chain, relay(b""));
    assert_eq!(answers(&chain).len(), 1, "no node holds the placement");
    assert!(lost(&chain, ADA, 2));
    assert!(!lost(&chain, ADA, 2));
    assert!(serving(&chain, RELAY).is_empty());
    let codes: Vec<String> = (answers(&chain).into_iter())
        .map(|answer| answer.unwrap_err().code.as_str().to_owned())
        .collect();
    assert_eq!(codes, [code::NOT_FOUND, NODE_LOST, NODE_LOST, NODE_LOST]);
}

#[test]
fn halo_tells_egress_of_a_node_that_stopped_running_it_with_no_node_left_to_say_so() {
    let chain = chain();
    submit(&chain, &STRANGER, &Op::Hear).unwrap();
    runs_egress(&chain, ADA);
    ask(&chain, relay(b""));
    unplace(&chain, 0);
    assert_eq!(assigned(&chain, ADA).len(), 1);
    let env = chain.env(PROGRAM);
    chain.at(env.height + 2, env.time);
    let [ended] = answers(&chain).try_into().unwrap();
    assert_eq!(ended.unwrap_err().code.as_str(), NODE_LOST);
    assert!(serving(&chain, RELAY).is_empty());
}
