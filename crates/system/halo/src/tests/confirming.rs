//! What the card of whoever has to agree says of an op of halo's that the network votes on: the computer and
//! the app by name, and what that lets happen, with no key to read. valset writes that card and asks halo for
//! its words while it answers, so each op is read by that road.
use confirming_trait::{Confirming as _, Said, Sending, Words, in_language};

use super::*;

const RELAY: &str = "relay.example.org:9100";

fn sending(op: Vec<u8>) -> Sending {
    Sending {
        op,
        by: Some(1),
        once_approved: false,
        block_time: None,
    }
}

fn proposed(chain: &MockChain, op: &Op) -> Vec<Said> {
    let propose = valset::Op::Propose {
        motion: Motion::Role {
            role: abi::role::HALO.into(),
            op: abi::encode(op),
        },
        note: String::new(),
        from: None,
    };
    let ctx = chain
        .host(valset::PROGRAM)
        .query(chain.env(valset::PROGRAM));
    Valset::words(&ctx, sending(abi::encode(&propose))).unwrap()
}

fn said(chain: &MockChain, op: &Op) -> Words {
    in_language(&proposed(chain, op), "en").unwrap().clone()
}

/// What the card says follows, after whose approval it still waits for.
fn follows(words: &Words) -> &[String] {
    &words.follows[1..]
}

fn rows(words: &Words) -> Vec<(&str, &str)> {
    let facts = words.facts.iter();
    let facts = facts.map(|fact| (fact.label.as_str(), fact.value.as_str()));
    facts.collect()
}

fn work(node: u8, sends: bool) -> Op {
    Op::SendWork {
        node: key(node),
        program: "model".into(),
        sends,
    }
}

#[test]
fn the_card_that_opens_a_computer_to_everyone_says_what_else_the_network_agrees_to() {
    let chain = chain();
    chain.hold(key(20), 90);
    let said = proposed(&chain, &work(20, true));
    let words = in_language(&said, "en").unwrap();
    let title = "account 90 also gets model work that is not aimed at one computer";
    assert_eq!(words.title, title);
    let read = "Whoever runs that computer can read that work and could send back false results.";
    assert_eq!(follows(words), [read]);
    assert!(words.is_whole, "{words:?}");
    let korean = in_language(&said, "ko").unwrap();
    let title = "특정 컴퓨터를 지정하지 않은 model 작업도 account 90에 보낼까요?";
    assert_eq!(korean.title, title);
}

#[test]
fn a_computer_the_network_has_no_name_for_goes_by_the_start_of_its_key() {
    let chain = chain();
    let words = said(&chain, &work(21, false));
    let title = "computer 15151515 no longer gets model work that is not aimed at one computer";
    assert_eq!(words.title, title);
    assert_eq!(
        follows(&words),
        ["Work aimed at that computer still goes there."]
    );
}

#[test]
fn a_vote_that_lets_an_app_do_more_says_each_power() {
    let chain = chain();
    let permit = Op::Permit {
        program: "workspace".into(),
        add: Grants {
            grants: vec![Capability::Submit, Capability::Lane],
            targets: vec!["blobs".into()],
        },
        optional: vec![Capability::Lane, Capability::Screen],
    };
    let words = said(&chain, &permit);
    assert_eq!(words.title, "workspace may do more on computers");
    let may = "write to the workspace as that computer, connect with other computers, see your screen and act in blobs as that computer";
    assert_eq!(rows(&words), [("It may", may)]);
    assert!(words.is_whole);
}

#[test]
fn the_servers_to_meet_at_and_a_link_through_them_are_said_by_their_addresses() {
    let chain = chain();
    let lists = Op::ChangeCoordinators {
        add: vec![Coordinator {
            key: key(7),
            at: RELAY.into(),
        }],
        remove: Vec::new(),
    };
    assert_eq!(rows(&said(&chain, &lists)), [("Added", RELAY)]);
    pass(&chain, &lists);
    let takes_off = Op::ChangeCoordinators {
        add: Vec::new(),
        remove: vec![key(7)],
    };
    assert_eq!(rows(&said(&chain, &takes_off)), [("Removed", RELAY)]);
    let through = Op::OpenByLink {
        through: vec![key(7)],
    };
    let words = said(&chain, &through);
    assert_eq!(words.title, "This workspace can be found by its link");
    let mut told = design::agreed_to_with_a_short_link(&[RELAY.into()], false);
    told.push("While it is on, whoever opens a public link to a page or a file here can see the internet address of the computer this workspace runs on. That includes links made before. It is not so while public links are read at the workspace's web address.".into());
    assert_eq!(follows(&words), told);
    assert!(words.is_whole, "{words:?}");
}

#[test]
fn what_a_computers_owner_signs_alone_keeps_its_own_card() {
    let chain = chain();
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    let opens = Op::OpenMachine {
        node: key(20),
        open: true,
    };
    for op in [opens, Op::Unplace { id: 1 }] {
        let said = Halo::words(&ctx, sending(abi::encode(&op))).unwrap();
        assert_eq!(said, []);
    }
}
