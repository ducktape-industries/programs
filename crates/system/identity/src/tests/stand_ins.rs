// Stand-ins: the faces the network lends its people and agents that set no picture, in every answer
// that tells a face, each picture held while it is lent.

use ::program::BlobId;

use super::foreign::{card_sent, crossed, picture};
use super::operators::seat_owners;
use super::*;
use crate::{Face, Look, Shown, StandIn};

pub(super) fn lent(store: &MockHost, named: &str) -> StandIn {
    StandIn {
        avatar: picture(store, named.as_bytes()),
        looks: vec![Shown {
            look: Look::Asleep,
            picture: picture(store, format!("{named} asleep").as_bytes()),
        }],
    }
}

fn set(faces: &[&StandIn]) -> Op {
    Op::SetStandIns {
        faces: faces.iter().map(|face| (*face).clone()).collect(),
    }
}

pub(super) fn the_vote_sets(store: &MockHost, faces: &[&StandIn]) {
    let vote = from_program(store, &MockHost::role(abi::role::VALIDATORS));
    run(store, &vote, set(faces)).unwrap();
}

pub(super) fn face(store: &MockHost, account: u64) -> Face {
    let accounts = vec![account];
    let Reply::Faces(faces) = query(store, Query::Faces { accounts }) else {
        panic!("faces reply")
    };
    faces[0].as_ref().and_then(|face| face.read()).unwrap()
}

pub(super) fn looks(face: &Face) -> Vec<Shown> {
    let looks = face.looks.0.iter();
    looks.map(|shown| shown.read().unwrap()).collect()
}

fn listed(store: &MockHost) -> Vec<StandIn> {
    let page = PageRequest::first(20);
    match query(store, Query::StandIns { page }) {
        Reply::StandIns(page) => page.items,
        other => panic!("{other:?}"),
    }
}

pub(super) fn held(store: &MockHost) -> Vec<BlobId> {
    let state = store.borrow();
    let on_a_line = state.lines.iter();
    let mut held: Vec<BlobId> = on_a_line
        .filter(|((_, line), _)| line.starts_with(b"stand-in/"))
        .map(|(_, picture)| *picture)
        .collect();
    held.sort();
    held
}

fn pictures(faces: &[&StandIn]) -> Vec<BlobId> {
    let of = |face: &&StandIn| [face.avatar, face.looks[0].picture];
    let mut pictures: Vec<BlobId> = faces.iter().flat_map(of).collect();
    pictures.sort();
    pictures
}

#[test]
fn a_person_and_an_agent_with_no_picture_are_shown_with_one_the_network_lends() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let bot = create_agent(&store, ALICE, "Bot");
    let faces = [lent(&store, "swan"), lent(&store, "heron")];
    let [swan, heron] = &faces;
    assert_eq!(face(&store, alice).avatar, None, "none is lent yet");
    the_vote_sets(&store, &[swan, heron]);
    for account in [alice, bot] {
        let lent = &faces[(account % 2) as usize];
        let shown = face(&store, account);
        assert_eq!(shown.avatar, Some(lent.avatar));
        assert_eq!(looks(&shown), lent.looks);
        assert_eq!(get(&store, account).card.avatar, None, "it set none");
    }

    let own = picture(&store, b"alice at the pond");
    let manager = signed(&store, ALICE);
    let wears = |avatar| Op::SetAvatar {
        account: alice,
        avatar,
    };
    run(&store, &manager, wears(Some(own))).unwrap();
    let shown = face(&store, alice);
    assert_eq!((shown.avatar, looks(&shown)), (Some(own), Vec::new()));
    run(&store, &manager, wears(None)).unwrap();
    assert_ne!(face(&store, alice).avatar, None, "it is lent one again");
}

#[test]
fn a_programs_own_account_is_lent_none() {
    let store = memory();
    let chat = account_of(&store, "chat");
    let swan = lent(&store, "swan");
    the_vote_sets(&store, &[&swan]);
    assert_eq!(face(&store, chat).avatar, None);
}

#[test]
fn someone_of_a_linked_network_is_lent_one_only_where_they_set_none_there() {
    let store = memory();
    let own = picture(&store, b"scout at the pond");
    let swan = lent(&store, "swan");
    the_vote_sets(&store, &[&swan]);
    let scout = crossed(&store, &card_sent("scout", Some(own), 50), false);
    assert_eq!(face(&store, scout).avatar, None, "its own is on its way");
    crossed(&store, &card_sent("scout", Some(own), 50), true);
    assert_eq!(face(&store, scout).avatar, Some(own));
    crossed(&store, &card_sent("scout", None, 60), true);
    assert_eq!(face(&store, scout).avatar, Some(swan.avatar));
}

#[test]
fn a_new_list_takes_the_place_of_the_one_before_and_lets_go_of_what_left_it() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let [swan, heron, coot] = ["swan", "heron", "coot"].map(|named| lent(&store, named));
    the_vote_sets(&store, &[&swan, &heron]);
    assert_eq!(listed(&store), [swan.clone(), heron.clone()]);
    assert_eq!(held(&store), pictures(&[&swan, &heron]));
    the_vote_sets(&store, &[&coot, &heron, &swan]);
    assert_eq!(listed(&store), [coot, heron.clone(), swan]);
    the_vote_sets(&store, &[&heron]);
    assert_eq!(listed(&store), std::slice::from_ref(&heron));
    assert_eq!(held(&store), pictures(&[&heron]));
    assert_eq!(face(&store, alice).avatar, Some(heron.avatar));
    the_vote_sets(&store, &[]);
    assert_eq!((listed(&store), held(&store)), (Vec::new(), Vec::new()));
    assert_eq!(face(&store, alice).avatar, None);
}

#[test]
fn an_operator_or_the_vote_sets_them_and_only_from_pictures_someone_holds() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    create(&store, BOB, "Bob");
    seat_owners(&store, alice);
    let swan = lent(&store, "swan");
    let by_another = refused(&store, &signed(&store, BOB), set(&[&swan]));
    assert_eq!(by_another.code, code::UNAUTHORIZED);
    let nowhere = StandIn {
        avatar: BlobId::Sha256([9; 32]),
        looks: Vec::new(),
    };
    let not_held = refused(&store, &signed(&store, ALICE), set(&[&nowhere]));
    assert_eq!(not_held.code, code::NOT_FOUND);
    assert_eq!(listed(&store), []);
    run(&store, &signed(&store, ALICE), set(&[&swan])).unwrap();
    assert_eq!(listed(&store), [swan]);
}
