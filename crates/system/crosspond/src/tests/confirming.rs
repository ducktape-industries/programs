//! What the card says of an op before it goes: which network, by a name nobody else has here or with its id
//! beside it, and what that one may use from then on.
use confirming_trait::{Confirming as _, Sending, Words, in_language};

use super::carriage::PROTOCOL;
use super::connect::{FOUNDERS, accept, address_of, asks, asks_first, connects, joins, network_of};
use super::reaching::{offered, reach};
use super::*;
use crate::confirming::title_of;
use crate::lets::IN_WORDS;

const MESSAGES: &str = "crosspond/messaging";

fn said(chain: &MockChain, op: &Op) -> Words {
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    let sending = Sending {
        op: abi::encode(op),
        by: Some(ALICE),
        once_approved: false,
        block_time: None,
    };
    let said = Crosspond::words(&ctx, sending).unwrap();
    in_language(&said, "en").unwrap().clone()
}

fn rows(words: &Words) -> Vec<(&str, &str)> {
    let facts = words.facts.iter();
    let facts = facts.map(|fact| (fact.label.as_str(), fact.value.as_str()));
    facts.collect()
}

fn decides(network: NetworkId, decision: Decision) -> Op {
    Op::Decide { network, decision }
}

#[test]
fn a_network_the_founding_offered_is_named_before_any_link_to_it_stands() {
    let chain = offered();
    let connects = said(&chain, &reach(THERE));
    assert_eq!(connects.title, "Connects this workspace with there");
    assert_eq!(rows(&connects), [("It may use here", PORT)]);
    let messages = Decision::Take {
        role: MESSAGES.into(),
        welcome: None,
    };
    let turns_on = said(&chain, &decides(THERE, messages));
    assert_eq!(turns_on.title, "Turns on Messages with there");
    assert!(turns_on.is_whole);
    let role = MESSAGES.into();
    let turns_off = said(&chain, &decides(THERE, Decision::StopTaking { role }));
    assert_eq!(turns_off.title, "Turns off Messages with there");
    let ends = said(&chain, &decides(THERE, Decision::Part));
    assert_eq!(ends.title, "Ends the connection with there");
}

#[test]
fn opening_a_link_that_is_open_already_says_that_it_changes_nothing() {
    let chain = offered();
    vote(&chain, &Op::Link { network: THERE }).unwrap();
    let words = said(&chain, &reach(THERE));
    assert_eq!(words.title, "Leaves the connection with there as it is");
    assert_eq!(words.follows, ["It is open already."]);
    assert_eq!(rows(&words), []);
}

#[test]
fn a_network_known_by_its_own_word_alone_has_its_id_beside_its_name() {
    let chain = offered();
    let network = network_of(&[1, 2, 3]);
    let words = said(&chain, &connects(address_of(network)));
    assert_eq!(words.title, "Connects this workspace with there");
    let id = design::short_hex(&abi::hex(&network));
    assert!(rows(&words).contains(&("Its id", id.as_str())), "{words:?}");
    let nobody_named = said(&chain, &decides(ELSEWHERE, Decision::Part));
    let id = design::short_hex(&abi::hex(&ELSEWHERE));
    assert_eq!(nobody_named.title, format!("Ends the connection with {id}"));
}

#[test]
fn a_yes_connects_only_a_network_that_waits_for_one() {
    let chain = asks_first();
    let network = network_of(FOUNDERS);
    let yes = accept(network, &[MESSAGES], None);
    let id = design::short_hex(&abi::hex(&network));
    let lets = said(&chain, &yes);
    assert_eq!(lets.title, format!("Lets {id} use Messages here"));
    let knocks = joins(FOUNDERS, Some(asks(&[PROTOCOL])));
    submit(&chain, STRANGER, &knocks).unwrap();
    let connects = said(&chain, &yes);
    assert_eq!(connects.title, "Connects this workspace with there");
    assert!(rows(&connects).contains(&("It may use here", "Messages")));
}

#[test]
fn a_greeting_no_program_has_words_for_leaves_the_card_with_the_ops_fields() {
    let chain = offered();
    let role = "crosspond/unheard-of".to_owned();
    let welcome = Some(vec![3]);
    let takes = decides(THERE, Decision::Take { role, welcome });
    assert!(!said(&chain, &takes).is_whole);
}

#[test]
fn the_card_and_the_crosspond_screen_call_an_app_the_same() {
    for words in IN_WORDS {
        assert_eq!(title_of(words.role), words.title);
    }
}
