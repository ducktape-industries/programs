//! What whoever set a node's place hears of it later: the trial of these settings, or that none
//! will come.
use abi::open::{Later, Open};
use awaits_role::{Op as Awaits, WorkWent};
use halo_role::{Computer, Lent, Query as Machines, Reply as Machine, Share};
use program::{Cause, Env, MockHost, Origin};

use super::*;

const NODE: [u8; 32] = [7; 32];
const LABEL: Label = [9; 32];

struct Shelf;

impl Kind for Shelf {
    const PROGRAM: &'static str = "shelf";
    const ABOUT: &'static str = "Keeps bodies on a shelf.";
    const ON_A_COMPUTER: OnAComputer = OnAComputer {
        title: "Shelf",
        says: "Keeps bodies on a shelf there.",
        works_for: WorksFor::Unasked,
    };
    const GRANTS: &'static [Capability] = &[];

    fn form() -> Form {
        Form {
            title: "Shelf".to_owned(),
            note: String::new(),
            lane: "shelf/bodies".to_owned(),
            on_the_node: true,
            fields: Vec::new(),
        }
    }
}

struct Halo;

impl Program for Halo {
    const NAME: &'static str = "halo";
    type Op = ();
    type Query = Machines;
    type Reply = Machine;

    fn query(_: &QueryCtx, asked: Machines) -> Result<Machine, Error> {
        let Machines::Computers { .. } = asked else {
            panic!("the program asks halo whose a computer is and nothing else");
        };
        let lent = Lent {
            share: Open::of(&Share::default()),
            most: None,
            anyone: Later(false),
        };
        let computer = Computer {
            key: NODE.to_vec(),
            owner: Some(1),
            since: 1,
            beside: None,
            runs: None,
            lent: Open::of(&lent),
        };
        Ok(Machine::Computers {
            computers: vec![Open::of(&computer)],
            next: None,
        })
    }
}

fn network() -> MockHost {
    let host = MockHost::default();
    host.sibling::<Halo>("halo", &MockHost::default());
    host
}

fn sent(host: &MockHost, origin: Origin, op: Op) -> Vec<Option<WorkWent>> {
    let env = Env {
        cause: Cause::Call { ticket: 7 },
        origin,
        ..MockHost::env(Shelf::PROGRAM)
    };
    Keeps::<Shelf>::execute(&host.exec(env), op).unwrap();
    let of_the_place = |work: Vec<u8>| assert_eq!(work, abi::encode(&NODE.to_vec()));
    let messages = host.take_emissions().into_iter();
    messages
        .map(|message| match abi::decode(&message.payload).unwrap() {
            Awaits::Later { work, .. } => {
                of_the_place(work);
                None
            }
            Awaits::End { work, outcome } => {
                of_the_place(work);
                Some(outcome.went)
            }
            other => panic!("{other:?}"),
        })
        .collect()
}

fn owner(host: &MockHost, op: Op) -> Vec<Option<WorkWent>> {
    sent(host, Origin::Signed(vec![1; 32]), op)
}

fn set() -> Op {
    Op::Set {
        node: NODE.to_vec(),
        settings: Vec::new(),
    }
}

fn tried(host: &MockHost, why: Option<&str>) -> Vec<Option<WorkWent>> {
    let none: Vec<(String, Setting)> = Vec::new();
    let ctx = host.exec(MockHost::env(Shelf::PROGRAM));
    let trial = Op::Tried {
        settings: ctx.sha256(abi::encode(&none)),
        label: why.is_none().then_some(LABEL),
        why: why.map(str::to_owned),
    };
    sent(host, Origin::Signed(NODE.to_vec()), trial)
}

#[test]
fn settings_end_as_the_node_says_of_their_trial_and_once() {
    let host = network();
    assert_eq!(owner(&host, set()), [None]);
    assert_eq!(tried(&host, None), [Some(WorkWent::Done)]);
    assert_eq!(tried(&host, None), [], "the node tries again as it loads");
    assert_eq!(owner(&host, set()), [None]);
    assert_eq!(tried(&host, Some("no disk")), [Some(WorkWent::Failed)]);
}

#[test]
fn settings_never_tried_end_as_newer_ones_or_a_drop_take_their_place() {
    let host = network();
    let drop = Op::Drop {
        node: NODE.to_vec(),
    };
    assert_eq!(owner(&host, set()), [None]);
    assert_eq!(owner(&host, set()), [Some(WorkWent::Withdrawn), None]);
    assert_eq!(owner(&host, drop), [Some(WorkWent::Withdrawn)]);
}
