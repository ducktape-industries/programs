use ::program::{BlobId, HashKind};
use identity_contract::{Being, Standing};

use super::*;

fn linked() -> MockChain {
    let chain = chain();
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
        .query(::identity::PROGRAM, &::identity::Query::HomeCard { number })
        .unwrap()
    {
        ::identity::Reply::HomeCard(card) => card,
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

fn being_of(chain: &MockChain, number: AccountNumber) -> Option<Being> {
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
    assert_eq!(committed, Some(abi::encode(&READS_CARDS)));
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

const FOREIGN_ONE: AccountNumber = identity_contract::FOREIGN | 1;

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
    let agent = Being::Agent {
        standing: Standing::Active,
    };
    let cards = vec![
        (SENDER, card("chief", None, Being::Person)),
        (SENDER + 1, card("ada", None, agent)),
    ];
    let built = carded_epoch(cards.clone());
    header(&chain, &built).unwrap();
    deliver_carded(&chain, &built, cards).unwrap();
    let sender = foreign(&chain, SENDER).expect("the sender was issued by its card");
    assert_eq!(being_of(&chain, sender), Some(Being::Person));
    let about = foreign(&chain, SENDER + 1).expect("a carried card issues its account");
    assert_eq!(being_of(&chain, about), Some(agent));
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
