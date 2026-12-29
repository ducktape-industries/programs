//! Links that open one place to whoever holds them: who opens and closes one, and what it opens.
use abi::kernel::validators::QueryPolicy;

use super::closed::answers;
use super::invites::INVITE;
use super::operators::seat_owners;
use super::renames::{register, rename};
use super::*;
use crate::{OutsideLink, ResourceAddress};

const PAGES: &str = "tidepool/pages";
const LINK: [u8; 32] = [5; 32];

fn page(program: &str, id: &str) -> ResourceAddress {
    ResourceAddress {
        program: program.into(),
        kind: "page".into(),
        id: id.into(),
    }
}

fn opens(id: &str, key: [u8; 32]) -> Op {
    Op::OpenOutside {
        place: page(PAGES, id),
        key: key.to_vec(),
    }
}

fn closing(key: [u8; 32]) -> Op {
    Op::CloseOutside { key: key.to_vec() }
}

fn link(store: &MockHost, key: [u8; 32]) -> Option<OutsideLink> {
    match query(store, Query::OutsideLink { key: key.to_vec() }) {
        Reply::OutsideLink(link) => link.map(|link| link.read().unwrap()),
        other => panic!("{other:?}"),
    }
}

fn links(store: &MockHost, place: Option<ResourceAddress>) -> Vec<Vec<u8>> {
    let asked = Query::OutsideLinks {
        place,
        page: PageRequest::first(20),
    };
    match query(store, asked) {
        Reply::OutsideLinks(links) => (links.items.iter())
            .map(|link| link.read().unwrap().key)
            .collect(),
        other => panic!("{other:?}"),
    }
}

fn the_vote(store: &MockHost) -> Env {
    from_program(store, &MockHost::role(abi::role::VALIDATORS))
}

/// A network with Alice, Bob and a program that keeps pages.
fn with_pages() -> (MockHost, u64) {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    create(&store, BOB, "Bob");
    register(&store, PAGES);
    (store, alice)
}

#[test]
fn a_link_opens_the_one_place_it_was_made_for_until_it_is_closed() {
    let (store, alice) = with_pages();
    assert_eq!(link(&store, LINK), None);
    run(&store, &signed(&store, ALICE), opens("1200", LINK)).unwrap();
    let opened = OutsideLink {
        key: LINK.to_vec(),
        place: page(PAGES, "1200"),
        by: Some(alice),
        at: 100,
    };
    assert_eq!(link(&store, LINK), Some(opened));
    run(&store, &signed(&store, BOB), opens("1300", [6; 32])).unwrap();
    assert_eq!(links(&store, Some(page(PAGES, "1200"))), [LINK]);
    assert_eq!(links(&store, None), [LINK, [6; 32]]);
    kernel(&store, rename(PAGES, "o/pages")).unwrap();
    let place = link(&store, LINK).map(|link| link.place);
    assert_eq!(place, Some(page("o/pages", "1200")));
    run(&store, &signed(&store, ALICE), closing(LINK)).unwrap();
    assert_eq!(link(&store, LINK), None);
    assert_eq!(links(&store, None), [[6; 32]]);
    let again = refused(&store, &signed(&store, ALICE), closing(LINK));
    assert_eq!(again.code, code::NOT_FOUND);
}

#[test]
fn a_links_key_is_its_own_and_its_place_a_programs_here() {
    let (store, _) = with_pages();
    let alice = signed(&store, ALICE);
    let invite = Op::Invite {
        key: INVITE.to_vec(),
    };
    run(&store, &alice, invite).unwrap();
    let carol = [8; 32];
    create(&store, &carol, "Carol");
    run(&store, &alice, opens("1200", LINK)).unwrap();
    let short = Op::OpenOutside {
        place: page(PAGES, "1200"),
        key: vec![5; 31],
    };
    let nowhere = Op::OpenOutside {
        place: page("tidepool/nowhere", "1200"),
        key: vec![6; 32],
    };
    for (op, code) in [
        (opens("1200", INVITE), code::INVALID_INPUT),
        (opens("1200", carol), code::INVALID_INPUT),
        (short, code::INVALID_INPUT),
        (opens("1300", LINK), code::ALREADY_EXISTS),
        (nowhere, code::NOT_FOUND),
    ] {
        assert_eq!(refused(&store, &alice, op).code, code);
    }
    assert_eq!(links(&store, None), [LINK]);
}

#[test]
fn on_a_network_that_answers_its_own_alone_the_vote_opens_a_place_and_an_operator_closes_it() {
    let (store, alice) = with_pages();
    seat_owners(&store, alice);
    answers(&store, QueryPolicy::Closed);
    let by_an_operator = refused(&store, &signed(&store, ALICE), opens("1200", LINK));
    assert_eq!(by_an_operator.code, code::UNAUTHORIZED);
    assert!(
        by_an_operator.message.contains("as a vote of the role"),
        "{by_an_operator:?}"
    );
    run(&store, &the_vote(&store), opens("1200", LINK)).unwrap();
    assert_eq!(link(&store, LINK).unwrap().by, None);
    let by_bob = refused(&store, &signed(&store, BOB), closing(LINK));
    assert_eq!(by_bob.code, code::UNAUTHORIZED);
    assert!(link(&store, LINK).is_some());
    run(&store, &signed(&store, ALICE), closing(LINK)).unwrap();
    assert_eq!(link(&store, LINK), None);
}

#[test]
fn a_network_that_closes_shows_what_the_vote_opened_and_nothing_an_account_did() {
    let (store, _) = with_pages();
    run(&store, &signed(&store, ALICE), opens("1200", LINK)).unwrap();
    run(&store, &the_vote(&store), opens("1300", [6; 32])).unwrap();
    assert_eq!(links(&store, None), [LINK, [6; 32]]);
    answers(&store, QueryPolicy::Closed);
    assert_eq!(link(&store, LINK), None);
    assert_eq!(links(&store, None), [[6; 32]]);
    answers(&store, QueryPolicy::Signed);
    assert_eq!(links(&store, None), [LINK, [6; 32]]);
}

#[test]
fn a_link_opens_nothing_while_its_opener_is_stopped_and_the_vote_closes_anybodys() {
    let (store, alice) = with_pages();
    let network = the_vote(&store);
    run(&store, &signed(&store, ALICE), opens("1200", LINK)).unwrap();
    run(&store, &network, Op::Suspend { account: alice }).unwrap();
    assert_eq!(link(&store, LINK), None);
    assert_eq!(links(&store, Some(page(PAGES, "1200"))), [[0; 32]; 0]);
    run(&store, &network, Op::Resume { account: alice }).unwrap();
    assert!(link(&store, LINK).is_some());
    let by_bob = refused(&store, &signed(&store, BOB), closing(LINK));
    assert!(by_bob.message.contains("Alice"), "{by_bob:?}");
    run(&store, &network, closing(LINK)).unwrap();
    assert_eq!(link(&store, LINK), None);
}
