use crate::state::OUTBOX;

use super::*;

fn send(chain: &MockChain, op: Vec<u8>) -> Result<Vec<u8>, Error> {
    let send = Op::Send {
        to: LINK,
        port: PORT.into(),
        op,
        deadline: Some(9_000),
    };
    submit(chain, USER, &send)
}

#[test]
fn send_commits_the_packet_at_its_commitment_key_and_returns_its_seq() {
    let chain = chain();
    open(&chain, &[1, 2, 3, 4]);
    chain.at(3, 2_000);
    let op = abi::encode(&Note::Post("hello".into()));
    let seq: u64 = abi::decode(&send(&chain, op.clone()).unwrap()).unwrap();
    assert_eq!(seq, 1);
    let expected = Packet {
        source: LINK,
        destination: THERE_LINK,
        seq: 1,
        from: ALICE,
        name: "alice".into(),
        via: None,
        port: PORT.into(),
        op,
        sent: 2_000,
        deadline: Some(9_000),
    };
    assert_eq!(OUTBOX.key(&(LINK, 1u64)), commitment_key(LINK, 1));
    let committed = chain
        .host(PROGRAM)
        .query(chain.env(PROGRAM))
        .get(commitment_key(LINK, 1));
    assert_eq!(committed, Some(abi::encode(&expected)));
    assert_eq!(outbound(&chain, LINK, 0), [expected]);
    assert_eq!(status_of(&chain, LINK, 1), Some(Status::Pending));
    let next: u64 = abi::decode(&send(&chain, Vec::new()).unwrap()).unwrap();
    assert_eq!(next, 2);
    assert_eq!(link_of(&chain, LINK).map(|link| link.next_out), Some(3));
    let after: Vec<u64> = outbound(&chain, LINK, 1).iter().map(|p| p.seq).collect();
    assert_eq!(after, [2]);
}

#[test]
fn a_packet_past_the_links_max_packet_is_refused_with_capacity() {
    let chain = chain();
    open(&chain, &[1, 2, 3, 4]);
    let empty = Packet {
        source: LINK,
        destination: THERE_LINK,
        seq: 1,
        from: ALICE,
        name: "alice".into(),
        via: None,
        port: PORT.into(),
        op: Vec::new(),
        sent: 0,
        deadline: Some(9_000),
    };
    let bound = max_packet(THERE_NAME);
    assert_eq!(bound, max_packet("") - THERE_NAME.len());
    let room = bound - abi::encode(&empty).len();
    assert_eq!(code_of(send(&chain, vec![7; room + 1])), code::CAPACITY);
    assert!(outbound(&chain, LINK, 0).is_empty());
    send(&chain, vec![7; room]).unwrap();
    assert_eq!(abi::encode(&outbound(&chain, LINK, 0)[0]).len(), bound);
}

#[test]
fn a_send_names_a_link() {
    let chain = chain();
    assert_eq!(code_of(send(&chain, Vec::new())), code::NOT_FOUND);
}

#[test]
fn a_link_not_confirmed_yet_sends_nothing() {
    let chain = chain();
    vote(&chain, &opening(&[1, 2, 3, 4], None)).unwrap();
    assert_eq!(code_of(send(&chain, Vec::new())), code::NOT_YET);
    assert!(outbound(&chain, LINK, 0).is_empty());
}
