//! What a computer's owner gave a program there is one row, of that program alone: what its neighbours were
//! given is in none of it, what it lacks waits for the owner, and what is taken back is closed at once. On a
//! computer from before the rows, which opens more than the powers' names say, the owner is told all of it.

use std::iter;

use ::program::{MockChain, code};
use abi::BlobId;
use abi::carrier::halo;
use abi::given::GivenTo;
use abi::open::{Later, Open};

use super::again::runs;
use super::may::{beside, code_that_states, owned, row, said, stated};
use super::older::does;
use super::slots::{
    OPERATOR, OPERATOR_KEY, OUTSIDER, all_of, as_node, describe, gives, granting, nobody_new,
    optional, placement, places, targets, took,
};
use super::{COMPUTE_CODE, as_key, enacted, key, surplus};
use crate::tables::{GIVEN, GIVEN_BY_NAME, MAY};
use crate::upgrade::{MOVES, code_that_lands};
use crate::{Capability, Given, Grants, Op, Opened, PROGRAM, Runs, Servers, gave};
use Capability::*;

const NODE: u8 = 20;
const COMPUTE: &str = "compute";
const EGRESS: &str = "egress";
const BUILDS: [Capability; 2] = [Process, Workdir];

fn reads_rows(chain: &MockChain) {
    let runs = Runs {
        reads_given: Later(true),
        ..runs(false)
    };
    as_node(chain, NODE, halo::Act::Runs(Open::of(&runs))).unwrap();
    describe(chain, NODE, Capability::ALL.to_vec()).unwrap();
}

/// A computer that holds each program to its own row.
fn holding() -> MockChain {
    let chain = owned();
    reads_rows(&chain);
    chain
}

pub(super) fn powers(powers: &[Capability]) -> Given {
    Given {
        powers: powers.to_vec(),
        ..Given::default()
    }
}

fn folder(path: &str, writable: bool) -> Given {
    Given {
        folders: vec![Opened {
            path: path.into(),
            writable,
        }],
        ..Given::default()
    }
}

fn was_given(chain: &MockChain, program: &str) -> Given {
    let given = does(chain, program).given.0.expect("halo has noted it");
    given.read().unwrap()
}

fn has(chain: &MockChain, slot: u64) -> Vec<Capability> {
    placement(chain, slot).unwrap().grants
}

fn takes_back(program: &str, takes: &Given) -> Op {
    Op::TakeBack {
        node: key(NODE),
        program: program.into(),
        takes: Open::of(takes),
    }
}

#[test]
fn a_program_has_what_its_owner_gave_it_and_nothing_its_neighbours_have() {
    let (new, old) = (holding(), owned());
    for chain in [&new, &old] {
        enacted(chain, &beside(COMPUTE, &[Http])).unwrap();
        places(chain, OPERATOR_KEY, NODE, COMPUTE, &BUILDS, nobody_new()).unwrap();
    }
    let web = powers(&[Http, Lane]);
    gives(&new, OPERATOR_KEY, NODE, EGRESS, &web).unwrap();
    assert_eq!((has(&new, 0), has(&new, 1)), (BUILDS.to_vec(), web.powers));
    assert_eq!(does(&new, COMPUTE).asks.0, [Http]);

    let opens_there = powers(&[Http, Lane, Abroad]);
    let refused = gives(&old, OPERATOR_KEY, NODE, EGRESS, &opens_there).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    assert!(refused.message.contains(COMPUTE), "{refused}");
    let had_beside = "a power it can do without, which another program on that computer has";
    assert!(!hostile::road(hostile::Of::Around, had_beside).is_open());
}

#[test]
fn an_owner_is_told_what_a_power_opens_beside_it_where_the_computer_opens_it() {
    let (new, old) = (holding(), owned());
    let named = powers(&[Http, Lane]);
    let opened = powers(&[Http, Lane, Abroad]);
    for (chain, all) in [(&new, &named), (&old, &opened)] {
        let gives = does(chain, EGRESS).gives.0.unwrap();
        assert_eq!(gives.read().as_ref(), Some(all));
    }
    let refused = gives(&old, OPERATOR_KEY, NODE, EGRESS, &named).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    for told in ["outside this workspace", r#""abroad""#, "is updated"] {
        assert!(refused.message.contains(told), "{refused}");
    }
    gives(&old, OPERATOR_KEY, NODE, EGRESS, &opened).unwrap();
    gives(&new, OPERATOR_KEY, NODE, EGRESS, &named).unwrap();
    assert_eq!(was_given(&new, EGRESS), named);
}

#[test]
fn an_op_that_names_powers_alone_gives_all_that_it_has_no_word_for() {
    let chain = holding();
    let needs = Grants {
        targets: vec!["blobs".into()],
        ..row(&[Process, Workdir, Submit])
    };
    enacted(&chain, &granting(COMPUTE, Some(needs))).unwrap();
    places(&chain, OPERATOR_KEY, NODE, COMPUTE, &BUILDS, nobody_new()).unwrap();
    let all = Given {
        powers: vec![Process, Workdir, Submit, Upload],
        ..targets(&["blobs"])
    };
    let read = folder("/", false).folders;
    assert_eq!(
        was_given(&chain, COMPUTE),
        Given {
            folders: read,
            ..all
        }
    );
    assert_eq!(said(&chain), [(COMPUTE.to_owned(), BUILDS.to_vec())]);
}

#[test]
fn what_a_program_is_to_do_in_the_computers_name_waits_for_the_owner_who_gives_that_alone() {
    let more = [
        (
            row(&[Process, Workdir, Submit]),
            powers(&[Submit]),
            "write to the workspace",
        ),
        (
            row(&[Process, Workdir, Lane]),
            powers(&[Lane]),
            "connect to other computers",
        ),
        (
            Grants {
                targets: vec!["blobs".into()],
                ..row(&BUILDS)
            },
            targets(&["blobs"]),
            "write to blobs, signed as that computer",
        ),
    ];
    for (needs, more, told) in more {
        let chain = holding();
        gives(&chain, OPERATOR_KEY, NODE, COMPUTE, &powers(&BUILDS)).unwrap();
        let vote = granting(COMPUTE, Some(needs.clone()));
        let refused = enacted(&chain, &vote).unwrap_err();
        assert_eq!(refused.code, code::WRONG_STATE);
        let signs = format!(r#"account {OPERATOR} sends {{"place_within""#);
        for told in [told, signs.as_str()] {
            assert!(refused.message.contains(told), "{refused}");
        }
        gives(&chain, OPERATOR_KEY, NODE, COMPUTE, &more).unwrap();
        enacted(&chain, &vote).unwrap();
        assert_eq!(has(&chain, 0), needs.grants);
        let both = Given {
            powers: [&BUILDS[..], &more.powers].concat(),
            ..more
        };
        assert_eq!(was_given(&chain, COMPUTE), both);
    }
}

#[test]
fn a_part_no_card_could_show_and_a_promise_the_computer_cannot_keep_are_refused() {
    let chain = holding();
    enacted(&chain, &beside(COMPUTE, &[Confined])).unwrap();
    let within = |gives: Open<Given>| {
        let op = Op::PlaceWithin {
            node: key(NODE),
            program: COMPUTE.into(),
            gives,
            callers: nobody_new(),
        };
        chain.submit(as_key(OPERATOR_KEY), PROGRAM, &op)
    };
    let unknown_servers = Given {
        servers: Open::<Servers>::carried(vec![9]),
        ..powers(&BUILDS)
    };
    let nowhere = Given {
        folders: folder("srv", false).folders,
        ..powers(&BUILDS)
    };
    let unread = Open::carried(vec![1]);
    for refused in [unread, Open::of(&unknown_servers), Open::of(&nowhere)] {
        assert_eq!(within(refused).unwrap_err().code, code::INVALID_INPUT);
    }
    let confined = powers(&[Process, Workdir, Confined]);
    describe(&chain, NODE, BUILDS.to_vec()).unwrap();
    let refused = within(Open::of(&confined)).unwrap_err();
    assert!(refused.message.contains("name shell"), "{refused}");
    describe(&chain, NODE, Capability::ALL.to_vec()).unwrap();
    within(Open::of(&confined)).unwrap();
}

#[test]
fn what_an_owner_takes_back_is_closed_and_ends_the_slot_that_needs_it() {
    let chain = holding();
    enacted(&chain, &beside(COMPUTE, &[Http])).unwrap();
    let all = Given {
        powers: vec![Http, Process, Workdir, Submit],
        folders: folder("/srv", true).folders,
        ..targets(&["blobs", "vault"])
    };
    gives(&chain, OPERATOR_KEY, NODE, COMPUTE, &all).unwrap();
    let takes = |by: u8, given: &Given| took(&chain, by, &takes_back(COMPUTE, given));

    let nobody_elses = takes(OUTSIDER, &powers(&[Http])).unwrap_err();
    assert_eq!(nobody_elses.code, code::UNAUTHORIZED);
    let covered = takes(OPERATOR_KEY, &folder("/srv/out", false)).unwrap_err();
    assert!(covered.message.contains("/srv holds /srv/out"), "{covered}");
    let not_given = takes(OPERATOR_KEY, &powers(&[Screen])).unwrap_err();
    assert_eq!(not_given.code, code::WRONG_STATE);
    assert_eq!(was_given(&chain, COMPUTE), all);

    for part in [targets(&["vault"]), folder("/srv", false), powers(&[Http])] {
        assert_eq!(takes(OPERATOR_KEY, &part), Ok(all_of(&[])));
    }
    let left = Given {
        powers: vec![Process, Workdir, Submit],
        ..targets(&["blobs"])
    };
    assert_eq!(was_given(&chain, COMPUTE), left);
    assert_eq!(has(&chain, 0), BUILDS);
    assert_eq!(takes(OPERATOR_KEY, &powers(&[Process])), Ok(all_of(&[0])));
    assert_eq!(was_given(&chain, COMPUTE), Given::default());
}

#[test]
fn a_target_taken_back_ends_the_slot_of_a_program_that_needs_it() {
    let chain = holding();
    let needs = Grants {
        targets: vec!["blobs".into()],
        ..row(&[Process, Workdir, Submit])
    };
    let all = Given {
        powers: needs.grants.clone(),
        ..targets(&["blobs"])
    };
    enacted(&chain, &granting(COMPUTE, Some(needs))).unwrap();
    for (slot, part) in [(0, targets(&["blobs"])), (1, powers(&[Submit]))] {
        gives(&chain, OPERATOR_KEY, NODE, COMPUTE, &all).unwrap();
        let ended = took(&chain, OPERATOR_KEY, &takes_back(COMPUTE, &part));
        assert_eq!(ended, Ok(all_of(&[slot])));
    }
}

#[test]
fn a_computer_that_would_keep_it_open_takes_nothing_back_in_part() {
    let chain = owned();
    places(&chain, OPERATOR_KEY, NODE, COMPUTE, &BUILDS, nobody_new()).unwrap();
    let before = was_given(&chain, COMPUTE);
    assert_eq!(before.folders, folder("/", false).folders);
    for part in [folder("/", false), powers(&[Upload])] {
        let refused = took(&chain, OPERATOR_KEY, &takes_back(COMPUTE, &part)).unwrap_err();
        assert!(
            refused.message.contains("Update that computer"),
            "{refused}"
        );
        assert_eq!(was_given(&chain, COMPUTE), before);
    }
}

fn notes_each(chain: &MockChain) {
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let pages = iter::successors(Some(None), |after: &Option<Vec<u8>>| {
        gave::note_a_page(&ctx, after.clone(), 1).unwrap().map(Some)
    });
    pages.for_each(drop);
}

/// What a halo from before the rows kept of the two: the powers their owner said by name, and no row.
fn leaves_it_as_before_the_rows(chain: &MockChain) {
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    for (program, said) in [(COMPUTE, &BUILDS[..]), (EGRESS, &[Http][..])] {
        GIVEN.remove(&ctx, &(key(NODE), program.to_owned()));
        MAY.put(&ctx, &(program.to_owned(), key(NODE)), &said.to_vec());
    }
    GIVEN_BY_NAME.remove(&ctx);
}

fn walks_all_it_has_to_move(chain: &MockChain) {
    let run = || chain.host(PROGRAM).exec(chain.env(PROGRAM));
    for each in MOVES {
        moves::begin_again(&run(), MOVES, each.name);
    }
    while !moves::are_done(&run(), MOVES).unwrap() {
        chain
            .submit(as_key(OPERATOR_KEY), PROGRAM, &Op::CarryOn)
            .unwrap();
    }
}

#[test]
fn what_runs_before_the_rows_has_what_it_did_and_nothing_adds_to_it_until_that_is_noted() {
    let chain = owned();
    COMPUTE_CODE.set(code_that_states(&chain, stated(&BUILDS, &[])));
    places(&chain, OPERATOR_KEY, NODE, COMPUTE, &BUILDS, nobody_new()).unwrap();
    places(&chain, OPERATOR_KEY, NODE, EGRESS, &[Http], nobody_new()).unwrap();
    let before = [COMPUTE, EGRESS].map(|program| was_given(&chain, program));
    leaves_it_as_before_the_rows(&chain);
    assert_eq!(does(&chain, COMPUTE).given.0, None);
    let early = gives(&chain, OPERATOR_KEY, NODE, COMPUTE, &powers(&[Submit])).unwrap_err();
    assert_eq!(early.code, code::WRONG_STATE);

    names_what_opened(&chain);
    assert_eq!(optional(&chain, COMPUTE), [Upload]);
    assert_eq!(optional(&chain, EGRESS), [Abroad]);
    notes_each(&chain);
    assert_eq!(
        [COMPUTE, EGRESS].map(|program| was_given(&chain, program)),
        before
    );
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    crate::surplus::of_earlier_code(&ctx, None, 10).unwrap();
    assert_eq!(optional(&chain, COMPUTE), [Upload], "the same code runs");
    reads_rows(&chain);
    assert_eq!(has(&chain, 0), [Process, Workdir, Upload]);
    assert_eq!(has(&chain, 1), [Http, Lane, Abroad]);
}

/// A network takes the core that reads the rows and the halo that writes them minutes apart, in either order,
/// and new code of what runs there with them.
#[test]
fn an_upgrade_leaves_a_program_all_it_had_whether_the_computers_core_or_halo_came_first() {
    for core_came_first in [true, false] {
        let chain = surplus::listening();
        COMPUTE_CODE.set(code_that_states(&chain, stated(&BUILDS, &[])));
        places(&chain, OPERATOR_KEY, NODE, COMPUTE, &BUILDS, nobody_new()).unwrap();
        places(&chain, OPERATOR_KEY, NODE, EGRESS, &[Http], nobody_new()).unwrap();
        leaves_it_as_before_the_rows(&chain);
        if core_came_first {
            reads_rows(&chain);
        }
        surplus::set(&chain, 10, stated(&BUILDS, &[Upload]));
        chain.at(11, 0);
        surplus::heard(&chain, 10);
        walks_all_it_has_to_move(&chain);
        if !core_came_first {
            reads_rows(&chain);
        }
        let had = [vec![Process, Workdir, Upload], vec![Http, Lane, Abroad]];
        let has = [has(&chain, 0), has(&chain, 1)];
        assert_eq!(has, had, "its core came first: {core_came_first}");
    }
}

fn names_what_opened(chain: &MockChain) {
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let next = crate::surplus::asks_by_name(&ctx, None, 10).unwrap();
    assert_eq!(next, None);
}

#[test]
fn a_power_that_came_unnamed_ends_with_the_version_that_does_not_ask_for_it_by_name() {
    let chain = surplus::listening();
    reads_rows(&chain);
    places(&chain, OPERATOR_KEY, NODE, COMPUTE, &BUILDS, nobody_new()).unwrap();
    names_what_opened(&chain);
    assert_eq!(has(&chain, 0), [Process, Workdir, Upload]);
    surplus::set(&chain, 10, stated(&BUILDS, &[Upload]));
    chain.at(11, 0);
    surplus::heard(&chain, 10);
    assert_eq!(has(&chain, 0), [Process, Workdir, Upload]);
    surplus::set(&chain, 12, stated(&BUILDS, &[]));
    chain.at(13, 0);
    surplus::heard(&chain, 12);
    assert_eq!(has(&chain, 0), BUILDS);
    assert!(optional(&chain, COMPUTE).is_empty());
    assert!(!was_given(&chain, COMPUTE).has(Upload));
}

#[test]
fn a_program_let_run_any_command_comes_to_a_new_computer_with_those_kept_to_its_folders() {
    let any_command = (
        row(&[Workdir, Shell]),
        vec![Shell, Confined],
        Confined,
        Shell,
    );
    let sandboxed = (row(&[Workdir, Process]), Vec::new(), Workdir, Workdir);
    for (voted, may, there, on_an_older_core) in [any_command, sandboxed] {
        let chain = surplus::listening();
        COMPUTE_CODE.set(code_that_states(&chain, stated(&voted.grants, &[])));
        enacted(&chain, &granting(COMPUTE, Some(voted))).unwrap();
        surplus::set(&chain, 10, stated(&[Workdir], &[Confined, Shell]));
        chain.at(11, 0);
        surplus::heard(&chain, 10);
        assert_eq!(optional(&chain, COMPUTE), may);
        let told = || {
            let gives = does(&chain, COMPUTE).gives.0.unwrap();
            gives.read().unwrap()
        };
        describe(&chain, NODE, vec![Process, Workdir, Shell]).unwrap();
        assert!(told().has(on_an_older_core));
        assert!(!told().has(Confined));
        reads_rows(&chain);
        gives(&chain, OPERATOR_KEY, NODE, COMPUTE, &told()).unwrap();
        assert!(has(&chain, 0).contains(&there));
        assert!(
            !has(&chain, 0).contains(&Shell),
            "its owner has yet to say so"
        );
    }
}

#[test]
fn what_a_landing_left_on_an_older_core_ends_once_that_computer_reads_its_rows() {
    let chain = surplus::listening();
    places(&chain, OPERATOR_KEY, NODE, COMPUTE, &BUILDS, nobody_new()).unwrap();
    names_what_opened(&chain);
    surplus::set(&chain, 10, stated(&BUILDS, &[]));
    chain.at(11, 0);
    surplus::heard(&chain, 10);
    let before = was_given(&chain, COMPUTE);
    assert!(before.has(Upload), "its core opens that with process");
    reads_rows(&chain);
    let now = was_given(&chain, COMPUTE);
    assert_eq!(now.powers, BUILDS);
    assert_eq!(now.folders, before.folders, "what it does goes on");
    assert_eq!(has(&chain, 0), BUILDS);
    enacted(&chain, &beside(COMPUTE, &[Upload])).unwrap();
    assert_eq!(has(&chain, 0), BUILDS, "its owner has yet to say so");
    gives(&chain, OPERATOR_KEY, NODE, COMPUTE, &powers(&[Upload])).unwrap();
    assert_eq!(has(&chain, 0), [Process, Workdir, Upload]);
}

#[test]
fn an_owners_yes_ahead_of_the_vote_outlives_each_new_core() {
    let chain = surplus::listening();
    COMPUTE_CODE.set(code_that_states(&chain, stated(&BUILDS, &[])));
    places(&chain, OPERATOR_KEY, NODE, COMPUTE, &BUILDS, nobody_new()).unwrap();
    gives(&chain, OPERATOR_KEY, NODE, COMPUTE, &powers(&[Submit])).unwrap();
    reads_rows(&chain);
    let needs = [Process, Workdir, Submit];
    assert_eq!(was_given(&chain, COMPUTE).powers, needs);
    gives(&chain, OPERATOR_KEY, NODE, COMPUTE, &powers(&[Upload])).unwrap();
    reads_rows(&chain);
    assert!(was_given(&chain, COMPUTE).has(Upload), "said by name");
    enacted(&chain, &granting(COMPUTE, Some(row(&needs)))).unwrap();
    assert_eq!(has(&chain, 0), needs);
}

#[test]
fn rows_that_an_earlier_halo_passed_over_take_what_it_was_told_and_keep_what_it_could_not_say() {
    let chain = holding();
    enacted(&chain, &beside(COMPUTE, &[Http])).unwrap();
    let narrow = Given {
        folders: folder("/srv", false).folders,
        ..powers(&[Process, Workdir, Screen])
    };
    gives(&chain, OPERATOR_KEY, NODE, COMPUTE, &narrow).unwrap();
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    MAY.put(
        &ctx,
        &(COMPUTE.to_owned(), key(NODE)),
        &vec![Http, Process, Workdir],
    );
    GIVEN_BY_NAME.remove(&ctx);
    notes_each(&chain);
    let now = Given {
        powers: vec![Http, Process, Workdir],
        ..narrow
    };
    assert_eq!(was_given(&chain, COMPUTE), now);
}

#[test]
fn a_row_of_a_slot_taken_off_gives_the_next_one_nothing() {
    let chain = holding();
    let more = powers(&[Process, Workdir, Submit]);
    gives(&chain, OPERATOR_KEY, NODE, COMPUTE, &more).unwrap();
    chain
        .submit(as_key(OPERATOR_KEY), PROGRAM, &Op::Unplace { id: 0 })
        .unwrap();
    places(&chain, OPERATOR_KEY, NODE, COMPUTE, &BUILDS, nobody_new()).unwrap();
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let stale = GivenTo {
        slot: 0,
        given: Open::of(&more),
    };
    GIVEN.put(&ctx, &(key(NODE), COMPUTE.to_owned()), &Open::of(&stale));
    assert_eq!(was_given(&chain, COMPUTE), Given::default());
    GIVEN_BY_NAME.remove(&ctx);
    notes_each(&chain);
    assert_eq!(was_given(&chain, COMPUTE).powers, BUILDS);
}

#[test]
fn the_rows_mark_names_the_code_that_lands_also_while_the_programs_role_names_the_one_before() {
    let chain = holding();
    let [named, lands] = [[5; 32], [6; 32]].map(BlobId::Sha256);
    let asked = |before: BlobId| {
        let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
        code_that_lands(&ctx, before).unwrap()
    };
    chain.at(10, 0);
    assert_eq!(asked(lands), Some(named), "it is named as it lands");
    assert_eq!(asked(named), None);
    surplus::waits(PROGRAM, lands, 11);
    assert_eq!(asked(named), None, "that one lands later");
    surplus::waits(PROGRAM, lands, 10);
    assert_eq!(asked(named), Some(lands));
}
