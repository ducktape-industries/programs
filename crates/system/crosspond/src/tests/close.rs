use super::join::relay;
use super::*;

fn sent(chain: &MockChain, text: &str) -> u64 {
    let send = Op::Send {
        to: LINK,
        port: PORT.into(),
        op: abi::encode(&Note::Post(text.into())),
        deadline: None,
    };
    abi::decode(&submit(chain, USER, &send).unwrap()).unwrap()
}

fn sent_for(chain: &MockChain, text: &str) -> u64 {
    let send = Op::SendFor {
        to: LINK,
        port: PORT.into(),
        op: abi::encode(&Note::Post(text.into())),
        deadline: None,
        account: ALICE,
        told: Some(vec![2]),
    };
    let sent = chain
        .submit(Origin::Program(BOARD.into()), PROGRAM, &send)
        .unwrap();
    abi::decode(&sent).unwrap()
}

fn close(chain: &MockChain) {
    vote(chain, &Op::Close { link: LINK }).unwrap();
}

fn owed(chain: &MockChain) -> Vec<u64> {
    outbound(chain, LINK, 0)
        .iter()
        .map(|packet| packet.seq)
        .collect()
}

fn told(chain: &MockChain) -> Vec<String> {
    posts(chain).into_iter().map(|(_, text)| text).collect()
}

#[test]
fn closing_a_link_ends_every_packet_it_owes_and_tells_each_sender_once() {
    let chain = chain();
    open(&chain, &[1, 2, 3, 4]);
    let seqs: Vec<u64> = ["one", "two", "three"]
        .iter()
        .map(|text| sent_for(&chain, text))
        .collect();
    close(&chain);
    assert!(owed(&chain).is_empty());
    for seq in &seqs {
        assert_eq!(status_of(&chain, LINK, *seq), Some(Status::Closed));
    }
    let each_once = [
        "delivered 1 false",
        "delivered 2 false",
        "delivered 3 false",
    ];
    assert_eq!(told(&chain), each_once);
    assert!(link_of(&chain, LINK).is_some_and(|link| link.closed));
    close(&chain);
    assert_eq!(told(&chain), each_once);
}

#[test]
fn a_close_ends_one_page_of_packets_and_the_next_close_ends_the_rest() {
    let chain = chain();
    open(&chain, &[1, 2, 3, 4]);
    let page = u64::from(MAX_PAGE);
    let page_len = usize::try_from(MAX_PAGE).unwrap();
    for n in 0..page + 2 {
        sent_for(&chain, &format!("note {n}"));
    }
    close(&chain);
    assert_eq!(owed(&chain), [page + 1, page + 2]);
    assert_eq!(status_of(&chain, LINK, page), Some(Status::Closed));
    assert_eq!(status_of(&chain, LINK, page + 1), Some(Status::Pending));
    assert_eq!(told(&chain).len(), page_len);
    close(&chain);
    assert!(owed(&chain).is_empty());
    assert_eq!(status_of(&chain, LINK, page + 2), Some(Status::Closed));
    assert_eq!(told(&chain).len(), page_len + 2);
}

#[test]
fn a_closed_link_takes_no_send_and_a_packet_sent_without_told_tells_no_one() {
    let chain = chain();
    open(&chain, &[1, 2, 3, 4]);
    let seq = sent(&chain, "one");
    close(&chain);
    assert_eq!(status_of(&chain, LINK, seq), Some(Status::Closed));
    assert!(told(&chain).is_empty());
    let send = Op::Send {
        to: LINK,
        port: PORT.into(),
        op: abi::encode(&Note::Post("two".into())),
        deadline: None,
    };
    assert_eq!(code_of(submit(&chain, USER, &send)), code::WRONG_STATE);
    assert!(owed(&chain).is_empty());
}

#[test]
fn outbound_answers_a_page_at_a_time_and_the_relay_reads_the_same_pages() {
    let chain = chain();
    open(&chain, &[1, 2, 3, 4]);
    for text in ["one", "two", "three", "four", "five"] {
        sent(&chain, text);
    }
    let relay = relay(&chain);
    let ctx = relay.query(MockHost::env("relay"));
    let pages = [
        (0, Some(2), vec![1, 2], Some(2)),
        (2, Some(2), vec![3, 4], Some(4)),
        (4, Some(2), vec![5], None),
        (0, None, vec![1, 2, 3, 4, 5], None),
        (0, Some(0), vec![1], Some(1)),
    ];
    for (after, limit, seqs, next) in pages {
        let (asked, asked_next) = outbound_page(&chain, LINK, after, limit);
        let asked: Vec<u64> = asked.iter().map(|packet| packet.seq).collect();
        assert_eq!(
            (asked, asked_next),
            (seqs.clone(), next),
            "{after} {limit:?}"
        );
        let (read, read_next) = crate::placed::outbound(&ctx, PROGRAM, LINK, after, limit).unwrap();
        let read: Vec<u64> = read.iter().map(|packet| packet.seq).collect();
        assert_eq!((read, read_next), (seqs, next), "placed {after} {limit:?}");
    }
}
