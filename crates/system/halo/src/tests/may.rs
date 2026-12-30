//! A program does nothing on a computer that the computer's owner has not placed it there with, by the
//! program's name and the power's: no vote, no new grants row, no placement of another program and no
//! upgrade of halo gives it more, and what one was given ends with its slot.

use ::program::{Error, ExecCtx, MockChain, MockHost, Origin, Program as _, code};
use abi::carrier::halo;
use halo_contract::tables::{GRANTS, MAY, OWNER_GRANTS};
use identity_contract::mock::HostIdentity as _;

use super::older::does;
use super::slots::{
    DEPLOYER, OPERATOR, OPERATOR_KEY, OUTSIDER, as_node, granting, hosting, nobody_new, placed,
    placement, places, terms, what_speaks_to_the_network,
};
use super::{PLACER, STRANGER, as_key, enacted, key, owned_by};
use crate::may::{ALL_SAID, note_a_page};
use crate::placements::OPTIONAL;
use crate::{Callers, Capability, Grants, Halo, Op, PROGRAM, ProgramMay, Query, Reply};

const NODE: u8 = 20;
const EGRESS: &str = "egress";
const COMPUTE: &str = "compute";
const BUILDS: [Capability; 2] = [Capability::Process, Capability::Workdir];

/// A computer where nothing runs yet.
pub(super) fn owned() -> MockChain {
    let chain = placed();
    owned_by(&chain, NODE, OPERATOR);
    chain
}

pub(super) fn row(grants: &[Capability]) -> Grants {
    Grants {
        grants: grants.to_vec(),
        targets: Vec::new(),
    }
}

pub(super) fn beside(program: &str, add: &[Capability]) -> Op {
    Op::ChangeOptional {
        program: program.into(),
        add: add.to_vec(),
        remove: Vec::new(),
    }
}

fn puts(chain: &MockChain, program: &str, does: &[Capability]) -> Result<(), Error> {
    places(chain, OPERATOR_KEY, NODE, program, does, nobody_new())
}

fn takes_off(chain: &MockChain, id: u64) {
    let unplace = Op::Unplace { id };
    chain
        .submit(as_key(OPERATOR_KEY), PROGRAM, &unplace)
        .unwrap();
}

pub(super) fn said(chain: &MockChain) -> Vec<(String, Vec<Capability>)> {
    let asked = Query::May {
        node: key(NODE),
        after: None,
        limit: None,
    };
    let programs = match chain.query(PROGRAM, &asked).unwrap() {
        Reply::May { programs, .. } => programs,
        other => panic!("May answers what each program may do, not {other:?}"),
    };
    let each = programs.into_iter();
    each.map(|ProgramMay { program, may }| (program, may))
        .collect()
}

#[test]
fn a_program_runs_only_once_its_owner_placed_it_with_all_it_needs() {
    let chain = owned();
    puts(&chain, EGRESS, &[Capability::Http]).unwrap();
    let nothing: &[Capability] = &[];
    for part in [nothing, &BUILDS[..1]] {
        let refused = puts(&chain, COMPUTE, part).unwrap_err();
        assert_eq!(refused.code, code::WRONG_STATE);
        assert!(refused.message.contains(r#"{"place":{"#), "{refused}");
        assert_eq!(does(&chain, COMPUTE).stands, None);
    }
    puts(&chain, COMPUTE, &BUILDS).unwrap();
    assert_eq!(placement(&chain, 1).unwrap().grants, BUILDS);
}

#[test]
fn only_the_computers_owner_places_and_only_a_program_the_vote_lets_run_on_nodes() {
    let chain = owned();
    for by in [DEPLOYER, OUTSIDER] {
        let refused = places(&chain, by, NODE, COMPUTE, &BUILDS, nobody_new()).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED, "{by}");
    }
    let voted = Op::Place {
        node: key(NODE),
        program: COMPUTE.into(),
        does: BUILDS.to_vec(),
        callers: Callers::Everyone,
    };
    enacted(&chain, &voted).unwrap_err();
    let of_no_row = puts(&chain, "chat", &BUILDS).unwrap_err();
    assert_eq!(of_no_row.code, code::NOT_FOUND);
    assert_eq!(said(&chain), []);
}

#[test]
fn nobody_places_opens_or_lets_in_as_the_owner_and_whoever_they_entrusted_may_take_away() {
    let chain = owned();
    puts(&chain, COMPUTE, &BUILDS).unwrap();
    let host = chain.host(PROGRAM);
    let as_the_owner = host.sent_for(OPERATOR, STRANGER, chain.env(PROGRAM));
    let ctx = host.exec(as_the_owner);
    let places_egress = Op::Place {
        node: key(NODE),
        program: EGRESS.into(),
        does: vec![Capability::Http],
        callers: nobody_new(),
    };
    let opens = |open| Op::OpenMachine {
        node: key(NODE),
        open,
    };
    let callers = |add_callers, remove_callers| Op::ChangeTerms {
        id: 0,
        add_labels: Vec::new(),
        remove_labels: Vec::new(),
        reserved: None,
        add_callers,
        remove_callers,
    };
    let network_places = Op::Attach {
        node: key(NODE),
        attached: true,
    };
    let lends = Op::LendTo {
        add: vec![PLACER],
        remove: vec![],
    };
    for more in [
        places_egress,
        opens(true),
        callers(vec![PLACER], vec![]),
        network_places,
        lends,
    ] {
        let refused = host.refused(|| Halo::execute(&ctx, more.clone()));
        assert_eq!(refused.code, code::UNAUTHORIZED, "{more:?}");
        assert!(refused.message.contains("in person"), "{refused}");
    }
    assert_eq!(said(&chain), [(COMPUTE.to_owned(), BUILDS.to_vec())]);
    Halo::execute(&ctx, opens(false)).unwrap();
    Halo::execute(&ctx, callers(vec![], vec![OPERATOR])).unwrap();
    assert_eq!(terms(&chain, 0).unwrap().callers, Some(Vec::new()));
    Halo::execute(&ctx, Op::Unplace { id: 0 }).unwrap();
    assert_eq!(said(&chain), []);
}

#[test]
fn a_vote_that_adds_a_power_waits_for_the_owner_of_each_computer_the_program_runs_on() {
    let chain = owned();
    puts(&chain, COMPUTE, &BUILDS).unwrap();
    let commands = granting(
        COMPUTE,
        Some(row(&[BUILDS[0], BUILDS[1], Capability::Shell])),
    );
    let refused = enacted(&chain, &commands).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    let signs = format!(r#"account {OPERATOR} sends {{"place""#);
    assert!(refused.message.contains(&signs), "{refused}");
    assert_eq!(placement(&chain, 0).unwrap().grants, BUILDS);
    let speaks = granting(
        COMPUTE,
        Some(row(&[BUILDS[0], BUILDS[1], Capability::Submit])),
    );
    enacted(&chain, &speaks).expect("what speaks to the network is no power over a computer");
    puts(&chain, COMPUTE, &[Capability::Shell]).unwrap();
    enacted(&chain, &commands).unwrap();
    let does = placement(&chain, 0).unwrap().grants;
    assert!(does.contains(&Capability::Shell), "{does:?}");
}

#[test]
fn placing_one_program_hands_another_nothing_whichever_comes_first() {
    let chain = owned();
    puts(&chain, EGRESS, &[Capability::Http]).unwrap();
    let shell = [Capability::Shell];
    let with_shell = [&BUILDS[..], &shell].concat();
    puts(&chain, COMPUTE, &with_shell).unwrap();
    let after = enacted(&chain, &beside(EGRESS, &shell)).unwrap_err();
    assert_eq!(after.code, code::WRONG_STATE);
    takes_off(&chain, 1);
    enacted(&chain, &beside(EGRESS, &shell)).unwrap();
    let before = puts(&chain, COMPUTE, &with_shell).unwrap_err();
    assert!(before.message.contains(EGRESS), "{before}");
    let does = placement(&chain, 0).unwrap().grants;
    assert_eq!(does, [Capability::Http, Capability::Lane]);
}

#[test]
fn a_program_taken_off_and_placed_with_less_does_less() {
    let chain = owned();
    enacted(&chain, &beside(EGRESS, &[Capability::Screen])).unwrap();
    as_node(
        &chain,
        NODE,
        halo::Act::Describe {
            accepts: Capability::ALL.to_vec(),
        },
    )
    .unwrap();
    puts(&chain, EGRESS, &[Capability::Http, Capability::Screen]).unwrap();
    let does = placement(&chain, 0).unwrap().grants;
    assert!(does.contains(&Capability::Screen), "{does:?}");
    takes_off(&chain, 0);
    assert_eq!(said(&chain), []);
    puts(&chain, EGRESS, &[Capability::Http]).unwrap();
    let does = placement(&chain, 1).unwrap().grants;
    assert_eq!(does, [Capability::Http, Capability::Lane]);
}

#[test]
fn a_computer_that_changes_hands_does_nothing_its_new_owner_has_not_placed_there() {
    let chain = owned();
    puts(&chain, COMPUTE, &BUILDS).unwrap();
    let network_places = Op::Attach {
        node: key(NODE),
        attached: true,
    };
    chain
        .submit(as_key(OPERATOR_KEY), PROGRAM, &network_places)
        .unwrap();
    let kept = [(COMPUTE.to_owned(), BUILDS.to_vec())];
    owned_by(&chain, NODE, OPERATOR);
    assert_eq!(said(&chain), kept);
    assert_eq!(placement(&chain, 0).unwrap().grants, BUILDS);
    assert!(hosting(&chain, NODE).unwrap().chain_places);
    owned_by(&chain, NODE, STRANGER);
    assert_eq!((placement(&chain, 0), said(&chain)), (None, Vec::new()));
    let now = hosting(&chain, NODE).unwrap();
    assert!(!now.chain_places);
    assert_eq!(now.allowed, what_speaks_to_the_network());
}

#[test]
fn what_a_program_was_placed_with_ends_with_its_slot_whatever_ends_that() {
    let ends: [fn(&MockChain); 5] = [
        |chain| takes_off(chain, 0),
        |chain| as_node(chain, NODE, halo::Act::Unplace { id: 0 }).unwrap(),
        |chain| {
            let itself = Origin::Program(COMPUTE.into());
            chain
                .submit(itself, PROGRAM, &Op::Unplace { id: 0 })
                .unwrap();
        },
        |chain| {
            chain.submit(as_key(NODE), PROGRAM, &Op::Leave).unwrap();
        },
        |chain| owned_by(chain, NODE, STRANGER),
    ];
    for end in ends {
        let chain = owned();
        puts(&chain, COMPUTE, &BUILDS).unwrap();
        end(&chain);
        owned_by(&chain, NODE, OPERATOR);
        assert_eq!((placement(&chain, 0), said(&chain)), (None, Vec::new()));
        let takes = hosting(&chain, NODE).unwrap().allowed;
        assert_eq!(takes, what_speaks_to_the_network());
    }
}

#[test]
fn an_upgrade_notes_what_each_slot_ran_with_as_its_yes_but_a_shell_it_got_beside_its_row() {
    let chain = owned();
    puts(&chain, COMPUTE, &BUILDS).unwrap();
    puts(&chain, EGRESS, &[Capability::Http]).unwrap();
    let ctx = chain.host(PROGRAM).exec(MockHost::env(PROGRAM));
    let as_before_halo_asked = [
        Capability::Http,
        Capability::Secrets,
        Capability::Process,
        Capability::Workdir,
        Capability::Submit,
        Capability::Lane,
        Capability::Shell,
    ];
    OWNER_GRANTS.put(&ctx, &key(NODE), &as_before_halo_asked.to_vec());
    let beside = vec![Capability::Secrets, Capability::Shell, Capability::Screen];
    OPTIONAL.put(&ctx, &EGRESS.to_owned(), &beside);
    ALL_SAID.remove(&ctx);
    for program in [COMPUTE, EGRESS] {
        MAY.remove(&ctx, &(program.to_owned(), key(NODE)));
    }
    let ran = placement(&chain, 1).unwrap().grants;
    assert!(ran.contains(&Capability::Shell), "{ran:?}");
    let early = puts(&chain, COMPUTE, &[Capability::Shell]).unwrap_err();
    assert_eq!(early.code, code::WRONG_STATE);
    noted(&ctx);
    let web_and_keys = vec![Capability::Http, Capability::Secrets];
    let kept = [
        (COMPUTE.to_owned(), BUILDS.to_vec()),
        (EGRESS.to_owned(), web_and_keys),
    ];
    assert_eq!(said(&chain), kept);
    assert_eq!(placement(&chain, 0).unwrap().grants, BUILDS);
    let runs = placement(&chain, 1).unwrap().grants;
    assert!(!runs.contains(&Capability::Shell), "{runs:?}");
    let left = [Capability::Secrets, Capability::Screen];
    assert_eq!(
        OPTIONAL.get(&ctx, &EGRESS.to_owned()).unwrap().unwrap(),
        left
    );
}

#[test]
fn an_upgrade_ends_a_slot_whose_owner_kept_back_something_it_needs() {
    let chain = owned();
    puts(&chain, COMPUTE, &BUILDS).unwrap();
    let ctx = chain.host(PROGRAM).exec(MockHost::env(PROGRAM));
    let commands = row(&[BUILDS[0], BUILDS[1], Capability::Shell]);
    GRANTS.put(&ctx, &COMPUTE.to_owned(), &commands);
    MAY.remove(&ctx, &(COMPUTE.to_owned(), key(NODE)));
    ALL_SAID.remove(&ctx);
    assert_eq!(said(&chain), []);
    noted(&ctx);
    assert_eq!((placement(&chain, 0), said(&chain)), (None, Vec::new()));
}

fn noted(ctx: &ExecCtx) {
    let mut after = None;
    loop {
        after = note_a_page(ctx, after, 1).unwrap();
        if after.is_none() {
            break;
        }
    }
}

#[test]
fn a_slot_an_earlier_halo_handed_more_than_its_owners_yes_ends_when_this_one_is_back() {
    let chain = owned();
    puts(&chain, COMPUTE, &BUILDS).unwrap();
    puts(&chain, EGRESS, &[Capability::Http]).unwrap();
    let ctx = chain.host(PROGRAM).exec(MockHost::env(PROGRAM));
    let commands = row(&[BUILDS[0], BUILDS[1], Capability::Shell]);
    GRANTS.put(&ctx, &COMPUTE.to_owned(), &commands);
    let node = key(NODE);
    let mut takes = OWNER_GRANTS.get(&ctx, &node).unwrap().unwrap();
    takes.push(Capability::Shell);
    OWNER_GRANTS.put(&ctx, &node, &takes);
    ALL_SAID.remove(&ctx);
    noted(&ctx);
    assert_eq!(placement(&chain, 0), None);
    let does = placement(&chain, 1).unwrap().grants;
    assert_eq!(does, [Capability::Http, Capability::Lane]);
    let kept = [(EGRESS.to_owned(), vec![Capability::Http])];
    assert_eq!(said(&chain), kept);
}
