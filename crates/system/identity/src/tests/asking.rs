// A device that asks to join an account: the place it stands at, the answers it takes and what ends
// its request.

use super::*;
use crate::asking::NEXT_REQUEST;
use crate::{
    ANSWERS_A_REQUEST_TAKES, ASKING_PLACES, Asked, Asking, AskingAnswer, HELLO_BYTES,
    LONGEST_SEALED_CONSENT,
};

fn ask() -> Op {
    Op::AskToJoin {
        scheme: Scheme::Ed25519,
        hello: b"hello".to_vec(),
    }
}

fn asks(store: &MockHost, key: &[u8]) -> Asked {
    Identity::execute(&store.exec(signed(store, key)), ask()).unwrap();
    abi::decode(&store.take_output()).unwrap()
}

fn at(store: &MockHost, place: u64) -> Option<Asking> {
    match query(store, Query::Asking { place }) {
        Reply::Asking(asking) => asking.map(|asking| asking.read().unwrap()),
        other => panic!("{other:?}"),
    }
}

fn says(word: &str) -> AskingAnswer {
    AskingAnswer {
        hello: b"back".to_vec(),
        sealed: word.as_bytes().to_vec(),
    }
}

fn answer(request: u64, word: &str) -> Op {
    let AskingAnswer { hello, sealed } = says(word);
    Op::AnswerAsking {
        request,
        hello,
        sealed,
    }
}

fn answers(store: &MockHost, request: u64, from: u32, limit: u32) -> Vec<AskingAnswer> {
    let asked = Query::AskingAnswers {
        request,
        from,
        limit,
    };
    match query(store, asked) {
        Reply::AskingAnswers(answers) => {
            let read = answers.iter().map(|answer| answer.read().unwrap());
            read.collect()
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_device_asks_hears_every_answer_and_its_request_ends_as_its_key_joins() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    create(&store, BOB, "Bob");
    let Asked { request, place } = asks(&store, SECOND);
    assert_eq!(
        at(&store, place),
        Some(Asking {
            request,
            key: SECOND.to_vec(),
            scheme: Scheme::Ed25519,
            hello: b"hello".to_vec(),
            answered: 0,
            takes: ANSWERS_A_REQUEST_TAKES,
        })
    );
    assert_eq!(signed(&store, SECOND).sender, None);

    run(&store, &signed(&store, ALICE), answer(request, "alice")).unwrap();
    run(&store, &signed(&store, BOB), answer(request, "bob")).unwrap();
    assert_eq!(
        answers(&store, request, 0, 20),
        [says("alice"), says("bob")],
        "a stranger's answer covers nobody's"
    );
    assert_eq!(answers(&store, request, 0, 1), [says("alice")]);
    assert_eq!(answers(&store, request, 1, 20), [says("bob")]);
    assert_eq!(answers(&store, request, 2, 20), []);

    let joins = consented_by(ALICE, alice, SECOND, 0);
    run(&store, &signed(&store, SECOND), joins).unwrap();
    assert!(get(&store, alice).holds(SECOND));
    assert_eq!(at(&store, place), None);
    assert_eq!(answers(&store, request, 0, 20), []);
    let late = refused(&store, &signed(&store, BOB), answer(request, "bob"));
    assert_eq!(late.code, code::NOT_FOUND);
    let again = refused(&store, &signed(&store, SECOND), ask());
    assert_eq!(again.code, code::ALREADY_EXISTS);
}

#[test]
fn a_request_takes_so_many_answers_and_the_next_one_starts_with_none() {
    let store = memory();
    create(&store, BOB, "Bob");
    let Asked { request, place } = asks(&store, SECOND);
    let bob = signed(&store, BOB);
    for _ in 0..ANSWERS_A_REQUEST_TAKES {
        run(&store, &bob, answer(request, "guess")).unwrap();
    }
    let full = at(&store, place).unwrap();
    assert_eq!(full.answered, full.takes);
    let one_more = refused(&store, &bob, answer(request, "guess"));
    assert_eq!(one_more.code, code::WRONG_STATE);

    NEXT_REQUEST.put(&store.exec(root()), &(request + ASKING_PLACES));
    let anew = asks(&store, SECOND);
    assert_eq!(anew.place, place, "the same place, some other request");
    assert_eq!(answers(&store, anew.request, 0, 20), []);
    run(&store, &bob, answer(anew.request, "right")).unwrap();
    assert_eq!(answers(&store, anew.request, 0, 20), [says("right")]);
    assert_eq!(answers(&store, request, 0, 20), []);
}

#[test]
fn what_one_device_leaves_for_another_is_no_longer_than_a_device_sends() {
    let store = memory();
    create(&store, BOB, "Bob");
    let Asked { request, .. } = asks(&store, SECOND);
    let of = |hello: usize, sealed: usize| Op::AnswerAsking {
        request,
        hello: vec![0; hello],
        sealed: vec![0; sealed],
    };
    let bob = signed(&store, BOB);
    let longest = LONGEST_SEALED_CONSENT;
    run(&store, &bob, of(HELLO_BYTES, longest)).unwrap();
    for op in [of(HELLO_BYTES + 1, 1), of(1, longest + 1)] {
        assert_eq!(refused(&store, &bob, op).code, code::INVALID_INPUT);
    }
    assert_eq!(answers(&store, request, 0, 20).len(), 1);
    let too_long = Op::AskToJoin {
        scheme: Scheme::Ed25519,
        hello: vec![0; HELLO_BYTES + 1],
    };
    let asked = refused(&store, &signed(&store, SPARE), too_long);
    assert_eq!(asked.code, code::INVALID_INPUT);
}

#[test]
fn a_key_on_no_account_asks_to_join_and_answers_no_one() {
    let store = memory();
    let Asked { request, place } = asks(&store, SECOND);
    let stranger = signed(&store, SPARE);
    assert_eq!(stranger.sender, None);
    let answered = refused(&store, &stranger, answer(request, "guess"));
    assert_eq!(answered.code, code::UNAUTHORIZED);
    assert_eq!(at(&store, place).unwrap().answered, 0);
}

#[test]
fn a_key_asks_once_at_a_time_and_ends_it_itself_or_with_an_account_of_its_own() {
    let store = memory();
    create(&store, BOB, "Bob");
    let first = asks(&store, SECOND);
    let second = asks(&store, SECOND);
    assert_ne!(first, second);
    assert_eq!(at(&store, first.place), None);
    let outdated = refused(&store, &signed(&store, BOB), answer(first.request, "late"));
    assert_eq!(outdated.code, code::NOT_FOUND);

    let stop = |of: Asked| Op::StopAsking {
        request: of.request,
    };
    let too_late = refused(&store, &signed(&store, SECOND), stop(first));
    assert_eq!(too_late.code, code::NOT_FOUND);
    let not_its_own = refused(&store, &signed(&store, SPARE), stop(second));
    assert_eq!(not_its_own.code, code::NOT_FOUND);
    assert!(
        at(&store, second.place).is_some(),
        "one code's end took another's request"
    );
    run(&store, &signed(&store, SECOND), stop(second)).unwrap();
    assert_eq!(at(&store, second.place), None);
    let nothing_left = refused(&store, &signed(&store, SECOND), stop(second));
    assert_eq!(nothing_left.code, code::NOT_FOUND);

    let third = asks(&store, SECOND);
    create(&store, SECOND, "Its own");
    assert_eq!(at(&store, third.place), None);
}

#[test]
fn places_go_round_so_a_flood_of_requests_never_leaves_none() {
    let store = memory();
    create(&store, BOB, "Bob");
    let oldest = asks(&store, SECOND);
    NEXT_REQUEST.put(&store.exec(root()), &(oldest.request + ASKING_PLACES));
    let newest = asks(&store, SPARE);
    assert_eq!(newest.place, oldest.place);
    assert_eq!(at(&store, newest.place).unwrap().key, SPARE);
    let to_the_older = answer(oldest.request, "late");
    let refused = refused(&store, &signed(&store, BOB), to_the_older);
    assert_eq!(refused.code, code::NOT_FOUND);

    let back = asks(&store, SECOND);
    assert_eq!(at(&store, back.place).unwrap().key, SECOND);
    assert_eq!(
        at(&store, newest.place).unwrap().key,
        SPARE,
        "a device that lost its place ends no one else's request"
    );
}

#[test]
fn a_stranger_who_names_the_key_their_reader_never_keeps_its_device_out() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let bob = create(&store, BOB, "Bob");
    let Asked { request, .. } = asks(&store, SECOND);
    let stop = Op::StopAsking { request };
    run(&store, &signed(&store, SECOND), stop).unwrap();
    let grab = Op::AddReaderKey {
        account: bob,
        scheme: Scheme::Ed25519,
        key: SECOND.to_vec(),
        label: None,
    };
    run(&store, &signed(&store, BOB), grab).unwrap();

    asks(&store, SECOND);
    let joins = consented_by(ALICE, alice, SECOND, 0);
    run(&store, &signed(&store, SECOND), joins).unwrap();
    assert_eq!(
        signed(&store, SECOND).sender,
        Some(Principal::Account(alice))
    );
}
