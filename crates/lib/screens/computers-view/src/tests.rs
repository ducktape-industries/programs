//! What a vote lets a program do on computers beside what it may: what its code states and it may not yet.
//! And what no page asks for, since it cannot name all of it.
use abi::open::Open;
use halo_role::Capability::{Abroad, Http, Lane, Process, Secrets, Submit, Upload};
use halo_role::{Capability, Computer, Given, Grants, Lent, Op, Permitted, Runs, Share, allows};
use program::requires::StatedHalo;
use validators_role::{Later, Waiting};

use crate::{Row, asking, holds, motion};

const MODEL: &str = "ducktape-industries/model";

fn stated(optional: Vec<Capability>) -> StatedHalo {
    StatedHalo {
        grants: vec![Http, Lane, Submit],
        targets: vec!["identity".into()],
        optional,
    }
}

fn nothing() -> StatedHalo {
    StatedHalo {
        grants: Vec::new(),
        targets: Vec::new(),
        optional: Vec::new(),
    }
}

fn grants(grants: Vec<Capability>, targets: &[&str]) -> Grants {
    Grants {
        grants,
        targets: targets.iter().map(|target| (*target).to_owned()).collect(),
    }
}

fn row(stands: Option<Grants>, optional: Vec<Capability>, needs: StatedHalo) -> Row {
    let stands = stands.map(|grants| Permitted {
        grants,
        optional,
        ..Permitted::default()
    });
    Row::of(MODEL, stands, Some(needs))
}

fn permit(add: Grants, optional: Vec<Capability>) -> Option<Op> {
    Some(Op::Permit {
        program: MODEL.into(),
        add,
        optional,
    })
}

fn computer(reads_given: bool) -> Computer {
    Computer {
        key: vec![7; 32],
        owner: Some(18),
        since: 1,
        beside: None,
        runs: Some(Open::of(&Runs {
            commit: None,
            core: None,
            protocol: 1,
            leaves: Later(None),
            went_back: Later(None),
            starts_again: Later(false),
            caught_up: Later(None),
            keeps_logs: Later(false),
            in_app: Later(false),
            reads_given: Later(reads_given),
        })),
        lent: Open::of(&Lent {
            share: Open::of(&Share::default()),
            most: None,
            anyone: Later(false),
        }),
    }
}

fn gives(powers: &[Capability], targets: &[&str]) -> Given {
    Given {
        powers: powers.to_vec(),
        targets: targets.iter().map(|target| (*target).to_owned()).collect(),
        ..Given::default()
    }
}

/// What an owner is asked for over `there`, and whether it goes whole.
fn asks(there: &Permitted, reads_given: bool, wants: Given) -> Option<(Given, bool)> {
    let placing = asking(there, &computer(reads_given), MODEL, wants)?;
    Some((placing.gives, placing.is_whole))
}

#[test]
fn an_owner_is_asked_for_each_part_that_a_program_there_lacks() {
    let there = |given: Given| Permitted {
        placed: true,
        given: Later(Some(Open::of(&given))),
        ..Permitted::default()
    };
    let held = there(gives(&[Http, Submit], &["blobs"]));
    let wants = gives(&[Lane, Submit], &["identity"]);
    let whole = gives(&[Http, Submit, Lane], &["blobs", "identity"]);
    assert_eq!(asks(&held, true, wants.clone()), Some((whole, true)));
    let opened = gives(
        &[Http, Submit, Lane, Abroad, Upload],
        &["blobs", "identity"],
    );
    assert_eq!(asks(&held, false, wants.clone()), Some((opened, true)));
    assert_eq!(asks(&there(wants.clone()), true, wants), None);
}

#[test]
fn an_older_network_is_asked_for_powers_by_their_names_and_for_no_other_part() {
    let there = |placed: bool, does: &[Capability]| Permitted {
        placed,
        does: does.to_vec(),
        ..Permitted::default()
    };
    let wants = gives(&[Submit, Lane, Process], &["blobs"]);
    let by_name = Some((gives(&[Process], &[]), false));
    assert_eq!(asks(&there(true, &[]), false, wants.clone()), by_name);
    assert_eq!(asks(&there(true, &[Process]), false, wants), None);
    let nothing_named = gives(&[Submit, Lane], &["blobs"]);
    assert_eq!(asks(&there(true, &[]), false, nothing_named.clone()), None);
    let put_there = Some((Given::default(), false));
    assert_eq!(asks(&there(false, &[]), false, nothing_named), put_there);
}

#[test]
fn a_program_that_may_run_on_no_computer_is_let_do_all_its_code_states() {
    let first = row(None, Vec::new(), stated(vec![Process]));
    let whole = grants(vec![Http, Lane, Submit], &["identity"]);
    assert_eq!(first.lacks, permit(whole, vec![Process]));
    assert!(first.lacks_a_need());
    let only_there = row(None, Vec::new(), nothing());
    assert_eq!(only_there.lacks, permit(Grants::default(), Vec::new()));
    assert_eq!(only_there.asks(), ["Run there"]);
    assert!(
        only_there.lacks_a_need(),
        "it runs nowhere before that vote"
    );
}

#[test]
fn a_program_from_before_its_code_needed_more_is_voted_that_alone() {
    let before = grants(vec![Http, Secrets, Submit], &["blobs", "identity"]);
    let lacks = row(Some(before), Vec::new(), stated(Vec::new())).lacks;
    assert_eq!(lacks, permit(grants(vec![Lane], &[]), Vec::new()));
    let untargeted = grants(vec![Http, Lane, Submit], &[]);
    let lacks = row(Some(untargeted), Vec::new(), stated(Vec::new())).lacks;
    let target = grants(Vec::new(), &["identity"]);
    assert_eq!(lacks, permit(target, Vec::new()));
}

#[test]
fn a_program_that_may_do_all_its_code_states_is_not_voted_again() {
    let held = grants(vec![Http, Lane, Process, Submit], &["identity"]);
    let as_a_need = row(Some(held.clone()), Vec::new(), stated(vec![Process]));
    assert_eq!(as_a_need.lacks, None);
    let as_an_offer = row(Some(held), vec![Secrets], stated(vec![Secrets]));
    assert_eq!(as_an_offer.lacks, None);
    assert_eq!(as_an_offer.vote(), None);
}

#[test]
fn a_program_may_do_what_its_vote_adds_only_once_it_passed() {
    let held = grants(vec![Submit], &["identity"]);
    let row = row(Some(held), Vec::new(), stated(vec![Process]));
    let whole = row.completed();
    for power in [Http, Lane, Process] {
        assert!(!row.holds(power), "{power:?}");
        assert!(holds(&whole, power), "{power:?}");
    }
    assert!(row.holds(Submit) && holds(&whole, Submit));
}

#[test]
fn a_page_says_in_plain_words_only_what_the_code_newly_asks() {
    let before = grants(vec![Http, Submit], &["blobs"]);
    let row = row(Some(before), Vec::new(), stated(vec![Process]));
    assert_eq!(
        row.asks(),
        [
            "Connect to other computers, and take connections from them",
            "Write to identity, signed as that computer",
            "Run commands in a sandbox there, which can use the internet and the network it is on (it runs without this too)",
        ]
    );
}

#[test]
fn an_app_waits_for_the_vote_only_over_what_its_code_needs() {
    let lacks = |held: Grants, needs: StatedHalo| {
        let row = row(Some(held), Vec::new(), needs);
        (row.lacks_a_need(), row.offers().collect::<Vec<_>>())
    };
    let sandbox = "Run commands in a sandbox there, which can use the internet and the network it is on (it runs without this too)".to_owned();
    let whole = grants(vec![Http, Lane, Submit], &["identity"]);
    let offered = lacks(whole.clone(), stated(vec![Process]));
    assert_eq!(offered, (false, vec![sandbox.clone()]));
    let less = grants(vec![Http, Submit], &["identity"]);
    let needed = lacks(less, stated(vec![Process]));
    assert_eq!(needed, (true, vec![sandbox]));
    assert_eq!(lacks(whole, stated(Vec::new())), (false, Vec::new()));
}

#[test]
fn a_page_asks_for_a_vote_only_where_it_can_name_all_of_it() {
    let later = Capability::Other(200);
    let gains = |held: Vec<Capability>| {
        let needs = StatedHalo {
            grants: vec![Submit, Lane, later],
            ..stated(Vec::new())
        };
        row(Some(grants(held, &["identity"])), Vec::new(), needs)
    };
    let unnamed = gains(vec![Submit]);
    assert!(unnamed.lacks.is_some());
    assert_eq!(unnamed.vote(), None);
    assert!(unnamed.unnamed().unwrap().contains("too old to name"));
    let held_already = gains(vec![Submit, later]);
    assert_eq!(held_already.vote(), held_already.lacks.as_ref());
    assert_eq!(held_already.unnamed(), None);
}

#[test]
fn a_vote_says_what_it_adds_and_no_more() {
    let words = |op: Option<Op>| allows(&op.unwrap()).unwrap();
    assert_eq!(
        words(permit(grants(vec![Http], &["identity"]), Vec::new())),
        [format!(
            "Let {MODEL} run on computers and there call out to the web; it also writes to identity, \
             signed as that computer"
        )]
    );
    let only_there = words(permit(Grants::default(), Vec::new()));
    assert_eq!(only_there, [format!("Let {MODEL} run on computers")]);
}

#[test]
fn the_votes_of_a_reader_are_in_once_all_of_them_are() {
    let row = row(None, Vec::new(), stated(vec![Process]));
    let mine = [vec![1; 32], vec![2; 32]];
    let stand = |voices: &[Vec<u8>], voters: &[u8]| {
        let open = Waiting {
            motion: motion(row.lacks.as_ref().unwrap()).into(),
            voters: voters.iter().map(|voter| vec![*voter; 32]).collect(),
            from: Later(None),
        };
        let standing = row.standing(voices, &[open]);
        (standing.cast, standing.mine_are_in)
    };
    assert_eq!(stand(&mine, &[1, 2, 3]), (3, true));
    assert_eq!(stand(&mine, &[1]), (1, false));
    assert_eq!(stand(&[], &[3]), (1, false));
    let nobody = row.standing(&mine, &[]);
    assert_eq!((nobody.cast, nobody.mine_are_in), (0, false));
}
