//! Ephemeral keys: who opens and ends one, what it opens and until when, and that it is on no account.
use ::program::implements::Called;
use abi::kernel::validators::QueryPolicy;
use shareable_trait::Op as Asked;

use super::closed::answers;
use super::invites::INVITE;
use super::operators::seat_owners;
use super::renames::{register, rename};
use super::*;
use crate::{
    EPHEMERAL_NAMESPACE, EphemeralKey, EphemeralUse, ListedKey, Opens, ResourceAddress, Rights,
};

const PAGES: &str = "tidepool/pages";
const LINK: [u8; 32] = [5; 32];
const NOW: u64 = 100;
const UNTIL: u64 = 900;

fn page(program: &str, id: &str) -> ResourceAddress {
    ResourceAddress {
        program: program.into(),
        kind: "page".into(),
        id: id.into(),
    }
}

fn adding_to(by: Option<u64>, place: ResourceAddress, key: &[u8], until: u64) -> Op {
    let bound = EphemeralUse {
        network: b"net".to_vec(),
        place: place.clone(),
        rights: Rights::Read,
        until,
        by,
    };
    Op::AddEphemeralKey {
        key: key.to_vec(),
        place,
        rights: Rights::Read,
        until,
        proof: proof(EPHEMERAL_NAMESPACE, &bound.preimage()),
    }
}

fn adding(by: Option<u64>, id: &str, key: [u8; 32], until: u64) -> Op {
    adding_to(by, page(PAGES, id), &key, until)
}

fn opens(by: Option<u64>, id: &str, key: [u8; 32]) -> Op {
    adding(by, id, key, UNTIL)
}

fn removing(key: [u8; 32]) -> Op {
    Op::RemoveEphemeralKey { key: key.to_vec() }
}

fn asked_at(store: &MockHost, time: u64, asked: Query) -> Reply {
    Identity::query(&store.query(env(Origin::Root, None, time)), asked).unwrap()
}

fn held_at(store: &MockHost, time: u64, key: [u8; 32]) -> Option<EphemeralKey> {
    let told = Query::Opens { key: key.to_vec() };
    let told = match asked_at(store, time, told) {
        Reply::Opens(opens) => opens.map(|opens| opens.read().unwrap()),
        other => panic!("{other:?}"),
    };
    let held = match asked_at(store, time, Query::EphemeralKey { key: key.to_vec() }) {
        Reply::EphemeralKey(held) => held.map(|held| held.read().unwrap()),
        other => panic!("{other:?}"),
    };
    let same = held.clone().map(|held| Opens {
        program: held.place.program,
        rights: held.rights,
        until: held.until,
    });
    assert_eq!(
        told, same,
        "whoever holds a key is told of it as programs are"
    );
    held
}

fn held(store: &MockHost, key: [u8; 32]) -> Option<EphemeralKey> {
    held_at(store, NOW, key)
}

fn keys(store: &MockHost, place: Option<ResourceAddress>) -> Vec<Vec<u8>> {
    let asked = Query::EphemeralKeys {
        place,
        page: PageRequest::first(20),
    };
    match query(store, asked) {
        Reply::EphemeralKeys(keys) => (keys.items.iter())
            .map(|listed| {
                let ListedKey { key, opens } = listed.read().unwrap();
                let named = key.key.clone().try_into().unwrap();
                assert_eq!(opens, held(store, named).is_some(), "listed as it opens");
                key.key
            })
            .collect(),
        other => panic!("{other:?}"),
    }
}

/// What the programs that keep things were asked since, each refusal of which undoes its key.
fn asked_of_keepers(store: &MockHost) -> Vec<(String, Asked)> {
    let sent = store.take_emissions().into_iter();
    let to_keepers = sent.filter(|message| message.target == PAGES);
    let read = to_keepers.map(|message| {
        assert!(!message.reply, "the program's refusal undoes the key");
        let asked = Called::opened::<Asked, _>(&message.payload).unwrap();
        (message.target.to_string(), asked)
    });
    read.collect()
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
    store.take_emissions();
    (store, alice)
}

#[test]
fn a_key_opens_the_one_thing_it_was_made_for_until_it_is_removed() {
    let (store, alice) = with_pages();
    assert_eq!(held(&store, LINK), None);
    run(
        &store,
        &signed(&store, ALICE),
        opens(Some(alice), "1200", LINK),
    )
    .unwrap();
    let opened = EphemeralKey {
        key: LINK.to_vec(),
        place: page(PAGES, "1200"),
        rights: Rights::Read,
        until: UNTIL,
        by: Some(alice),
        at: NOW,
    };
    assert_eq!(held(&store, LINK), Some(opened));
    run(
        &store,
        &signed(&store, BOB),
        opens(Some(alice + 1), "1300", [6; 32]),
    )
    .unwrap();
    assert_eq!(keys(&store, Some(page(PAGES, "1200"))), [LINK]);
    assert_eq!(keys(&store, None), [LINK, [6; 32]]);
    kernel(&store, rename(PAGES, "o/pages")).unwrap();
    let place = held(&store, LINK).map(|held| held.place);
    assert_eq!(place, Some(page("o/pages", "1200")));
    run(&store, &signed(&store, ALICE), removing(LINK)).unwrap();
    assert_eq!(held(&store, LINK), None);
    assert_eq!(keys(&store, None), [[6; 32]]);
    let again = refused(&store, &signed(&store, ALICE), removing(LINK));
    assert_eq!(again.code, code::NOT_FOUND);
}

#[test]
fn the_program_that_keeps_the_thing_is_told_who_opens_it_and_its_refusal_undoes_the_key() {
    let (store, alice) = with_pages();
    let opening = |by| {
        let asked = Asked::Opening {
            kind: "page".into(),
            id: "1200".into(),
            rights: Rights::Read,
            by,
        };
        (PAGES.to_owned(), asked)
    };
    run(
        &store,
        &signed(&store, ALICE),
        opens(Some(alice), "1200", LINK),
    )
    .unwrap();
    assert_eq!(asked_of_keepers(&store), [opening(Some(alice))]);
    run(&store, &the_vote(&store), opens(None, "1200", [6; 32])).unwrap();
    assert_eq!(asked_of_keepers(&store), [opening(None)]);
}

#[test]
fn a_key_opens_nothing_from_its_last_moment_on_and_is_listed_until_somebody_takes_it_away() {
    let (store, alice) = with_pages();
    run(
        &store,
        &signed(&store, ALICE),
        opens(Some(alice), "1200", LINK),
    )
    .unwrap();
    run(&store, &the_vote(&store), opens(None, "1300", [6; 32])).unwrap();
    for key in [LINK, [6; 32]] {
        assert!(held_at(&store, UNTIL - 1, key).is_some());
        assert_eq!(held_at(&store, UNTIL, key), None);
    }
    assert_eq!(keys(&store, None), [LINK, [6; 32]]);
    for past in [0, NOW] {
        let ended = adding(Some(alice), "1400", [7; 32], past);
        let refusal = refused(&store, &signed(&store, ALICE), ended);
        assert_eq!(refusal.code, code::INVALID_INPUT);
    }
}

#[test]
fn a_things_keys_stand_the_last_to_end_first_and_it_is_shown_outside_while_any_opens_it() {
    let (store, alice) = with_pages();
    let network = the_vote(&store);
    let adds = |key: u8, until| {
        let op = adding(Some(alice), "1200", [key; 32], until);
        run(&store, &signed(&store, ALICE), op).unwrap();
    };
    let shown = |id: &str, time| match asked_at(
        &store,
        time,
        Query::ShownOutside {
            place: page(PAGES, id),
        },
    ) {
        Reply::ShownOutside(is_shown) => is_shown,
        other => panic!("{other:?}"),
    };
    assert!(!shown("1200", NOW));
    for (key, until) in [(101, 300), (109, 200), (105, UNTIL)] {
        adds(key, until);
    }
    let of_the_page = keys(&store, Some(page(PAGES, "1200")));
    assert_eq!(of_the_page, [[105; 32], [101; 32], [109; 32]]);
    assert!(shown("1200", UNTIL - 1) & !shown("1200", UNTIL));
    assert!(!shown("1300", NOW), "another page");
    for key in 110..160 {
        adds(key, UNTIL);
    }
    run(&store, &network, Op::Suspend { account: alice }).unwrap();
    assert!(!shown("1200", NOW));
    run(&store, &network, adding(None, "1200", [107; 32], 150)).unwrap();
    assert!(shown("1200", 149), "behind many whose opener is stopped");
    assert!(!shown("1200", 150));
}

#[test]
fn a_key_is_added_on_its_own_secrets_word_alone_and_for_no_other_thing_or_day() {
    let (store, alice) = with_pages();
    let Op::AddEphemeralKey { proof, .. } = opens(Some(alice), "1200", LINK) else {
        panic!("a key is added");
    };
    let with_that_proof = |id: &str, until| match adding(Some(alice), id, LINK, until) {
        Op::AddEphemeralKey {
            key, place, rights, ..
        } => Op::AddEphemeralKey {
            key,
            place,
            rights,
            until,
            proof: proof.clone(),
        },
        other => other,
    };
    for taken in [
        with_that_proof("1300", UNTIL),
        with_that_proof("1200", UNTIL + 1),
    ] {
        let refusal = refused(&store, &signed(&store, ALICE), taken);
        assert_eq!(refusal.code, code::UNAUTHORIZED);
    }
    run(
        &store,
        &signed(&store, ALICE),
        with_that_proof("1200", UNTIL),
    )
    .unwrap();
    assert!(held(&store, LINK).is_some());
}

#[test]
fn what_one_sent_to_open_a_thing_opens_it_for_nobody_else_and_not_again_once_it_is_closed() {
    let (store, alice) = with_pages();
    let sent = opens(Some(alice), "1200", LINK);
    let by_another = || {
        for other in [signed(&store, BOB), the_vote(&store)] {
            assert_eq!(
                refused(&store, &other, sent.clone()).code,
                code::UNAUTHORIZED
            );
        }
        assert_eq!(held(&store, LINK), None);
    };
    by_another();
    run(&store, &signed(&store, ALICE), sent.clone()).unwrap();
    run(&store, &signed(&store, ALICE), removing(LINK)).unwrap();
    by_another();
}

#[test]
fn a_key_whose_link_was_handed_on_comes_on_no_account_and_lets_nobody_in() {
    let (store, alice) = with_pages();
    run(
        &store,
        &signed(&store, ALICE),
        opens(Some(alice), "1200", LINK),
    )
    .unwrap();
    let creates = Op::Create {
        name: "Whoever".into(),
        scheme: Scheme::Ed25519,
    };
    let asks = Op::AskToJoin {
        scheme: Scheme::Ed25519,
        hello: b"hello".to_vec(),
    };
    let joins = consented_by(ALICE, alice, &LINK, 0);
    let reads = Op::AddReaderKey {
        account: alice,
        scheme: Scheme::Ed25519,
        key: LINK.to_vec(),
        label: None,
    };
    let invites = Op::Invite { key: LINK.to_vec() };
    let ended = signed_at(&store, &LINK, UNTIL).unwrap();
    for (from, op) in [
        (signed(&store, &LINK), creates.clone()),
        (ended, creates),
        (signed(&store, &LINK), asks),
        (signed(&store, &LINK), joins),
        (signed(&store, ALICE), reads),
        (signed(&store, ALICE), invites),
    ] {
        assert_eq!(refused(&store, &from, op).code, code::ALREADY_EXISTS);
    }
    a_node_would_answer_it_nothing_by_itself(&store);
}

#[test]
fn a_key_that_opens_something_is_on_no_account() {
    let (store, alice) = with_pages();
    run(
        &store,
        &signed(&store, ALICE),
        opens(Some(alice), "1200", LINK),
    )
    .unwrap();
    a_node_would_answer_it_nothing_by_itself(&store);
}

fn a_node_would_answer_it_nothing_by_itself(store: &MockHost) {
    for asked in [
        Query::OfKey { key: LINK.to_vec() },
        Query::ReadsAs { key: LINK.to_vec() },
    ] {
        match query(store, asked) {
            Reply::Number(None) => {}
            other => panic!("a node would let its holder read everything: {other:?}"),
        }
    }
}

#[test]
fn a_key_is_made_for_one_thing_alone_and_that_thing_is_a_programs_here() {
    let (store, number) = with_pages();
    let alice = signed(&store, ALICE);
    let invite = Op::Invite {
        key: INVITE.to_vec(),
    };
    run(&store, &alice, invite).unwrap();
    let (carol, reader) = ([8; 32], [10; 32]);
    create(&store, &carol, "Carol");
    run(&store, &alice, opens(Some(number), "1200", LINK)).unwrap();
    let reads = Op::AddReaderKey {
        account: number,
        scheme: Scheme::Ed25519,
        key: reader.to_vec(),
        label: None,
    };
    run(&store, &alice, reads).unwrap();
    let short = adding_to(Some(number), page(PAGES, "1200"), &[5; 31], UNTIL);
    let nowhere = adding_to(
        Some(number),
        page("tidepool/nowhere", "1200"),
        &[6; 32],
        UNTIL,
    );
    for (op, code) in [
        (opens(Some(number), "1200", INVITE), code::ALREADY_EXISTS),
        (opens(Some(number), "1200", carol), code::ALREADY_EXISTS),
        (opens(Some(number), "1200", reader), code::ALREADY_EXISTS),
        (short, code::INVALID_INPUT),
        (opens(Some(number), "1300", LINK), code::ALREADY_EXISTS),
        (nowhere, code::NOT_FOUND),
    ] {
        assert_eq!(refused(&store, &alice, op).code, code);
    }
    assert_eq!(keys(&store, None), [LINK]);
}

#[test]
fn on_a_network_that_answers_its_own_alone_the_vote_opens_a_thing_and_an_operator_ends_it() {
    let (store, alice) = with_pages();
    seat_owners(&store, alice);
    answers(&store, QueryPolicy::Closed);
    let by_an_operator = refused(
        &store,
        &signed(&store, ALICE),
        opens(Some(alice), "1200", LINK),
    );
    assert_eq!(by_an_operator.code, code::UNAUTHORIZED);
    assert!(
        by_an_operator.message.contains("as a vote of the role"),
        "{by_an_operator:?}"
    );
    run(&store, &the_vote(&store), opens(None, "1200", LINK)).unwrap();
    assert_eq!(held(&store, LINK).unwrap().by, None);
    let by_bob = refused(&store, &signed(&store, BOB), removing(LINK));
    assert_eq!(by_bob.code, code::UNAUTHORIZED);
    assert!(held(&store, LINK).is_some());
    run(&store, &signed(&store, ALICE), removing(LINK)).unwrap();
    assert_eq!(held(&store, LINK), None);
}

#[test]
fn a_network_that_closes_shows_what_the_vote_opened_and_nothing_an_account_did() {
    let (store, alice) = with_pages();
    run(
        &store,
        &signed(&store, ALICE),
        opens(Some(alice), "1200", LINK),
    )
    .unwrap();
    run(&store, &the_vote(&store), opens(None, "1300", [6; 32])).unwrap();
    answers(&store, QueryPolicy::Closed);
    assert_eq!(held(&store, LINK), None);
    assert!(held(&store, [6; 32]).is_some());
    answers(&store, QueryPolicy::Signed);
    assert!(held(&store, LINK).is_some());
}

#[test]
fn a_key_opens_nothing_while_its_opener_is_stopped_and_the_vote_ends_anybodys() {
    let (store, alice) = with_pages();
    let network = the_vote(&store);
    run(
        &store,
        &signed(&store, ALICE),
        opens(Some(alice), "1200", LINK),
    )
    .unwrap();
    run(&store, &network, Op::Suspend { account: alice }).unwrap();
    assert_eq!(held(&store, LINK), None);
    run(&store, &network, Op::Resume { account: alice }).unwrap();
    assert!(held(&store, LINK).is_some());
    let by_bob = refused(&store, &signed(&store, BOB), removing(LINK));
    assert!(by_bob.message.contains("Alice"), "{by_bob:?}");
    run(&store, &network, removing(LINK)).unwrap();
    assert_eq!(held(&store, LINK), None);
}
