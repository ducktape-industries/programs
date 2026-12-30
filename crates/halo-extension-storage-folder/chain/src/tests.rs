//! The chain side every kind of storage shares, on a MockChain: whose word sets a place and says
//! what was found there, what of its settings is answered, and what blobs hears of it.
use blobs::storage::{Label, REASON, Storage};
use blobs::{Op as Blobs, Query as BlobsQuery, Reply as BlobsReply};
use program::{Error, MockChain, MockHost, Origin, Scheme, code};
use storage_kind::chain::PLACES;

use crate::*;

const NODE: [u8; 32] = [7; 32];
const OWNER: &[u8] = b"owner-key";
const OTHER: &[u8] = b"other-key";
const MINE: Label = [1; 32];

fn signed(key: &[u8]) -> Origin {
    Origin::Signed(key.to_vec())
}

fn user(chain: &MockChain, key: &[u8], name: &str) -> u64 {
    let create = identity::Op::Create {
        name: name.into(),
        scheme: Scheme::Ed25519,
    };
    let made = chain.submit(signed(key), identity::PROGRAM, &create);
    abi::decode(&made.unwrap()).unwrap()
}

fn world() -> MockChain {
    let mut chain = MockChain::founded(MockHost::roles());
    chain.seat::<identity::Identity>(identity::PROGRAM);
    chain.seat::<access::Access>("access");
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<::scheduler::Scheduler>(::scheduler::PROGRAM);
    chain.seat::<halo::Halo>(halo::PROGRAM);
    chain.seat::<blobs::Blobs>(blobs::PROGRAM);
    chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    chain.seat::<programs::Programs>(programs::PROGRAM);
    chain.seat::<StorageFolder>(PROGRAM);
    let owner = user(&chain, OWNER, "Owner");
    user(&chain, OTHER, "Other");
    let register = halo::Op::Register { owner };
    chain
        .submit(signed(&NODE), halo::PROGRAM, &register)
        .unwrap();
    let node = NODE.to_vec();
    chain
        .submit(signed(OWNER), halo::PROGRAM, &halo::Op::Claim { node })
        .unwrap();
    chain
}

fn says(chain: &MockChain, key: &[u8], op: &Op) -> Result<Vec<u8>, Error> {
    chain.submit(signed(key), PROGRAM, op)
}

fn set(folder: Option<&str>) -> Op {
    let folder = folder.map(|folder| (FOLDER.to_owned(), Setting::Plain(folder.into())));
    Op::Set {
        node: NODE.to_vec(),
        settings: folder.into_iter().collect(),
    }
}

fn place(chain: &MockChain) -> Option<Place> {
    let node = NODE.to_vec();
    match chain.query(PROGRAM, &Query::Place { node }).unwrap() {
        Reply::Place(place) => place.map(|place| place.read().unwrap()),
        other => panic!("Place answers Place: {other:?}"),
    }
}

fn state(chain: &MockChain) -> State {
    place(chain).unwrap().state.read().unwrap()
}

fn tried(chain: &MockChain, label: Label, why: Option<&str>) -> Op {
    let ctx = chain.host(PROGRAM).query(MockHost::env(PROGRAM));
    let kept = PLACES.get(&ctx, &NODE.to_vec()).unwrap();
    let kept = kept.expect("a place that is set");
    Op::Tried {
        settings: ctx.sha256(kept.told()),
        label: Some(label),
        why: why.map(str::to_owned),
    }
}

fn voted(chain: &MockChain, op: &Blobs) {
    let vote = Origin::Program("valset".into());
    chain.submit(vote, blobs::PROGRAM, op).unwrap();
}

fn listed(chain: &MockChain) {
    let storage = Storage {
        name: "home".into(),
        label: MINE,
        program: PROGRAM.into(),
        node: NODE.to_vec(),
        lane: LANE.into(),
    };
    voted(chain, &Blobs::List { storage });
}

fn stopped(chain: &MockChain) -> Option<String> {
    match chain.query(blobs::PROGRAM, &BlobsQuery::Storages) {
        Ok(BlobsReply::Storages(network)) => network.read()?.listed()[0].1.clone()?.stopped,
        other => panic!("Storages answers Storages: {other:?}"),
    }
}

#[test]
fn a_nodes_owner_alone_sets_its_place_and_its_key_alone_says_what_it_found() {
    let chain = world();
    let refused = says(&chain, OTHER, &set(Some("files"))).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    says(&chain, OWNER, &set(Some("files"))).unwrap();
    assert_eq!(state(&chain), State::Untried);
    let ask = format!("(account {}) to send this op", place(&chain).unwrap().by);
    assert!(refused.message.ends_with(&ask), "{refused}");
    let found = tried(&chain, MINE, None);
    assert!(says(&chain, OWNER, &found).is_err());
    says(&chain, &NODE, &found).unwrap();
    let now = place(&chain).unwrap();
    assert_eq!((state(&chain), now.label), (State::Works, Some(MINE)));
    let shown = (FOLDER.to_owned(), Some("files".to_owned()));
    assert_eq!(now.settings, [shown]);
}

#[test]
fn its_first_words_and_its_form_agree_that_nothing_is_secret_or_typed_on_a_screen() {
    let tools = <StorageFolder as program::Program>::tools();
    let words = "Nothing of it is secret or typed on a screen: an agent sends Place, Set and List";
    assert!(tools.about.contains(words), "{}", tools.about);
    assert!(Folder::form().asks().iter().all(|field| !field.secret));
}

#[test]
fn a_setting_the_form_does_not_ask_for_is_told_what_it_asks_for() {
    let chain = world();
    let other = Op::Set {
        node: NODE.to_vec(),
        settings: vec![("path".to_owned(), Setting::Plain("files".into()))],
    };
    let refused = says(&chain, OWNER, &other).unwrap_err();
    let asks = "this kind of storage has no path: Form says what it asks for, folder";
    assert_eq!(refused.message, asks);
}

#[test]
fn a_node_nobody_owns_has_no_place_and_says_how_it_gets_an_owner() {
    let chain = world();
    let unowned = Op::Set {
        node: vec![8; 32],
        settings: Vec::new(),
    };
    let refused = says(&chain, OWNER, &unowned).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    assert!(refused.message.contains("nobody owns it"), "{refused}");
}

#[test]
fn a_field_left_out_stays_and_no_settings_at_all_try_the_place_again() {
    let chain = world();
    let refused = says(&chain, OWNER, &set(None)).unwrap_err();
    let unfilled = "Folder is not filled in (settings name it folder)";
    assert_eq!(refused.message, unfilled);
    says(&chain, OWNER, &set(Some("files"))).unwrap();
    let too_long = tried(&chain, MINE, Some(&"x".repeat(REASON + 1)));
    let refused = says(&chain, &NODE, &too_long).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    says(&chain, &NODE, &tried(&chain, MINE, Some("no such folder"))).unwrap();
    let failed = place(&chain).unwrap();
    assert_eq!(state(&chain), State::Fails("no such folder".into()));
    says(&chain, OWNER, &set(None)).unwrap();
    let again = place(&chain).unwrap();
    assert_eq!((state(&chain), again.label), (State::Untried, failed.label));
    assert_eq!(again.settings, failed.settings);
}

#[test]
fn settings_that_changed_meanwhile_or_lead_elsewhere_are_not_what_was_tried() {
    let chain = world();
    says(&chain, OWNER, &set(Some("files"))).unwrap();
    let before = tried(&chain, MINE, None);
    says(&chain, &NODE, &before).unwrap();
    says(&chain, OWNER, &set(Some("other"))).unwrap();
    let refused = says(&chain, &NODE, &before).unwrap_err();
    assert_eq!(refused.code, code::STALE);
    let elsewhere = tried(&chain, [2; 32], None);
    assert!(says(&chain, &NODE, &elsewhere).is_err());
    assert_eq!(state(&chain), State::Untried);
}

#[test]
fn blobs_hears_of_a_listed_place_from_its_node_and_the_vote_takes_it_out_before_it_is_dropped() {
    let chain = world();
    says(&chain, OWNER, &set(Some("files"))).unwrap();
    says(&chain, &NODE, &tried(&chain, MINE, None)).unwrap();
    let stand = Op::Stand {
        label: MINE,
        stopped: Some("the disk is gone".into()),
    };
    assert!(says(&chain, &NODE, &stand).is_err(), "it is not listed yet");
    listed(&chain);
    assert!(
        says(&chain, OWNER, &stand).is_err(),
        "its node speaks for it"
    );
    says(&chain, &NODE, &stand).unwrap();
    assert_eq!(stopped(&chain), Some("the disk is gone".into()));

    let node = NODE.to_vec();
    let refused = says(&chain, OWNER, &Op::Drop { node: node.clone() }).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    let ask = "Ask the person who manages each validator's computer, never the computer's own account, to send Unlist of blobs, as a vote of the role blobs";
    assert!(refused.message.ends_with(ask), "{refused}");
    voted(
        &chain,
        &Blobs::Unlist {
            name: "home".into(),
        },
    );
    says(&chain, OWNER, &Op::Drop { node }).unwrap();
    assert_eq!(place(&chain), None);
}

#[test]
fn blobs_hears_that_a_storage_whose_computer_left_stopped_and_the_place_goes_with_the_computer() {
    let chain = world();
    says(&chain, OWNER, &set(Some("files"))).unwrap();
    says(&chain, &NODE, &tried(&chain, MINE, None)).unwrap();
    listed(&chain);
    let lost = Op::Lost {
        node: NODE.to_vec(),
        limit: 100,
    };
    let told = placed_trait::takes_less(NODE.to_vec());
    let halo = Origin::Program(halo::PROGRAM.into());
    chain.submit_raw(halo, PROGRAM, told).unwrap();
    let stands = Some("its computer no longer runs it".to_owned());
    assert_eq!(stopped(&chain), stands);
    assert!(place(&chain).is_some(), "it may run here again");
    chain
        .submit(signed(&NODE), halo::PROGRAM, &halo::Op::Leave)
        .unwrap();
    says(&chain, OTHER, &lost).unwrap();
    assert_eq!(place(&chain), None);
}

#[test]
fn it_offers_its_kind_on_blobs_with_its_lane_open() {
    let chain = world();
    says(&chain, OTHER, &Op::Offer).unwrap();
    match chain.query(blobs::PROGRAM, &BlobsQuery::Offers) {
        Ok(BlobsReply::Offers(offers)) => {
            let offer = offers[0].read().unwrap();
            assert_eq!(offer.program, PROGRAM);
            assert_eq!(offer.title, Folder::form().title);
        }
        other => panic!("Offers answers Offers: {other:?}"),
    }
    let name = LANE.to_owned();
    match chain.query(halo::PROGRAM, &halo::Query::Lane { name }) {
        Ok(halo::Reply::Lane(lane)) => assert!(lane.is_some()),
        other => panic!("Lane answers Lane: {other:?}"),
    }
}
