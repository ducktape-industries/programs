use super::*;

fn send(chain: &MockChain, text: &str) -> u64 {
    let send = Op::Send {
        to: LINK,
        port: PORT.into(),
        op: abi::encode(&Note::Post(text.into())),
        deadline: None,
    };
    abi::decode(&submit(chain, USER, &send).unwrap()).unwrap()
}

fn owing(texts: &[&str]) -> (MockChain, Vec<Packet>) {
    let chain = chain();
    open(&chain, &[1, 2, 3, 4]);
    for text in texts {
        send(&chain, text);
    }
    chain.at(3, 0);
    let owed = outbound(&chain, LINK, 0);
    (chain, owed)
}

fn acking(acks: Vec<Settled>) -> Epoch {
    Epoch {
        acks,
        ..Epoch::seated(&[1, 2, 3, 4], Vec::new())
    }
}

fn one(epoch: Epoch) -> Built {
    there(vec![epoch]).pop().expect("one epoch was built")
}

fn posted(packet: &Packet) -> Settled {
    settled_of(packet, Ok(b"posted".to_vec()))
}

fn owed_still(chain: &MockChain, seqs: &[u64]) {
    let owed: Vec<u64> = outbound(chain, LINK, 0).iter().map(|p| p.seq).collect();
    assert_eq!(owed, seqs);
    for seq in seqs {
        assert_eq!(status_of(chain, LINK, *seq), Some(Status::Pending));
    }
}

fn refused(answer: Result<Vec<u8>, Error>) -> String {
    answer.expect_err("the frame was refused whole").message
}

fn low_rows(chain: &MockChain) -> Vec<u64> {
    (1..=8)
        .filter(|n| raw(chain, &low_key(LINK, *n)).is_some())
        .collect()
}

fn sent_for(chain: &MockChain, told: Vec<u8>) -> Vec<Packet> {
    let send = Op::SendFor {
        to: LINK,
        port: PORT.into(),
        op: abi::encode(&Note::Post("hi".into())),
        deadline: None,
        account: ALICE,
        told: Some(told),
    };
    chain
        .submit(Origin::Program(BOARD.into()), PROGRAM, &send)
        .unwrap();
    chain.at(3, 0);
    outbound(chain, LINK, 0)
}

#[test]
fn a_proven_ack_settles_its_packet_exactly_once() {
    let (chain, owed) = owing(&["one", "two"]);
    spoken_for(&chain);
    let built = one(acking(vec![posted(&owed[0])]));
    ack(&chain, acked(1, Some(&built.header), built.acks.clone())).unwrap();
    let done = Status::Done(Ok(b"posted".to_vec()));
    assert_eq!(status_of(&chain, LINK, 1), Some(done.clone()));
    owed_still(&chain, &[2]);
    assert_eq!(
        link_of(&chain, LINK).and_then(|link| link.header),
        Some(opening_of(1))
    );
    ack(&chain, acked(1, None, built.acks)).unwrap();
    assert_eq!(status_of(&chain, LINK, 1), Some(done));
    owed_still(&chain, &[2]);
    assert_eq!(link_of(&chain, LINK).and_then(|link| link.refused), None);
}

#[test]
fn an_ack_sends_the_told_op_to_the_program_that_sent_the_packet_with_its_delivery() {
    let chain = chain();
    open(&chain, &[1, 2, 3, 4]);
    let owed = sent_for(&chain, vec![2]);
    let built = one(acking(vec![posted(&owed[0])]));
    ack(&chain, acked(1, Some(&built.header), built.acks.clone())).unwrap();
    let texts: Vec<String> = posts(&chain).into_iter().map(|(_, text)| text).collect();
    assert_eq!(texts, ["delivered 1 true"]);
    ack(&chain, acked(1, None, built.acks)).unwrap();
    assert_eq!(posts(&chain).len(), 1);
}

#[test]
fn a_told_op_its_program_refuses_leaves_the_ack_standing() {
    let chain = chain();
    open(&chain, &[1, 2, 3, 4]);
    let owed = sent_for(&chain, vec![1]);
    let built = one(acking(vec![posted(&owed[0])]));
    ack(&chain, acked(1, Some(&built.header), built.acks)).unwrap();
    let done = Status::Done(Ok(b"posted".to_vec()));
    assert_eq!(status_of(&chain, LINK, 1), Some(done));
    assert!(posts(&chain).is_empty());
}

#[test]
fn an_ack_for_a_packet_never_delivered_is_refused_and_the_packet_stays_owed() {
    let (chain, owed) = owing(&["one"]);
    let built = one(acking(Vec::new()));
    let forged = ProvenAck {
        settled: posted(&owed[0]),
        proof: built.header.validators_proof.clone(),
    };
    let why = refused(ack(&chain, acked(1, Some(&built.header), vec![forged])));
    owed_still(&chain, &[1]);
    assert!(why.contains("does not hold"), "{why}");
}

#[test]
fn an_ack_whose_result_was_flipped_is_refused_and_the_genuine_one_lands() {
    let (chain, owed) = owing(&["one"]);
    let built = one(acking(vec![posted(&owed[0])]));
    let mut flipped = built.acks.clone();
    flipped[0].settled.result = Err(abi::Refusal::new(code::UNAUTHORIZED, "no port"));
    refused(ack(&chain, acked(1, Some(&built.header), flipped)));
    owed_still(&chain, &[1]);
    ack(&chain, acked(1, Some(&built.header), built.acks)).unwrap();
    let done = Status::Done(Ok(b"posted".to_vec()));
    assert_eq!(status_of(&chain, LINK, 1), Some(done));
    assert!(outbound(&chain, LINK, 0).is_empty());
}

#[test]
fn an_ack_proven_under_another_root_is_refused() {
    let (chain, owed) = owing(&["one"]);
    let headed = one(acking(Vec::new()));
    let elsewhere = one(Epoch {
        packets: vec![post(9)],
        ..acking(vec![posted(&owed[0])])
    });
    assert_ne!(headed.header.roots, elsewhere.header.roots);
    let why = refused(ack(&chain, acked(1, Some(&headed.header), elsewhere.acks)));
    owed_still(&chain, &[1]);
    assert!(why.contains("does not hold"), "{why}");
}

#[test]
fn an_ack_at_a_header_the_link_does_not_trust_is_refused() {
    let (chain, owed) = owing(&["one"]);
    let untrusted = one(Epoch {
        acks: vec![posted(&owed[0])],
        ..Epoch::seated(&[5, 6, 7, 8], Vec::new())
    });
    refused(ack(
        &chain,
        acked(1, Some(&untrusted.header), untrusted.acks.clone()),
    ));
    owed_still(&chain, &[1]);
    assert_eq!(link_of(&chain, LINK).and_then(|link| link.header), None);
    let mut forged = one(acking(vec![posted(&owed[0])]));
    let last = forged.header.certificate.len() - 1;
    forged.header.certificate[last] ^= 1;
    refused(ack(&chain, acked(1, Some(&forged.header), forged.acks)));
    owed_still(&chain, &[1]);
    let why = refused(ack(&chain, acked(1, None, untrusted.acks)));
    owed_still(&chain, &[1]);
    assert!(why.contains("holds no header"), "{why}");
}

#[test]
fn a_genuine_settled_row_of_another_packet_or_link_is_refused_as_this_packets_ack() {
    let (chain, owed) = owing(&["one"]);
    let packet = &owed[0];
    let another_packet = Packet {
        op: abi::encode(&Note::Post("another".into())),
        ..packet.clone()
    };
    let taken_elsewhere = Settled {
        destination: THERE_LINK + 1,
        ..posted(packet)
    };
    let sent_elsewhere = Settled {
        source: LINK + 1,
        ..posted(packet)
    };
    let cases = [
        (posted(&another_packet), "another packet"),
        (taken_elsewhere, "other end is"),
        (sent_elsewhere, "sent over link 2, not over link 1"),
        (posted(packet), ""),
    ];
    let built = there(
        cases
            .iter()
            .map(|(settled, _)| acking(vec![settled.clone()]))
            .collect(),
    );
    for ((_, why), (built, epoch)) in cases.iter().zip(built.iter().zip(1u64..)) {
        let [genuine] = &built.acks[..] else {
            panic!("each epoch proves one row");
        };
        let proof = &genuine.proof;
        let key = settled_key(genuine.settled.destination, genuine.settled.seq);
        let root = built.header.roots[1].1.root.0;
        let value = abi::encode(&genuine.settled);
        assert!(state_proof::holds(
            &root,
            proof.location,
            &proof.proof,
            &key,
            &value
        ));
        let one_ack = ack(
            &chain,
            acked(epoch, Some(&built.header), built.acks.clone()),
        );
        if why.is_empty() {
            one_ack.unwrap();
            continue;
        }
        let refusal = refused(one_ack);
        owed_still(&chain, &[1]);
        assert!(refusal.contains(why), "{why}: {refusal}");
    }
    assert!(outbound(&chain, LINK, 0).is_empty());
}

#[test]
fn the_low_water_row_rises_once_each_time_the_lowest_owed_packet_does() {
    let (chain, owed) = owing(&["one", "two", "three"]);
    let built = there(vec![
        acking(vec![posted(&owed[1])]),
        acking(vec![posted(&owed[0])]),
        acking(vec![posted(&owed[2])]),
    ]);
    let answers = built
        .iter()
        .zip(1u64..)
        .map(|(built, epoch)| acked(epoch, Some(&built.header), built.acks.clone()));
    let mut rows = Vec::new();
    for answer_of_epoch in answers {
        ack(&chain, answer_of_epoch).unwrap();
        rows.push(low_rows(&chain));
    }
    assert_eq!(rows, [vec![], vec![3], vec![4]]);
    assert!(outbound(&chain, LINK, 0).is_empty());
}

fn read_to_take_one_ack(backlog: usize) -> u64 {
    let texts = vec!["note"; backlog];
    let (chain, owed) = owing(&texts);
    let built = one(acking(vec![posted(&owed[0])]));
    chain.host(PROGRAM).borrow_mut().work = ::program::Work::default();
    ack(&chain, acked(1, Some(&built.header), built.acks.clone())).unwrap();
    let scanned = chain.host(PROGRAM).borrow().work.scanned;
    assert_eq!(outbound(&chain, LINK, 0).len(), backlog - 1);
    scanned
}

#[test]
fn an_ack_reads_as_much_however_many_packets_still_wait() {
    assert_eq!(read_to_take_one_ack(40), read_to_take_one_ack(4));
}
