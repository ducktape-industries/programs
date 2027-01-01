//! What a computer's owner who has a guard says there: by that guard alone what lets a program or somebody
//! in, and by any key of theirs what takes it back.

use ::program::{Error, MockChain, code};

use super::given::powers;
use super::may::{beside, owned, said};
use super::slots::{OPERATOR, OPERATOR_KEY, nobody_new, owners_terms};
use super::{STRANGER, as_key, enacted, key};
use crate::{Callers, Capability, Command, LogSeen, Op, Open, PROGRAM, Share, Terms, counts};

const NODE: u8 = 20;
const FACE: u8 = 90;
const COMPUTE: &str = "compute";
const BUILDS: [Capability; 2] = [Capability::Process, Capability::Workdir];

fn guarded() -> MockChain {
    let chain = owned();
    chain.hold(key(FACE), OPERATOR);
    let answers = chain.identity_answers().unwrap();
    identity_role::mock::guard(answers, OPERATOR, &key(FACE));
    chain
}

fn send(chain: &MockChain, by: u8, op: &Op) -> Result<(), Error> {
    chain.submit(as_key(by), PROGRAM, op).map(drop)
}

fn place(callers: Callers) -> Op {
    Op::Place {
        node: key(NODE),
        program: COMPUTE.into(),
        does: BUILDS.to_vec(),
        callers,
    }
}

fn place_within() -> Op {
    Op::PlaceWithin {
        node: key(NODE),
        program: COMPUTE.into(),
        gives: Open::of(&powers(&BUILDS)),
        callers: nobody_new(),
    }
}

fn take_back(program: &str, taken: &[Capability]) -> Op {
    Op::TakeBack {
        node: key(NODE),
        program: program.into(),
        takes: Open::of(&powers(taken)),
    }
}

fn change_terms(add: &[u64], remove: &[u64]) -> Op {
    Op::ChangeTerms {
        id: 0,
        add_labels: Vec::new(),
        remove_labels: Vec::new(),
        reserved: None,
        add_callers: add.to_vec(),
        remove_callers: remove.to_vec(),
    }
}

fn terms(callers: Option<Vec<u64>>) -> Op {
    let terms = Terms {
        callers,
        ..owners_terms(NODE, OPERATOR)
    };
    Op::Terms {
        id: 0,
        terms: Some(terms),
    }
}

fn open(open: bool) -> Op {
    Op::OpenMachine {
        node: key(NODE),
        open,
    }
}

fn attach(attached: bool) -> Op {
    Op::Attach {
        node: key(NODE),
        attached,
    }
}

fn lend(add: &[u64], remove: &[u64]) -> Op {
    Op::LendTo {
        add: add.to_vec(),
        remove: remove.to_vec(),
    }
}

fn log_readers(add: &[u64], remove: &[u64]) -> Op {
    Op::ChangeLogReaders {
        node: key(NODE),
        add: add.to_vec(),
        remove: remove.to_vec(),
    }
}

fn answers_a_reading(lets: Option<LogSeen>) -> Op {
    Op::AnswerLogAsk {
        node: key(NODE),
        ask: 1,
        lets,
    }
}

fn allow(add: &[Capability], remove: &[Capability]) -> Op {
    Op::AllowProgram {
        node: key(NODE),
        program: COMPUTE.into(),
        add: add.to_vec(),
        remove: remove.to_vec(),
    }
}

fn command() -> Command {
    Command {
        file: "/usr/bin/agent".into(),
        words: Vec::new(),
        parts: None,
        sha256: None,
        folder: "/home/ada/agent".into(),
        connect: Vec::new(),
    }
}

fn approve() -> Op {
    Op::ApproveCommand {
        node: key(NODE),
        program: COMPUTE.into(),
        name: "agent".into(),
        command: command(),
    }
}

fn approve_reaching() -> Op {
    Op::ApproveCommandThatReaches {
        node: key(NODE),
        program: COMPUTE.into(),
        name: "agent".into(),
        command: command(),
        reaches: "192.168.1.9:22".into(),
    }
}

#[test]
fn a_program_or_a_person_comes_onto_a_computer_by_its_owners_guard_alone() {
    let chain = guarded();
    let older = [
        Op::PlaceOn {
            node: key(NODE),
            program: COMPUTE.into(),
            folder: None,
        },
        Op::PlaceFor {
            node: key(NODE),
            program: COMPUTE.into(),
            callers: None,
        },
    ];
    let counted = [
        place(nobody_new()),
        place(Callers::Everyone),
        place_within(),
        open(true),
        attach(true),
        change_terms(&[STRANGER], &[]),
        terms(Some(vec![STRANGER])),
        terms(None),
        Op::Terms { id: 0, terms: None },
        lend(&[STRANGER], &[]),
        allow(&BUILDS, &[]),
        approve(),
        approve_reaching(),
        log_readers(&[STRANGER], &[]),
        answers_a_reading(Some(LogSeen {
            before: 9,
            lines: 8,
            sha256: [7; 32],
        })),
    ];
    for op in counted.iter().chain(&older) {
        assert!(counts(op), "{op:?}");
        let refused = send(&chain, OPERATOR_KEY, op).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED, "{op:?}");
        assert!(
            refused.message.contains("checked that it's you"),
            "{refused}"
        );
    }
    assert_eq!(said(&chain), []);

    send(&chain, FACE, &place(nobody_new())).unwrap();
    assert_eq!(said(&chain), [(COMPUTE.to_owned(), BUILDS.to_vec())]);
    send(&chain, FACE, &open(true)).unwrap();
    send(&chain, FACE, &change_terms(&[STRANGER], &[])).unwrap();
}

#[test]
fn whatever_takes_it_back_goes_by_any_key_of_theirs() {
    let chain = guarded();
    let by_the_guard = [
        place(nobody_new()),
        change_terms(&[STRANGER], &[]),
        open(true),
        attach(true),
        log_readers(&[STRANGER], &[]),
    ];
    for op in &by_the_guard {
        send(&chain, FACE, op).unwrap();
    }
    let limit = Op::LimitUse {
        node: key(NODE),
        to: abi::open::Open::of(&Share::default()),
    };
    let taken_back = [
        change_terms(&[], &[STRANGER]),
        terms(Some(Vec::new())),
        open(false),
        attach(false),
        limit,
        take_back(COMPUTE, &BUILDS[1..]),
        allow(&[], &BUILDS),
        log_readers(&[], &[STRANGER]),
    ];
    assert!(!counts(&answers_a_reading(None)));
    for op in &taken_back {
        assert!(!counts(op), "{op:?}");
        send(&chain, OPERATOR_KEY, op).unwrap();
    }
    send(&chain, FACE, &place(nobody_new())).unwrap();
    let id = 1;
    send(&chain, OPERATOR_KEY, &Op::Unplace { id }).unwrap();
    let node = key(NODE);
    send(&chain, OPERATOR_KEY, &Op::TakeOut { node }).unwrap();
}

#[test]
fn what_the_vote_says_of_a_program_is_nobodys_guards() {
    let chain = guarded();
    let op = beside(COMPUTE, &[Capability::Screen]);
    assert!(!counts(&op));
    enacted(&chain, &op).unwrap();
}
