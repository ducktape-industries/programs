use ::identity::Standing;
use ::program::{BlobId, HashKind};

use super::*;
use crate::state::{GIVEN, GIVEN_TO};

fn linked() -> MockChain {
    let unchecked = roles()
        .iter()
        .filter(|(role, _)| *role != role::ACCESS)
        .map(|(role, program)| (role.to_owned(), program.clone()))
        .collect();
    let chain = chain_with(unchecked);
    open(&chain, &[1, 2, 3, 4]);
    open_port(&chain, PORT, vec![LINK]);
    chain
}

fn built(epoch: Epoch) -> Built {
    there(vec![epoch]).pop().expect("one epoch was built")
}

fn card(name: &str, avatar: Option<BlobId>, being: Being) -> HomeCard {
    HomeCard {
        name: name.into(),
        avatar,
        updated_at: 50,
        being,
    }
}

fn picture_id(body: &[u8]) -> BlobId {
    let elsewhere = chain();
    let ctx = elsewhere.host(BOARD).exec(elsewhere.env(BOARD));
    ctx.blob_put(HashKind::Sha256, "picture", body.to_vec())
        .unwrap()
}

fn reads_of_peer(chain: &MockChain) -> Option<u8> {
    ask(
        chain,
        &Query::PeerReads { link: LINK },
        |reply| match reply {
            Reply::PeerReads(level) => Some(level),
            _ => None,
        },
    )
}

fn cards_of(chain: &MockChain, seq: u64) -> Option<Cards> {
    ask(
        chain,
        &Query::Cards { to: LINK, seq },
        |reply| match reply {
            Reply::Cards(cards) => Some(cards),
            _ => None,
        },
    )
}

fn home_card(chain: &MockChain, number: AccountNumber) -> Option<HomeCard> {
    match chain
        .query(::identity::PROGRAM, &::identity::Query::Crossing { number })
        .unwrap()
    {
        ::identity::Reply::Crossing(card) => HomeCard::of(card?.read()?),
        other => panic!("identity answered {other:?}"),
    }
}

fn avatar_of(chain: &MockChain, number: AccountNumber) -> Option<BlobId> {
    match chain
        .query(::identity::PROGRAM, &::identity::Query::Get { number })
        .unwrap()
    {
        ::identity::Reply::Account(account) => account.and_then(|account| account.card.avatar),
        other => panic!("identity answered {other:?}"),
    }
}

fn waiting(chain: &MockChain) -> Vec<(AccountNumber, BlobId)> {
    let asked = Query::Waiting {
        link: LINK,
        after: None,
        limit: None,
    };
    ask(chain, &asked, |reply| match reply {
        Reply::Waiting { waiting, .. } => Some(waiting),
        _ => None,
    })
}

fn deliver_pictures(chain: &MockChain, pictures: Vec<Picture>) -> Result<Vec<u8>, Error> {
    let op = Op::DeliverPictures {
        link: LINK,
        pictures,
    };
    submit(chain, STRANGER, &op)
}

fn being_of(chain: &MockChain, number: AccountNumber) -> Option<::identity::Being> {
    match chain
        .query(::identity::PROGRAM, &::identity::Query::Being { number })
        .unwrap()
    {
        ::identity::Reply::Being(being) => being,
        other => panic!("identity answered {other:?}"),
    }
}

fn peer_reads(chain: &MockChain, built: &Built, level: u8) -> Result<Vec<u8>, Error> {
    let op = Op::PeerReads {
        link: LINK,
        height: built.height,
        header: Some(built.header.clone()),
        level,
        proof: built.reads.clone().expect("the epoch wrote its reads row"),
    };
    submit(chain, STRANGER, &op)
}

fn reading(level: u8) -> Built {
    built(Epoch {
        reads: Some(level),
        ..Epoch::seated(&[1, 2, 3, 4], Vec::new())
    })
}

fn send_about(chain: &MockChain, about: Vec<AccountNumber>) -> Result<Vec<u8>, Error> {
    let op = Op::SendAbout {
        to: LINK,
        port: PORT.into(),
        op: abi::encode(&Note::Post("hello".into())),
        deadline: None,
        account: ALICE,
        told: None,
        about,
    };
    chain.submit(Origin::Program(BOARD.into()), PROGRAM, &op)
}

fn carded_epoch(cards: Cards) -> Built {
    built(Epoch {
        cards: vec![(1, cards)],
        ..Epoch::seated(&[1, 2, 3, 4], vec![post(1)])
    })
}

fn deliver_carded(chain: &MockChain, built: &Built, cards: Cards) -> Result<Vec<u8>, Error> {
    let packets = built
        .proven
        .iter()
        .zip(&built.carded)
        .map(|(proven, proof)| Carded {
            proven: proven.clone(),
            cards: cards.clone(),
            proof: proof.clone(),
        })
        .collect();
    let op = Op::DeliverCarded {
        link: LINK,
        height: built.height,
        header: None,
        low: None,
        packets,
    };
    submit(chain, STRANGER, &op)
}

#[test]
fn cards_are_committed_beside_every_packet_before_and_after_the_peer_proves_it_reads_them() {
    let chain = linked();
    send_about(&chain, vec![BOARD_ACCOUNT]).unwrap();
    assert_eq!(reads_of_peer(&chain), None);
    let alice = home_card(&chain, ALICE).expect("alice has a card");
    let board = home_card(&chain, BOARD_ACCOUNT).expect("the board's account has a card");
    assert_eq!(
        cards_of(&chain, 1),
        Some(vec![(ALICE, alice.clone()), (BOARD_ACCOUNT, board.clone())]),
        "a packet sent before its relay learns the peer reads cards still has them"
    );
    let committed = chain
        .host(PROGRAM)
        .query(chain.env(PROGRAM))
        .get(reads_key());
    assert_eq!(committed, Some(abi::encode(&READS_CHANGES)));
    let built = reading(READS_CARDS);
    peer_reads(&chain, &built, READS_CARDS).unwrap();
    assert_eq!(reads_of_peer(&chain), Some(READS_CARDS));
    let about = vec![FOREIGN_ONE, BOARD_ACCOUNT, ALICE];
    send_about(&chain, about).unwrap();
    assert_eq!(
        cards_of(&chain, 2),
        Some(vec![(ALICE, alice), (BOARD_ACCOUNT, board)])
    );
}

const FOREIGN_ONE: AccountNumber = ::identity::FOREIGN | 1;

#[test]
fn a_proof_of_another_level_takes_nothing() {
    let chain = linked();
    let built = reading(READS_CARDS);
    assert_eq!(code_of(peer_reads(&chain, &built, 2)), code::INVALID_INPUT);
    assert_eq!(reads_of_peer(&chain), None);
}

#[test]
fn a_carded_packet_issues_its_sender_by_its_card_and_takes_every_card_it_carries() {
    let chain = linked();
    let standing = Standing::Active;
    let cards = vec![
        (SENDER, card("chief", None, Being::Person)),
        (SENDER + 1, card("ada", None, Being::Agent { standing })),
    ];
    let built = carded_epoch(cards.clone());
    header(&chain, &built).unwrap();
    deliver_carded(&chain, &built, cards).unwrap();
    let sender = foreign(&chain, SENDER).expect("the sender was issued by its card");
    assert_eq!(being_of(&chain, sender), Some(::identity::Being::Person));
    let about = foreign(&chain, SENDER + 1).expect("a carried card issues its account");
    assert_eq!(
        being_of(&chain, about),
        Some(::identity::Being::Agent { standing })
    );
    assert_eq!(
        posts(&chain),
        [(Some(Principal::Account(sender)), "post 1".to_owned())]
    );
}

#[test]
fn a_card_whose_picture_this_network_lacks_is_taken_without_it_and_shows_it_once_the_picture_comes()
{
    let chain = linked();
    let body = b"a picture of chief".to_vec();
    let avatar = picture_id(&body);
    let cards = vec![(SENDER, card("chief", Some(avatar), Being::Person))];
    let built = carded_epoch(cards.clone());
    header(&chain, &built).unwrap();
    deliver_carded(&chain, &built, cards).unwrap();
    let sender = foreign(&chain, SENDER).expect("the packet is taken, its picture or not");
    assert_eq!(
        posts(&chain),
        [(Some(Principal::Account(sender)), "post 1".to_owned())]
    );
    assert_eq!(avatar_of(&chain, sender), None);
    assert_eq!(waiting(&chain), [(SENDER, avatar)]);
    let other = Picture {
        account: SENDER,
        kind: "picture".into(),
        body: b"another picture".to_vec(),
    };
    let mismatched = deliver_pictures(&chain, vec![other]);
    assert_eq!(code_of(mismatched), code::INVALID_INPUT);
    let brought = Picture {
        account: SENDER,
        kind: "picture".into(),
        body,
    };
    deliver_pictures(&chain, vec![brought]).unwrap();
    assert_eq!(avatar_of(&chain, sender), Some(avatar));
    assert!(waiting(&chain).is_empty());
}

#[test]
fn a_picture_no_card_waits_for_is_invalid() {
    let chain = linked();
    let cards = vec![(SENDER, card("chief", None, Being::Person))];
    let built = carded_epoch(cards.clone());
    header(&chain, &built).unwrap();
    deliver_carded(&chain, &built, cards).unwrap();
    let stray = Picture {
        account: SENDER,
        kind: "picture".into(),
        body: b"stray".to_vec(),
    };
    assert_eq!(
        code_of(deliver_pictures(&chain, vec![stray])),
        code::INVALID_INPUT
    );
}

fn given(chain: &MockChain) -> Vec<(AccountNumber, u64)> {
    let host = chain.host(PROGRAM);
    let ctx = host.query(chain.env(PROGRAM));
    let rows = GIVEN.scan(&ctx, GIVEN.prefix_of(&LINK)).unwrap();
    rows.into_iter()
        .map(|((_, account), at)| (account, at))
        .collect()
}

fn given_to(chain: &MockChain, account: AccountNumber) -> usize {
    let host = chain.host(PROGRAM);
    let ctx = host.query(chain.env(PROGRAM));
    let rows = GIVEN_TO.scan(&ctx, GIVEN_TO.prefix_of(&account)).unwrap();
    rows.len()
}

fn told_reads(chain: &MockChain, level: u8) {
    peer_reads(chain, &reading(level), level).unwrap();
}

fn answers(chain: &MockChain, reads: Option<u8>, seq: u64, result: Result<Vec<u8>, abi::Refusal>) {
    let owed = outbound(chain, LINK, seq - 1);
    let first = Epoch {
        reads,
        ..Epoch::seated(&[1, 2, 3, 4], Vec::new())
    };
    let acking = Epoch {
        acks: vec![settled_of(&owed[0], result)],
        ..Epoch::seated(&[1, 2, 3, 4], Vec::new())
    };
    let built = there(vec![first, acking]);
    header(chain, &built[0]).unwrap();
    let acked = acked(2, Some(&built[1].header), built[1].acks.clone());
    ack(chain, acked).unwrap();
}

fn alice_changes(chain: &MockChain) {
    let rename = ::identity::Op::SetName {
        account: ALICE,
        name: "alice l".into(),
    };
    chain.at(opening_of(1) + 1, 700);
    let by = Origin::Signed(USER.to_vec());
    chain.submit(by, ::identity::PROGRAM, &rename).unwrap();
}

fn names_of(chain: &MockChain, seq: u64) -> Vec<(AccountNumber, String)> {
    let cards = cards_of(chain, seq).expect("the packet's cards");
    cards
        .into_iter()
        .map(|(account, card)| (account, card.name))
        .collect()
}

#[test]
fn a_card_is_given_once_the_other_end_took_a_packet_beside_it_and_none_of_it_before() {
    let chain = linked();
    assert_eq!(given(&chain), []);
    told_reads(&chain, READS_CARDS);
    send_about(&chain, vec![BOARD_ACCOUNT]).unwrap();
    assert_eq!(given(&chain), [(BOARD_ACCOUNT, 0), (ALICE, 0)]);
    alice_changes(&chain);
    send_about(&chain, Vec::new()).unwrap();
    answers(&chain, Some(READS_CARDS), 2, Ok(Vec::new()));
    assert_eq!(given(&chain), [(BOARD_ACCOUNT, 0), (ALICE, 700)]);
}

#[test]
fn a_refused_packet_and_an_end_that_reads_no_cards_were_given_none() {
    let refusal = abi::Refusal::new(code::UNAUTHORIZED, "the port is closed");
    for (reads, result) in [(Some(READS_CARDS), Err(refusal)), (None, Ok(Vec::new()))] {
        let chain = linked();
        if let Some(level) = reads {
            told_reads(&chain, level);
        }
        alice_changes(&chain);
        send_about(&chain, Vec::new()).unwrap();
        answers(&chain, reads, 1, result);
        assert_eq!(given(&chain), [(ALICE, 0)]);
    }
}

#[test]
fn a_closed_link_forgets_whose_cards_it_was_given() {
    let chain = linked();
    send_about(&chain, vec![BOARD_ACCOUNT]).unwrap();
    assert_eq!(given_to(&chain, ALICE), 1);
    vote(&chain, &Op::Close { link: LINK }).unwrap();
    assert_eq!((given(&chain).len(), given_to(&chain, ALICE)), (0, 0));
}

#[test]
fn a_changed_card_is_brought_by_itself_to_an_end_that_knows_the_one_before() {
    let chain = linked();
    told_reads(&chain, READS_CHANGES);
    alice_changes(&chain);
    assert!(
        outbound(&chain, LINK, 0).is_empty(),
        "no one there knows alice"
    );
    send_about(&chain, Vec::new()).unwrap();
    let again = ::identity::Op::SetName {
        account: ALICE,
        name: "alice m".into(),
    };
    chain.at(opening_of(1) + 2, 800);
    let by = Origin::Signed(USER.to_vec());
    chain.submit(by, ::identity::PROGRAM, &again).unwrap();
    let brought = outbound(&chain, LINK, 1);
    let [packet] = brought.as_slice() else {
        panic!("one packet brings it: {brought:?}");
    };
    assert_eq!(
        (packet.port.as_str(), packet.from, packet.op.len()),
        (role::CROSSPOND, CROSSPOND_ACCOUNT, 0)
    );
    let cards = [
        (CROSSPOND_ACCOUNT, PROGRAM.to_owned()),
        (ALICE, "alice m".to_owned()),
    ];
    assert_eq!(names_of(&chain, 2), cards);
    answers(&chain, Some(READS_CHANGES), 2, Ok(Vec::new()));
    let bring = Op::BringCard {
        account: ALICE,
        after: None,
    };
    submit(&chain, STRANGER, &bring).unwrap();
    assert!(
        outbound(&chain, LINK, 2).is_empty(),
        "it has the newest now"
    );
}

#[test]
fn what_changed_before_an_end_took_changes_is_brought_once_it_does() {
    let chain = linked();
    let [cards, changes] = [READS_CARDS, READS_CHANGES].map(|level| Epoch {
        reads: Some(level),
        ..Epoch::seated(&[1, 2, 3, 4], Vec::new())
    });
    let built = there(vec![cards, changes]);
    peer_reads(&chain, &built[0], READS_CARDS).unwrap();
    send_about(&chain, Vec::new()).unwrap();
    alice_changes(&chain);
    assert!(outbound(&chain, LINK, 1).is_empty());
    peer_reads(&chain, &built[1], READS_CHANGES).unwrap();
    chain.at(chain.env(PROGRAM).height + 2, 900);
    assert_eq!(names_of(&chain, 2)[1], (ALICE, "alice l".to_owned()));
}

#[test]
fn more_changed_cards_than_a_page_are_brought_over_the_blocks_after() {
    let chain = linked();
    told_reads(&chain, READS_CHANGES);
    chain.at(opening_of(1) + 1, 700);
    let many: Vec<AccountNumber> = (0..=crate::MAX_PAGE)
        .map(|n| {
            let key = format!("key-{n}").into_bytes();
            let create = ::identity::Op::Create {
                name: format!("p{n}"),
                scheme: Scheme::Ed25519,
            };
            let by = Origin::Signed(key.clone());
            chain.submit(by, ::identity::PROGRAM, &create).unwrap();
            let asked = ::identity::Query::OfKey { key };
            number_of(&chain, &asked).expect("the account made")
        })
        .collect();
    let host = chain.host(PROGRAM);
    let ctx = host.exec(chain.env(PROGRAM));
    for account in &many {
        GIVEN.put(&ctx, &(LINK, *account), &0);
    }
    let bring = Op::BringCards {
        link: LINK,
        after: None,
    };
    submit(&chain, STRANGER, &bring).unwrap();
    assert_eq!(outbound(&chain, LINK, 0).len(), 1);
    chain.at(chain.env(PROGRAM).height + 2, 900);
    let brought: Vec<AccountNumber> = [1, 2]
        .into_iter()
        .flat_map(|seq| names_of(&chain, seq))
        .map(|(account, _)| account)
        .filter(|account| *account != CROSSPOND_ACCOUNT)
        .collect();
    assert_eq!(brought, many);
}

fn to_itself(seq: u64) -> Packet {
    Packet {
        port: role::CROSSPOND.into(),
        op: Vec::new(),
        ..post(seq)
    }
}

fn renewed(name: &str, avatar: Option<BlobId>) -> HomeCard {
    HomeCard {
        updated_at: 60,
        ..card(name, avatar, Being::Person)
    }
}

fn in_one_letter(chain: &MockChain, packets: Vec<(Packet, Cards)>) {
    let cards: Vec<(u64, Cards)> = packets
        .iter()
        .map(|(packet, cards)| (packet.seq, cards.clone()))
        .collect();
    let epoch = Epoch {
        cards: cards.clone(),
        ..Epoch::seated(
            &[1, 2, 3, 4],
            packets.into_iter().map(|(packet, _)| packet).collect(),
        )
    };
    let built = built(epoch);
    header(chain, &built).unwrap();
    let packets = (built.proven.iter().zip(&built.carded).zip(cards))
        .map(|((proven, proof), (_, cards))| Carded {
            proven: proven.clone(),
            cards,
            proof: proof.clone(),
        })
        .collect();
    let op = Op::DeliverCarded {
        link: LINK,
        height: built.height,
        header: None,
        low: None,
        packets,
    };
    submit(chain, STRANGER, &op).unwrap();
}

#[test]
fn a_packet_to_crosspond_itself_renews_the_accounts_known_here_and_makes_none() {
    let chain = linked();
    let first = vec![(SENDER, card("chief", None, Being::Person))];
    let changed = vec![
        (SENDER, renewed("chief k", None)),
        (SENDER + 1, card("ada", None, Being::Person)),
    ];
    let of = |seq, packet, cards: &Cards| Epoch {
        cards: vec![(seq, cards.clone())],
        ..Epoch::seated(&[1, 2, 3, 4], vec![packet])
    };
    let built = there(vec![of(1, post(1), &first), of(2, to_itself(2), &changed)]);
    for (built, cards) in built.iter().zip([first, changed]) {
        header(&chain, built).unwrap();
        deliver_carded(&chain, built, cards).unwrap();
    }
    let known = foreign(&chain, SENDER).expect("its first packet issued it");
    assert_eq!(home_name(&chain, known), "chief k");
    assert_eq!(foreign(&chain, SENDER + 1), None);
    assert_eq!(posts(&chain).len(), 1, "it runs nothing");
    let taken = receipts(&chain, LINK, 1);
    assert_eq!(taken[0].result, Some(Ok(Vec::new())));
}

#[test]
fn a_change_in_the_letter_that_brings_its_accounts_first_message_is_shown() {
    let chain = linked();
    let [sender, beside, unheard_of] = [SENDER, SENDER + 1, SENDER + 2];
    let first = vec![
        (sender, card("chief", None, Being::Person)),
        (beside, card("ada", None, Being::Person)),
    ];
    let changed = vec![
        (sender, renewed("chief k", None)),
        (beside, renewed("ada l", None)),
        (unheard_of, renewed("bo", None)),
    ];
    in_one_letter(&chain, vec![(post(1), first), (to_itself(2), changed)]);
    for (account, name) in [(sender, "chief k"), (beside, "ada l")] {
        let known = foreign(&chain, account).expect("the first packet brought it");
        assert_eq!(home_name(&chain, known), name);
    }
    assert_eq!(foreign(&chain, unheard_of), None);
}

#[test]
fn a_changed_picture_that_comes_later_makes_no_account_either() {
    let chain = linked();
    let body = b"a picture of ada".to_vec();
    let changed = vec![(SENDER, renewed("ada", Some(picture_id(&body))))];
    in_one_letter(&chain, vec![(to_itself(1), changed)]);
    let brought = Picture {
        account: SENDER,
        kind: "picture".into(),
        body,
    };
    deliver_pictures(&chain, vec![brought]).unwrap();
    assert_eq!(foreign(&chain, SENDER), None);
}

fn home_name(chain: &MockChain, number: AccountNumber) -> String {
    let asked = ::identity::Query::Get { number };
    match chain.query(::identity::PROGRAM, &asked).unwrap() {
        ::identity::Reply::Account(Some(account)) => account.card.name,
        other => panic!("identity answered {other:?}"),
    }
}
