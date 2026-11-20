//! files-search on a MockChain: a search is kept named to the placed node it asks, answered in
//! place by that node alone and dropped by its own scheduled run, answered or not; a node with no
//! placement, a relative folder and an expiry sent by hand are refused.
use ::program::{Error, MockChain, MockHost, Origin, Scheme};

use ::identity;
use identity_contract::AccountNumber;

use crate::*;

const NODE: [u8; 32] = [7; 32];
const UNPLACED: [u8; 32] = [3; 32];
const OWNER_KEY: &[u8] = b"owner-key";
const ASKER_KEY: &[u8] = b"asker-key";
const FOLDER: &str = "/shared/company/board";

fn user(chain: &MockChain, key: &[u8], name: &str) -> AccountNumber {
    let create = identity::Op::Create {
        name: name.into(),
        scheme: Scheme::Ed25519,
    };
    let made = chain
        .submit(Origin::Signed(key.to_vec()), identity::PROGRAM, &create)
        .unwrap();
    abi::decode(&made).unwrap()
}

fn world() -> (MockChain, AccountNumber) {
    let mut chain = MockChain::founded(MockHost::roles());
    chain.seat::<identity::Identity>(identity::PROGRAM);
    chain.seat::<access::Access>("access");
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<::scheduler::Scheduler>(::scheduler::PROGRAM);
    chain.seat::<halo::Halo>(halo::PROGRAM);
    chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    chain.seat_awaiting::<FilesSearch>(PROGRAM);
    let owner = user(&chain, OWNER_KEY, "Owner");
    let asker = user(&chain, ASKER_KEY, "Asker");
    for node in [NODE, UNPLACED] {
        let register = halo::Op::Register { owner };
        chain
            .submit(Origin::Signed(node.to_vec()), halo::PROGRAM, &register)
            .unwrap();
        let claim = halo::Op::Claim {
            node: node.to_vec(),
        };
        chain
            .submit(Origin::Signed(OWNER_KEY.to_vec()), halo::PROGRAM, &claim)
            .unwrap();
    }
    let place = halo::Op::Place {
        node: NODE.to_vec(),
        program: DEVICE.into(),
        code: abi::BlobId::Sha256([9; 32]),
        grants: Vec::new(),
        folder: None,
        listen: Vec::new(),
    };
    chain
        .submit(Origin::Signed(OWNER_KEY.to_vec()), halo::PROGRAM, &place)
        .unwrap();
    (chain, asker)
}

fn sealed(byte: u8) -> Sealed {
    Sealed {
        wrapped: vec![byte; 4],
        nonce: [byte; 24],
        body: vec![byte; 8],
    }
}

fn search(chain: &MockChain, folder: &str, node: [u8; 32], wait: u64) -> Result<u64, Error> {
    let op = Op::Search {
        folder: folder.into(),
        node: node.to_vec(),
        to: [5; 32],
        query: sealed(1),
        wait: Some(wait),
    };
    let made = chain.submit(Origin::Signed(ASKER_KEY.to_vec()), PROGRAM, &op)?;
    Ok(abi::decode(&made).unwrap())
}

fn pending(chain: &MockChain) -> Vec<Asked> {
    let query = Query::Pending {
        node: NODE.to_vec(),
        page: PageRequest::first(10),
    };
    let Reply::Pending(page) = chain.query(PROGRAM, &query).unwrap() else {
        panic!("Pending answers a page")
    };
    page.items
}

fn kept(chain: &MockChain, id: u64) -> Option<Search> {
    let Reply::Search(kept) = chain.query(PROGRAM, &Query::Search { id }).unwrap() else {
        panic!("Search answers a search")
    };
    kept
}

fn answer(chain: &MockChain, key: &[u8], id: u64) -> Result<Vec<u8>, Error> {
    let op = Op::Answer {
        id,
        answer: Answer::Hits(sealed(2)),
    };
    chain.submit(Origin::Signed(key.to_vec()), PROGRAM, &op)
}

#[test]
fn a_search_waits_on_its_node_is_answered_there_alone_and_drops_when_its_wait_runs_out() {
    let (chain, asker) = world();
    let id = search(&chain, FOLDER, NODE, 4).unwrap();
    let [asked] = pending(&chain).try_into().unwrap();
    assert_eq!(
        (asked.id, asked.asker, asked.folder.as_str()),
        (id, asker, FOLDER)
    );
    assert_eq!(asked.expires, asked.asked + 4);
    assert_eq!(kept(&chain, id), Some(Search::Pending(asked.clone())));
    chain.at(asked.asked + 1, 0);
    let foreign = answer(&chain, &UNPLACED, id).unwrap_err();
    assert!(foreign.message.contains("is named to node"), "{foreign:?}");
    answer(&chain, &NODE, id).unwrap();
    assert!(pending(&chain).is_empty());
    let answered = Search::Answered {
        asker,
        answer: Answer::Hits(sealed(2)),
    };
    assert_eq!(kept(&chain, id), Some(answered));
    assert!(
        answer(&chain, &NODE, id).is_err(),
        "a search is answered once"
    );
    chain.at(asked.expires + 1, 0);
    assert_eq!(
        kept(&chain, id),
        None,
        "an answered search drops at its expiry"
    );
    let unanswered = search(&chain, FOLDER, NODE, 2).unwrap();
    chain.at(asked.expires + 4, 0);
    assert_eq!(kept(&chain, unanswered), None);
    assert!(pending(&chain).is_empty(), "an unanswered one drops too");
}

#[test]
fn a_node_with_no_placement_a_relative_folder_and_a_hand_sent_expiry_are_refused() {
    let (chain, _) = world();
    let unplaced = search(&chain, FOLDER, UNPLACED, 4).unwrap_err();
    assert!(
        unplaced.message.contains("no files placement"),
        "{unplaced:?}"
    );
    let relative = search(&chain, "company/board", NODE, 4).unwrap_err();
    assert!(relative.message.contains("absolute"), "{relative:?}");
    let id = search(&chain, FOLDER, NODE, 4).unwrap();
    let expire = Op::Expire { id };
    let by_hand = chain.submit(Origin::Signed(ASKER_KEY.to_vec()), PROGRAM, &expire);
    assert!(by_hand.is_err());
    assert_eq!(pending(&chain).len(), 1);
}
