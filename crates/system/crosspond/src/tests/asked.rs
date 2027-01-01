//! Whom what another network asks is before: the people who hold this network's links, else its
//! validators' vote, on a chain with the approvals, the votes and the awaits a network has.
use approvals::{Answered, Approval, PageRequest, State, Target};
use identity_role::mock::Profiles as _;
use identity_role::{Category, Kind, Profile, Standing};
use valset::Motion;

use super::carriage::PROTOCOL;
use super::connect::{
    asked_of, asks, coded, connection, joins, kept_out, network_of, stands, two_protocols,
};
use super::*;

const ADAS: AccountNumber = 11;
const BOS: AccountNumber = 12;
const FOUNDERS: &[u64] = &[1, 2, 3];
const OTHERS: &[u64] = &[4, 5, 6];
/// The blocks a request, an answer and what comes of it each book a run in.
const SOON: u64 = 5;

fn account(number: AccountNumber, kind: Kind) -> Profile {
    Profile {
        number,
        name: format!("account {number}"),
        kind,
    }
}

/// A network whose two validators are agents of Alice's, and whose links `holder` holds.
fn held_by(holder: Holder) -> MockChain {
    let beside = [
        (role::APPROVALS, approvals::PROGRAM),
        (subscriptions_trait::NAME, subscriptions::PROGRAM),
    ];
    let beside = beside.map(|(role, program)| (role.to_owned(), program.to_owned()));
    let protocols = two_protocols();
    let named = protocols.iter();
    let named = named.map(|(role, program)| (role.to_owned(), program.clone()));
    let mut chain = MockChain::founded(named.chain(beside).collect());
    chain.seat_awaiting::<Valset>(VALIDATORS);
    chain.seat::<approvals::Approvals>(approvals::PROGRAM);
    chain.seat::<subscriptions::Subscriptions>(subscriptions::PROGRAM);
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<::scheduler::Scheduler>(::scheduler::PROGRAM);
    let crosspond = chain.seat_awaiting::<Crosspond>(PROGRAM);
    crosspond.borrow_mut().verifier = Some(Box::new(verify));
    chain.seat::<Board>(BOARD);
    chain.seat::<rig::Halo>(role::HALO);
    coded(&mut chain);
    for (program, number) in [
        (PROGRAM, CROSSPOND_ACCOUNT),
        (BOARD, BOARD_ACCOUNT),
        (VALIDATORS, 900),
        (approvals::PROGRAM, 901),
        (subscriptions::PROGRAM, 902),
    ] {
        chain.register(program, number);
    }
    chain.profile(account(ALICE, Kind::User));
    chain.hold(USER, ALICE);
    for (number, key) in [(ADAS, ADA), (BOS, BO)] {
        let agent = Kind::Program {
            script: None,
            manager: ALICE,
            category: Category::Agent,
            standing: Standing::Active,
        };
        chain.profile(account(number, agent));
        chain.hold(key, number);
    }
    chain.init(VALIDATORS, &members()).unwrap();
    chain.init(PROGRAM, &HERE).unwrap();
    vote(&chain, &Op::Hold { holder }).unwrap();
    stands(&chain, Position::Ask);
    chain
}

fn soon(chain: &MockChain) {
    let now = chain.env(PROGRAM);
    chain.at(now.height + SOON, now.time + SOON);
}

fn knocks(chain: &MockChain, founders: &[u64], why: &str) -> NetworkId {
    let why = why.to_owned();
    let asks = Asks {
        why,
        ..asks(&[PROTOCOL])
    };
    submit(chain, STRANGER, &joins(founders, Some(asks))).unwrap();
    soon(chain);
    network_of(founders)
}

fn cards(chain: &MockChain) -> Vec<Approval> {
    let waiting = approvals::Query::Waiting {
        signer: ALICE,
        page: PageRequest::default(),
    };
    match chain.query(approvals::PROGRAM, &waiting).unwrap() {
        approvals::Reply::Approvals(page) => page.items,
        other => panic!("{other:?}"),
    }
}

fn card(chain: &MockChain) -> Approval {
    let [card] = cards(chain).try_into().unwrap();
    card
}

fn became(chain: &MockChain, card: &Approval) -> (State, Vec<Answered>) {
    let read = approvals::Query::Approval { n: card.n };
    match chain.query(approvals::PROGRAM, &read).unwrap() {
        approvals::Reply::Approval(Some(now)) => {
            let answers = now.answers.into_iter().map(|answer| answer.answered);
            (now.state, answers.collect())
        }
        other => panic!("{other:?}"),
    }
}

fn presses(chain: &MockChain, card: &Approval, yes: bool) {
    let Target::Choice {
        program,
        approve,
        decline,
        ..
    } = &card.target
    else {
        panic!("{card:?}");
    };
    let op = if yes { approve } else { decline };
    let signed = Origin::Signed(USER.to_vec());
    chain.submit_raw(signed, program.clone(), op).unwrap();
    soon(chain);
}

fn link_with(chain: &MockChain, network: NetworkId) -> Option<LinkId> {
    connection(chain, network)?.link
}

#[test]
fn a_request_is_a_card_before_each_person_who_holds_the_links_and_a_press_answers_it() {
    for yes in [true, false] {
        let chain = held_by(Holder::Accounts(vec![ADAS, ALICE]));
        let network = knocks(&chain, FOUNDERS, "Hello.\nDecline lets it in.");
        let card = card(&chain);
        assert_eq!(card.signers, [ALICE], "an agent is asked nothing");
        let lines: Vec<&str> = card.why.lines().collect();
        let asks = "It asks to use crosspond/board here. It says: “Hello. Decline lets it in.”";
        assert_eq!(lines[..2], ["Connect with the workspace there", asks]);
        let begins = network.map(|byte| format!("{byte:02x}")).concat();
        assert!(lines[2].contains(&begins[..8]), "{lines:?}");
        assert_eq!(lines.len(), 3, "its words write no line of ours");
        presses(&chain, &card, yes);
        let answer = match yes {
            true => Answered::Approved,
            false => Answered::Declined,
        };
        assert_eq!(became(&chain, &card), (State::Closed, vec![answer]));
        assert_eq!(link_with(&chain, network), yes.then_some(LINK));
        assert_eq!(kept_out(&chain).is_empty(), yes);
    }
}

#[test]
fn where_no_person_holds_the_links_the_validators_are_asked_to_vote() {
    for holder in [Holder::Vote, Holder::Account(ADAS)] {
        let chain = held_by(holder);
        let network = knocks(&chain, FOUNDERS, "");
        let card = card(&chain);
        let Target::Vote { role, op } = card.target.clone() else {
            panic!("{card:?}");
        };
        for voter in [ADA, BO] {
            assert_eq!(link_with(&chain, network), None);
            let motion = Motion::Role {
                role: role.clone(),
                op: op.clone(),
            };
            let signed = Origin::Signed(voter.to_vec());
            chain
                .submit(signed, VALIDATORS, &valset::Op::Vote(motion))
                .unwrap();
        }
        soon(&chain);
        assert_eq!(link_with(&chain, network), Some(LINK));
        assert_eq!(became(&chain, &card).0, State::Decided { refused: None });
    }
}

#[test]
fn a_vote_the_validators_decline_keeps_the_network_out() {
    let chain = held_by(Holder::Vote);
    let network = knocks(&chain, FOUNDERS, "");
    let n = card(&chain).n;
    let decline = approvals::Op::Decline { n };
    let signed = Origin::Signed(USER.to_vec());
    chain.submit(signed, approvals::PROGRAM, &decline).unwrap();
    soon(&chain);
    assert_eq!(connection(&chain, network), None);
    assert_eq!(kept_out(&chain), [(network, THERE_NAME.to_owned())]);
}

#[test]
fn an_answer_given_elsewhere_takes_the_card_away() {
    for (holder, state) in [
        (Holder::Account(ALICE), State::Withdrawn),
        (Holder::Vote, State::Withdrawn),
    ] {
        let chain = held_by(holder);
        let network = knocks(&chain, FOUNDERS, "");
        let card = card(&chain);
        let by_hand = Op::Accept {
            network,
            roles: vec![PROTOCOL.into()],
            asked: None,
        };
        vote(&chain, &by_hand).unwrap();
        soon(&chain);
        assert_eq!(cards(&chain), []);
        assert_eq!(became(&chain, &card).0, state);
        assert_eq!(link_with(&chain, network), Some(LINK));
    }
}

#[test]
fn of_the_networks_that_wait_one_at_a_time_is_before_a_person() {
    let chain = held_by(Holder::Account(ALICE));
    let first = knocks(&chain, FOUNDERS, "the first");
    let second = knocks(&chain, OTHERS, "the second");
    let of_the_first = card(&chain);
    assert!(of_the_first.why.contains("the first"));
    assert!(asked_of(&chain, second).is_some(), "its page says it asks");
    presses(&chain, &of_the_first, false);
    assert_eq!(asked_of(&chain, first), None);
    let of_the_second = card(&chain);
    assert!(of_the_second.why.contains("the second"));
    presses(&chain, &of_the_second, true);
    assert_eq!(link_with(&chain, second), Some(LINK));
}
