//! A linked network that is newer than this one: rows with a field, a kind or a whole row added
//! since are taken by what this build knows of them, and carried and settled in their own bytes.
use abi::open::Open;
use identity_contract::Crossing;

use super::*;

fn linked() -> MockChain {
    let chain = chain();
    open(&chain, &[1, 2, 3, 4]);
    open_port(&chain, PORT, vec![LINK]);
    chain
}

fn proving(stood: Vec<(Vec<u8>, Vec<u8>)>) -> Rows {
    let epoch = Epoch {
        rows: stood.clone(),
        ..Epoch::seated(&[1, 2, 3, 4], Vec::new())
    };
    let built = there(vec![epoch]).pop().expect("one epoch was built");
    let rows = stood
        .into_iter()
        .zip(built.rows)
        .map(|((key, value), proof)| Row { key, value, proof })
        .collect();
    Rows {
        height: built.height,
        header: Some(built.header),
        rows,
    }
}

fn take(chain: &MockChain, rows: Rows) -> Result<Vec<u8>, Error> {
    submit(chain, STRANGER, &Op::Rows { link: LINK, rows })
}

fn grown<T: borsh::BorshSerialize>(value: &T) -> Vec<u8> {
    let mut bytes = abi::encode(value);
    bytes.extend([9, 9]);
    bytes
}

#[test]
fn a_packet_with_a_field_added_since_runs_and_its_ack_settles_the_bytes_it_came_in() {
    let chain = linked();
    let sent = grown(&post(1));
    let rows = proving(vec![(commitment_key(THERE_LINK, 1), sent.clone())]);
    take(&chain, rows).unwrap();
    let ran: Vec<String> = posts(&chain).into_iter().map(|(_, post)| post).collect();
    assert_eq!(ran, ["post 1"]);
    let settled = settled_row(&chain, LINK, 1).expect("the packet settled");
    assert_eq!(settled.packet, sha256(&sent));
}

#[test]
fn a_row_of_a_kind_added_since_is_passed_over_and_the_rows_beside_it_are_taken() {
    let chain = linked();
    let mut rows = proving(vec![
        (b"tomorrow/1".to_vec(), vec![1, 2, 3]),
        (commitment_key(THERE_LINK, 1), abi::encode(&post(1))),
    ]);
    rows.rows[0].value = vec![4];
    take(&chain, rows).unwrap();
    assert_eq!(posts(&chain).len(), 1);
}

#[test]
fn a_card_of_a_kind_added_since_names_its_account_and_is_kept_in_the_bytes_it_came_in() {
    let chain = linked();
    let card = Crossing {
        name: "tomorrow".into(),
        avatar: None,
        updated_at: 50,
        nature: Open::carried(vec![200, 1]),
        keys: Default::default(),
    };
    let card: Open<Crossing> = Open::carried(grown(&card));
    let people: People = vec![(SENDER, card.clone())];
    let rows = proving(vec![
        (commitment_key(THERE_LINK, 1), abi::encode(&post(1))),
        (people_key(THERE_LINK, 1), abi::encode(&people)),
    ]);
    take(&chain, rows).unwrap();
    let number = foreign(&chain, SENDER).expect("the card issued its account");
    let asked = |query| {
        let reply: ::identity::Reply = chain.query(::identity::PROGRAM, &query).unwrap();
        reply
    };
    assert_eq!(
        asked(::identity::Query::Crossing { number }),
        ::identity::Reply::Crossing(Some(card))
    );
    assert_eq!(
        asked(::identity::Query::Being { number }),
        ::identity::Reply::Being(None)
    );
    let ::identity::Reply::Profile(profile) = asked(::identity::Query::Profile { number }) else {
        panic!("identity answered another reply");
    };
    assert_eq!(profile.map(|profile| profile.name), Some("tomorrow".into()));
}

#[test]
fn what_the_other_network_reads_and_where_it_meets_are_taken_of_rows_that_have_grown() {
    let chain = linked();
    let meeting = Coordinators {
        sequence: 3,
        list: Vec::new(),
    };
    let rows = proving(vec![
        (reads_key(), grown(&2u8)),
        (meeting_key(), grown(&meeting)),
    ]);
    take(&chain, rows).unwrap();
    let reads = ask(
        &chain,
        &Query::PeerReads { link: LINK },
        |reply| match reply {
            Reply::PeerReads(level) => Some(level),
            _ => None,
        },
    );
    assert_eq!(reads, Some(2));
    let meets = ask(&chain, &Query::Meets { link: LINK }, |reply| match reply {
        Reply::Meeting(meeting) => Some(meeting),
        _ => None,
    });
    assert_eq!(meets, Some(meeting));
}

#[test]
fn of_more_computers_than_a_page_the_first_are_kept_and_what_came_beside_them_lands() {
    let chain = linked();
    let halos: Vec<Relay> = (0..=crate::MAX_PAGE)
        .map(|at| relay(u8::try_from(at).unwrap(), "halo.there.example:9100"))
        .collect();
    let meeting = Coordinators {
        sequence: 3,
        list: (0..=abi::role::halo::MAX_PAGE)
            .map(|at| Coordinator {
                key: vec![4; 32],
                at: format!("relay{at}.there.example:9100"),
            })
            .collect(),
    };
    let rows = proving(vec![
        (commitment_key(THERE_LINK, 1), abi::encode(&post(1))),
        (halos_key(), abi::encode(&halos)),
        (meeting_key(), abi::encode(&meeting)),
    ]);
    take(&chain, rows).unwrap();
    assert_eq!(posts(&chain).len(), 1);
    let relays = ask(
        &chain,
        &Query::Relays {
            after: None,
            limit: None,
        },
        |reply| match reply {
            Reply::Relays { relays, .. } => Some(relays),
            _ => None,
        },
    );
    let kept = halos[..crate::MAX_PAGE as usize].to_vec();
    assert_eq!(relays, vec![(LINK, kept)]);
    let meets = ask(&chain, &Query::Meets { link: LINK }, |reply| match reply {
        Reply::Meeting(meeting) => Some(meeting),
        _ => None,
    });
    let kept = Coordinators {
        sequence: 3,
        list: meeting.list[..abi::role::halo::MAX_PAGE as usize].to_vec(),
    };
    assert_eq!(meets, Some(kept));
}

#[test]
fn an_end_says_what_it_reads_once_the_other_does_and_not_for_every_row_it_takes() {
    let said_after = |key: Vec<u8>, value: Vec<u8>| {
        let chain = linked();
        take(&chain, proving(vec![(key, value)])).unwrap();
        chain
            .host(PROGRAM)
            .query(chain.env(PROGRAM))
            .get(reads_key())
    };
    let meeting = Coordinators {
        sequence: 3,
        list: Vec::new(),
    };
    assert_eq!(said_after(meeting_key(), abi::encode(&meeting)), None);
    let theirs = abi::encode(&READS_CARDS);
    let ours = abi::encode(&READS_CHANGES);
    assert_eq!(said_after(reads_key(), theirs), Some(ours));
}

#[test]
fn a_row_whose_bytes_are_not_the_proven_ones_is_refused() {
    let chain = linked();
    let mut rows = proving(vec![(commitment_key(THERE_LINK, 1), grown(&post(1)))]);
    rows.rows[0].value = abi::encode(&post(1));
    assert_eq!(code_of(take(&chain, rows)), code::INVALID_INPUT);
    assert!(posts(&chain).is_empty());
}

fn stand(chain: &MockChain, key: Vec<u8>, value: Vec<u8>) {
    let host = chain.host(PROGRAM);
    host.borrow_mut().state.insert(key, value);
}

fn sent_in(format: [u8; 32]) -> MockChain {
    let chain = linked();
    let rows = proving(vec![(reads_key(), abi::encode(&2u8))]);
    take(&chain, rows).unwrap();
    let letters = crate::Letters {
        known: vec![format],
        met: Some(format),
    };
    let key = crate::state::LETTERS.key(&LINK);
    stand(&chain, key, abi::encode(&letters));
    send(&chain);
    chain
}

fn send(chain: &MockChain) {
    let send = Op::Send {
        to: LINK,
        port: PORT.into(),
        op: Vec::new(),
        deadline: None,
    };
    submit(chain, USER, &send).unwrap();
}

#[test]
fn a_packet_whose_letters_carry_rows_goes_with_each_card_as_identity_wrote_it() {
    let chain = sent_in([9; 32]);
    let wrote = raw(&chain, &people_key(LINK, 1)).expect("the packet has its people row");
    let people: People = abi::decode(&wrote).unwrap();
    let card = match chain
        .query(
            ::identity::PROGRAM,
            &::identity::Query::Crossing { number: ALICE },
        )
        .unwrap()
    {
        ::identity::Reply::Crossing(card) => card.expect("alice has a card"),
        other => panic!("identity answered {other:?}"),
    };
    assert_eq!(people, [(ALICE, card)]);
    assert_eq!(raw(&chain, &cards_key(LINK, 1)), None);
}

#[test]
fn a_packet_whose_letters_carry_no_rows_goes_with_its_cards_whatever_the_other_end_reads() {
    let [.., newest_without] = crate::BEFORE_ROWS;
    let chain = sent_in(newest_without);
    assert_eq!(raw(&chain, &people_key(LINK, 1)), None);
    let wrote = raw(&chain, &cards_key(LINK, 1)).expect("the packet has its cards row");
    let cards: crate::Cards = abi::decode(&wrote).unwrap();
    let named: Vec<u64> = cards.iter().map(|(account, _)| *account).collect();
    assert_eq!(named, [ALICE]);
}

#[test]
fn a_packet_is_settled_by_the_bytes_it_stands_in_here() {
    let chain = linked();
    send(&chain);
    chain.at(3, 0);
    let key = crate::state::OUTBOX.key(&(LINK, 1u64));
    let mut stood = raw(&chain, &key).expect("the packet is owed");
    let packet: Packet = abi::decode(&stood).unwrap();
    stood.extend([9, 9]);
    stand(&chain, key, stood.clone());
    let settled = Settled {
        packet: sha256(&stood),
        ..settled_of(&packet, Ok(b"posted".to_vec()))
    };
    let epoch = Epoch {
        acks: vec![settled],
        ..Epoch::seated(&[1, 2, 3, 4], Vec::new())
    };
    let built = there(vec![epoch]).pop().expect("one epoch was built");
    ack(&chain, acked(1, Some(&built.header), built.acks)).unwrap();
    let done = Status::Done(Ok(b"posted".to_vec()));
    assert_eq!(status_of(&chain, LINK, 1), Some(done));
}
