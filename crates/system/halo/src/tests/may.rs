//! A program does nothing on a computer that the computer's owner has not said yes to, by the program's
//! name and the power's: no vote, no placer, no new grants row, no yes to another program and no upgrade
//! of halo gives it one.

use ::program::{Error, ExecCtx, MockChain, MockHost, Program as _, code};
use abi::carrier::halo;
use halo_contract::tables::{GRANTS, MAY, OWNER_GRANTS};
use identity_contract::mock::HostIdentity as _;

use super::owners::does;
use super::slots::{
    DEPLOYER, OPERATOR, OPERATOR_KEY, OUTSIDER, all_of, allow, as_node, attach, granting, hosting,
    lets, place, placed, placement, took, what_speaks_to_the_network,
};
use super::{STRANGER, as_key, enacted, key, owned_by};
use crate::may::{ALL_SAID, note_a_page};
use crate::placements::OPTIONAL;
use crate::{Capability, Grants, Halo, Op, PROGRAM, ProgramMay, Query, Reply};

const NODE: u8 = 20;
const EGRESS: &str = "egress";
const COMPUTE: &str = "compute";
const BUILDS: [Capability; 2] = [Capability::Process, Capability::Workdir];
const LOOPBACK: [Capability; 1] = [Capability::Loopback];

/// A computer the chain may place on, whose owner has said yes to nothing.
pub(super) fn attached() -> MockChain {
    let chain = placed();
    owned_by(&chain, NODE, OPERATOR);
    attach(&chain, OPERATOR_KEY, NODE, true).unwrap();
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

pub(super) fn less(program: &str, remove: &[Capability]) -> Op {
    Op::AllowProgram {
        node: key(NODE),
        program: program.into(),
        add: Vec::new(),
        remove: remove.to_vec(),
    }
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
fn whoever_places_a_program_it_runs_only_once_the_owner_said_yes_to_it_and_to_all_it_does() {
    let voted = Op::PlaceOn {
        node: key(NODE),
        program: COMPUTE.into(),
        folder: None,
    };
    let places = |chain: &MockChain| {
        [
            enacted(chain, &voted),
            place(chain, DEPLOYER, NODE, COMPUTE),
            place(chain, OPERATOR_KEY, NODE, COMPUTE),
        ]
    };
    let chain = attached();
    lets(&chain, OPERATOR_KEY, NODE, EGRESS, &BUILDS).unwrap();
    let nothing: &[Capability] = &[];
    for part in [nothing, &BUILDS[..1]] {
        lets(&chain, OPERATOR_KEY, NODE, COMPUTE, part).unwrap();
        for refused in places(&chain) {
            let refused = refused.unwrap_err();
            assert_eq!(refused.code, code::WRONG_STATE);
            assert!(refused.message.contains("allow_program"), "{refused}");
            assert_eq!(placement(&chain, 0), None);
        }
    }
    lets(&chain, OPERATOR_KEY, NODE, COMPUTE, &BUILDS).unwrap();
    for lands in places(&chain) {
        lands.unwrap();
    }
    assert_eq!(placement(&chain, 0).unwrap().grants, BUILDS);
}

#[test]
fn only_the_computers_owner_says_yes_and_only_to_a_program_the_vote_lets_run_on_nodes() {
    let chain = attached();
    for by in [DEPLOYER, OUTSIDER] {
        let refused = lets(&chain, by, NODE, COMPUTE, &BUILDS).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED, "{by}");
    }
    let voted = Op::AllowProgram {
        node: key(NODE),
        program: COMPUTE.into(),
        add: BUILDS.to_vec(),
        remove: Vec::new(),
    };
    enacted(&chain, &voted).unwrap_err();
    let of_no_row = lets(&chain, OPERATOR_KEY, NODE, "chat", &BUILDS).unwrap_err();
    assert_eq!(of_no_row.code, code::NOT_FOUND);
    assert_eq!(said(&chain), []);
}

#[test]
fn nobody_says_yes_as_the_owner_and_whoever_they_entrusted_may_take_back() {
    let chain = attached();
    lets(&chain, OPERATOR_KEY, NODE, COMPUTE, &BUILDS).unwrap();
    let host = chain.host(PROGRAM);
    let as_the_owner = host.sent_for(OPERATOR, STRANGER, chain.env(PROGRAM));
    let ctx = host.exec(as_the_owner);
    let more = Op::AllowProgram {
        node: key(NODE),
        program: EGRESS.into(),
        add: BUILDS.to_vec(),
        remove: Vec::new(),
    };
    let refused = host.refused(|| Halo::execute(&ctx, more));
    assert_eq!(refused.code, code::UNAUTHORIZED);
    assert_eq!(said(&chain), [(COMPUTE.to_owned(), BUILDS.to_vec())]);
    Halo::execute(&ctx, less(COMPUTE, &BUILDS)).unwrap();
    assert_eq!(said(&chain), []);
}

#[test]
fn a_vote_that_adds_a_power_waits_for_the_yes_of_each_computer_the_program_runs_on() {
    let chain = attached();
    lets(&chain, OPERATOR_KEY, NODE, COMPUTE, &BUILDS).unwrap();
    place(&chain, DEPLOYER, NODE, COMPUTE).unwrap();
    let commands = granting(
        COMPUTE,
        Some(row(&[BUILDS[0], BUILDS[1], Capability::Shell])),
    );
    let refused = enacted(&chain, &commands).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    let signs = format!("account {OPERATOR} sends {{\"allow_program\"");
    assert!(refused.message.contains(&signs), "{refused}");
    assert_eq!(placement(&chain, 0).unwrap().grants, BUILDS);
    let speaks = granting(
        COMPUTE,
        Some(row(&[BUILDS[0], BUILDS[1], Capability::Submit])),
    );
    enacted(&chain, &speaks).expect("what speaks to the network is no power over a computer");
    lets(&chain, OPERATOR_KEY, NODE, COMPUTE, &[Capability::Shell]).unwrap();
    enacted(&chain, &commands).unwrap();
    let does = placement(&chain, 0).unwrap().grants;
    assert!(does.contains(&Capability::Shell), "{does:?}");
}

#[test]
fn a_yes_to_one_program_hands_another_nothing_whichever_comes_first() {
    let chain = attached();
    lets(&chain, OPERATOR_KEY, NODE, EGRESS, &[Capability::Http]).unwrap();
    place(&chain, DEPLOYER, NODE, EGRESS).unwrap();
    let shell = [Capability::Shell];
    lets(&chain, OPERATOR_KEY, NODE, COMPUTE, &shell).unwrap();
    let after = enacted(&chain, &beside(EGRESS, &shell)).unwrap_err();
    assert_eq!(after.code, code::WRONG_STATE);
    took(&chain, OPERATOR_KEY, &less(COMPUTE, &shell)).unwrap();
    enacted(&chain, &beside(EGRESS, &shell)).unwrap();
    let before = lets(&chain, OPERATOR_KEY, NODE, COMPUTE, &shell).unwrap_err();
    assert!(before.message.contains(EGRESS), "{before}");
    let listed = allow(&chain, OPERATOR_KEY, NODE, Capability::ALL.to_vec()).unwrap_err();
    assert!(listed.message.contains(EGRESS), "{listed}");
    let does = placement(&chain, 0).unwrap().grants;
    assert_eq!(does, [Capability::Http, Capability::Lane]);
}

#[test]
fn what_an_owner_takes_back_is_gone_there_and_what_the_program_needs_takes_its_slot_along() {
    let chain = attached();
    enacted(&chain, &beside(EGRESS, &[Capability::Screen])).unwrap();
    let all = [Capability::Http, Capability::Screen];
    lets(&chain, OPERATOR_KEY, NODE, EGRESS, &all).unwrap();
    tells(&chain, &Capability::ALL);
    place(&chain, DEPLOYER, NODE, EGRESS).unwrap();
    let no_screen = less(EGRESS, &[Capability::Screen]);
    assert_eq!(took(&chain, OPERATOR_KEY, &no_screen).unwrap(), all_of(&[]));
    let does = placement(&chain, 0).unwrap().grants;
    assert_eq!(does, [Capability::Http, Capability::Lane]);
    assert!(!hosting(&chain, NODE).unwrap().allowed.contains(&all[1]));
    let no_web = less(EGRESS, &[Capability::Http]);
    assert_eq!(took(&chain, OPERATOR_KEY, &no_web).unwrap(), all_of(&[0]));
    assert_eq!((placement(&chain, 0), said(&chain)), (None, Vec::new()));
}

#[test]
fn a_yes_taken_back_ends_the_slot_another_programs_yes_would_still_hand_it() {
    let chain = attached();
    let web = [Capability::Http];
    enacted(&chain, &granting(EGRESS, Some(row(&[Capability::Submit])))).unwrap();
    enacted(&chain, &beside(EGRESS, &web)).unwrap();
    enacted(&chain, &granting(COMPUTE, Some(row(&web)))).unwrap();
    for program in [EGRESS, COMPUTE] {
        lets(&chain, OPERATOR_KEY, NODE, program, &web).unwrap();
        place(&chain, DEPLOYER, NODE, program).unwrap();
    }
    let back = took(&chain, OPERATOR_KEY, &less(EGRESS, &web)).unwrap();
    assert_eq!(back, all_of(&[0]));
    assert_eq!(placement(&chain, 1).unwrap().grants, web);
    assert_eq!(said(&chain), [(COMPUTE.to_owned(), web.to_vec())]);
}

/// Its computer tells that it can do `accepts` and nothing else.
fn tells(chain: &MockChain, accepts: &[Capability]) {
    let accepts = accepts.to_vec();
    as_node(chain, NODE, halo::Act::Describe { accepts }).unwrap();
}

#[test]
fn what_only_the_owner_gives_reaches_a_program_only_where_they_placed_it_themselves() {
    let chain = attached();
    let own = [Capability::Http, Capability::Lane];
    let with_it = [Capability::Http, Capability::Lane, Capability::Loopback];
    tells(&chain, &own);
    enacted(&chain, &beside(EGRESS, &LOOPBACK)).unwrap();
    let all = [Capability::Http, Capability::Loopback];
    lets(&chain, OPERATOR_KEY, NODE, EGRESS, &all).unwrap();
    let voted = |folder: Option<&str>| Op::PlaceOn {
        node: key(NODE),
        program: EGRESS.into(),
        folder: folder.map(str::to_owned),
    };
    let refuses = |refused: Result<(), Error>| {
        let refused = refused.unwrap_err();
        assert_eq!(refused.code, code::WRONG_STATE);
        let ask = format!("Ask account {OPERATOR} to send this op");
        assert!(refused.message.ends_with(&ask), "{refused}");
    };
    refuses(enacted(&chain, &voted(None)));
    refuses(place(&chain, DEPLOYER, NODE, EGRESS));
    place(&chain, OPERATOR_KEY, NODE, EGRESS).unwrap();
    let does = || placement(&chain, 0).unwrap().grants;
    assert_eq!(does(), own, "the computer has not told that it can");
    tells(&chain, &with_it);
    assert_eq!(does(), with_it);
    refuses(enacted(&chain, &voted(Some("elsewhere"))));
    assert_eq!(does(), with_it);
    let no_more = took(&chain, OPERATOR_KEY, &less(EGRESS, &LOOPBACK)).unwrap();
    assert_eq!((no_more, does()), (all_of(&[]), own.to_vec()));
}

#[test]
fn a_program_somebody_else_placed_gets_nothing_that_only_the_owner_gives() {
    let chain = attached();
    lets(&chain, OPERATOR_KEY, NODE, EGRESS, &[Capability::Http]).unwrap();
    place(&chain, DEPLOYER, NODE, EGRESS).unwrap();
    let offered = beside(EGRESS, &LOOPBACK);
    lets(&chain, OPERATOR_KEY, NODE, COMPUTE, &LOOPBACK).unwrap();
    let refused = enacted(&chain, &offered).unwrap_err();
    let whose = format!("account {OPERATOR} places it themselves first (PlaceFor)");
    assert!(refused.message.ends_with(&whose), "{refused}");
    took(&chain, OPERATOR_KEY, &less(COMPUTE, &LOOPBACK)).unwrap();
    enacted(&chain, &offered).unwrap();
    assert_eq!(does(&chain, EGRESS).asks.0, [], "a yes would end its slot");
    let another = lets(&chain, OPERATOR_KEY, NODE, COMPUTE, &LOOPBACK).unwrap_err();
    assert!(another.message.contains("PlaceFor"), "{another}");
    let own = [Capability::Http, Capability::Lane];
    tells(&chain, &Capability::ALL);
    assert_eq!(placement(&chain, 0).unwrap().grants, own);
    let yes = lets(&chain, OPERATOR_KEY, NODE, EGRESS, &LOOPBACK).unwrap();
    assert_eq!((yes, placement(&chain, 0)), (all_of(&[0]), None));
    place(&chain, OPERATOR_KEY, NODE, EGRESS).unwrap();
    let theirs = placement(&chain, 1).unwrap().grants;
    assert_eq!(theirs, [&own[..], &LOOPBACK].concat());
    owned_by(&chain, NODE, STRANGER);
    assert_eq!((placement(&chain, 1), said(&chain)), (None, Vec::new()));
}

#[test]
fn a_slot_whose_owner_says_whom_it_answers_is_theirs_and_may_be_given_what_only_they_give() {
    let chain = attached();
    enacted(&chain, &beside(EGRESS, &LOOPBACK)).unwrap();
    tells(&chain, &Capability::ALL);
    lets(&chain, OPERATOR_KEY, NODE, EGRESS, &[Capability::Http]).unwrap();
    place(&chain, DEPLOYER, NODE, EGRESS).unwrap();
    let ruled = Op::PlaceFor {
        node: key(NODE),
        program: EGRESS.into(),
        callers: Some(vec![OPERATOR]),
    };
    for (by, asks) in [(DEPLOYER, &[][..]), (OPERATOR_KEY, &LOOPBACK)] {
        chain.submit(as_key(by), PROGRAM, &ruled).unwrap();
        assert_eq!(does(&chain, EGRESS).asks.0, asks, "ruled by {by}");
    }
    let yes = lets(&chain, OPERATOR_KEY, NODE, EGRESS, &LOOPBACK).unwrap();
    assert_eq!(yes, all_of(&[]), "it goes on as it stood");
    let handed = [Capability::Http, Capability::Lane, Capability::Loopback];
    assert_eq!(placement(&chain, 0).unwrap().grants, handed);
}

#[test]
fn a_computer_that_changes_hands_does_nothing_its_new_owner_has_not_said_yes_to() {
    let chain = attached();
    lets(&chain, OPERATOR_KEY, NODE, COMPUTE, &BUILDS).unwrap();
    place(&chain, DEPLOYER, NODE, COMPUTE).unwrap();
    let kept = [(COMPUTE.to_owned(), BUILDS.to_vec())];
    owned_by(&chain, NODE, OPERATOR);
    assert_eq!(said(&chain), kept);
    assert_eq!(placement(&chain, 0).unwrap().grants, BUILDS);
    owned_by(&chain, NODE, STRANGER);
    assert_eq!((placement(&chain, 0), said(&chain)), (None, Vec::new()));
    let now = hosting(&chain, NODE).unwrap();
    let of_a_new_one = (false, what_speaks_to_the_network());
    assert_eq!((now.chain_places, now.allowed), of_a_new_one);
}

#[test]
fn a_yes_outlives_the_chains_unplacing_and_ends_with_the_owners_own_the_row_or_the_computer() {
    let ends: [fn(&MockChain); 3] = [
        |chain| {
            place(chain, DEPLOYER, NODE, COMPUTE).unwrap();
            took_off(chain, OPERATOR_KEY, 1);
        },
        |chain| {
            enacted(chain, &granting(COMPUTE, None)).unwrap();
            enacted(chain, &granting(COMPUTE, Some(row(&BUILDS)))).unwrap();
        },
        |chain| {
            chain.submit(as_key(NODE), PROGRAM, &Op::Leave).unwrap();
            owned_by(chain, NODE, OPERATOR);
            attach(chain, OPERATOR_KEY, NODE, true).unwrap();
        },
    ];
    for end in ends {
        let chain = attached();
        lets(&chain, OPERATOR_KEY, NODE, COMPUTE, &BUILDS).unwrap();
        place(&chain, DEPLOYER, NODE, COMPUTE).unwrap();
        took_off(&chain, DEPLOYER, 0);
        assert_eq!(said(&chain), [(COMPUTE.to_owned(), BUILDS.to_vec())]);
        end(&chain);
        assert_eq!(said(&chain), []);
        let anew = place(&chain, DEPLOYER, NODE, COMPUTE).unwrap_err();
        assert_eq!(anew.code, code::WRONG_STATE);
    }
}

fn took_off(chain: &MockChain, by: u8, id: u64) {
    let unplace = Op::Unplace { id };
    chain.submit(as_key(by), PROGRAM, &unplace).unwrap();
}

#[test]
fn an_upgrade_notes_what_each_slot_ran_with_as_its_yes_but_a_shell_it_got_beside_its_row() {
    let chain = attached();
    lets(&chain, OPERATOR_KEY, NODE, COMPUTE, &BUILDS).unwrap();
    lets(&chain, OPERATOR_KEY, NODE, EGRESS, &[Capability::Http]).unwrap();
    place(&chain, DEPLOYER, NODE, COMPUTE).unwrap();
    place(&chain, DEPLOYER, NODE, EGRESS).unwrap();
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
    let early = lets(&chain, OPERATOR_KEY, NODE, COMPUTE, &[Capability::Shell]).unwrap_err();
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
    let chain = attached();
    lets(&chain, OPERATOR_KEY, NODE, COMPUTE, &BUILDS).unwrap();
    place(&chain, DEPLOYER, NODE, COMPUTE).unwrap();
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
    let chain = attached();
    lets(&chain, OPERATOR_KEY, NODE, COMPUTE, &BUILDS).unwrap();
    lets(&chain, OPERATOR_KEY, NODE, EGRESS, &[Capability::Http]).unwrap();
    place(&chain, DEPLOYER, NODE, COMPUTE).unwrap();
    place(&chain, DEPLOYER, NODE, EGRESS).unwrap();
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
    let kept = [
        (COMPUTE.to_owned(), BUILDS.to_vec()),
        (EGRESS.to_owned(), vec![Capability::Http]),
    ];
    assert_eq!(said(&chain), kept);
}
