//! The rows a vote gives halo for a program: what its code states and the kept row lacks. And what
//! is never run from a page that cannot name all of it.
use halo::Capability::{Http, Lane, Process, Secrets, Submit};
use halo::{Capability, Grants, Op, allows, lacking};
use program::requires::StatedHalo;

use crate::ui::never_run;
use crate::{Hosted, Mine, Press, Row, motion};

const MODEL: &str = "ducktape-industries/model";

fn stated(optional: Vec<Capability>) -> StatedHalo {
    StatedHalo {
        grants: vec![Http, Lane, Submit],
        targets: vec!["identity".into()],
        optional,
    }
}

fn row(grants: Vec<Capability>, targets: &[&str]) -> Grants {
    Grants {
        grants,
        targets: targets.iter().map(|target| (*target).to_owned()).collect(),
    }
}

fn voted(add: Grants) -> Op {
    Op::ChangeGrants {
        program: MODEL.into(),
        add,
        remove: Grants::default(),
    }
}

fn offered(add: Vec<Capability>) -> Op {
    Op::ChangeOptional {
        program: MODEL.into(),
        add,
        remove: Vec::new(),
    }
}

#[test]
fn a_program_halo_keeps_no_row_for_is_given_all_its_code_states() {
    let whole = row(vec![Http, Lane, Submit], &["identity"]);
    assert_eq!(
        lacking(MODEL, stated(vec![Process]), None, Some(Vec::new())),
        [voted(whole), offered(vec![Process])]
    );
    let nothing = StatedHalo {
        grants: Vec::new(),
        targets: Vec::new(),
        optional: Vec::new(),
    };
    assert_eq!(
        lacking(MODEL, nothing, None, Some(Vec::new())),
        [voted(Grants::default())]
    );
}

#[test]
fn a_row_from_before_a_grant_was_needed_is_voted_that_grant_alone() {
    let before = row(vec![Http, Secrets, Submit], &["blobs", "identity"]);
    assert_eq!(
        lacking(MODEL, stated(Vec::new()), Some(before), Some(Vec::new())),
        [voted(row(vec![Lane], &[]))]
    );
    let untargeted = row(vec![Http, Lane, Submit], &[]);
    assert_eq!(
        lacking(
            MODEL,
            stated(Vec::new()),
            Some(untargeted),
            Some(Vec::new())
        ),
        [voted(row(Vec::new(), &["identity"]))]
    );
}

#[test]
fn a_node_read_anew_while_its_press_is_out_is_still_the_one_pressed() {
    let node = |key: u8, refuses: Vec<Capability>, slot: Option<u64>| Mine {
        key: vec![key; 32],
        slot,
        answers: None,
        by_vote: false,
        refuses,
        computer_lacks: Vec::new(),
        cannot: Vec::new(),
    };
    let run = Press::Run(node(1, vec![Http], None));
    assert!(run.is_on(&node(1, Vec::new(), None)), "allowed meanwhile");
    assert!(!run.is_on(&node(2, vec![Http], None)));
    let stop = Press::Stop(4);
    assert!(stop.is_on(&node(1, Vec::new(), Some(4))));
    assert!(!stop.is_on(&node(2, Vec::new(), Some(5))));
}

#[test]
fn a_vote_says_what_it_adds_and_no_more() {
    let words = |op: Op| allows(&op).unwrap();
    assert_eq!(
        words(voted(row(vec![Http], &["identity"]))),
        format!(
            "Let {MODEL} run on nodes and there call out to the web; it also writes to identity, \
             signed as that node"
        )
    );
    assert_eq!(
        words(voted(Grants::default())),
        format!("Let {MODEL} run on nodes")
    );
}

#[test]
fn a_row_offers_what_was_missing_only_once_it_is_completed() {
    let kept = row(vec![Submit], &["identity"]);
    let row = Row {
        lacks: lacking(
            MODEL,
            stated(vec![Process]),
            Some(kept.clone()),
            Some(Vec::new()),
        ),
        undecided: None,
        kept: Some(kept),
        optional: Vec::new(),
    };
    let whole = row.completed();
    for grant in [Http, Lane, Process] {
        assert!(!row.holds(grant), "{grant:?}");
        assert!(whole.holds(grant), "{grant:?}");
    }
    assert!(row.holds(Submit) && whole.holds(Submit));
    assert!(whole.lacks.is_empty());
}

#[test]
fn a_row_says_in_plain_words_only_what_its_code_newly_asks() {
    let says = |stated, kept: Option<Grants>| {
        let lacks = lacking(MODEL, stated, kept.clone(), Some(Vec::new()));
        let row = Row {
            kept,
            optional: Vec::new(),
            lacks,
            undecided: None,
        };
        row.asks()
    };
    let before = row(vec![Http, Submit], &["blobs"]);
    assert_eq!(
        says(stated(vec![Process]), Some(before)),
        [
            "Take connections from other computers",
            "Write to identity, signed as that node",
            "Run commands in a sandbox there (it runs without this too)",
        ]
    );
    let nothing = StatedHalo {
        grants: Vec::new(),
        targets: Vec::new(),
        optional: Vec::new(),
    };
    assert_eq!(says(nothing, None), ["Run there"]);
}

#[test]
fn an_app_waits_for_the_vote_only_over_what_its_code_needs() {
    let lacks = |stated: StatedHalo, kept: Grants| {
        let row = Row {
            lacks: lacking(MODEL, stated, Some(kept.clone()), Some(Vec::new())),
            kept: Some(kept),
            optional: Vec::new(),
            undecided: None,
        };
        (row.lacks_a_need(), row.offers().collect::<Vec<_>>())
    };
    let sandbox = "Run commands in a sandbox there (it runs without this too)";
    let whole = row(vec![Http, Lane, Submit], &["identity"]);
    assert_eq!(
        lacks(stated(vec![Process]), whole.clone()),
        (false, vec![sandbox.to_owned()])
    );
    let less = row(vec![Http, Submit], &["identity"]);
    assert_eq!(
        lacks(stated(vec![Process]), less),
        (true, vec![sandbox.to_owned()])
    );
    assert_eq!(lacks(stated(Vec::new()), whole), (false, Vec::new()));
}

#[test]
fn a_halo_older_than_optional_grants_lacks_none_of_them() {
    let held = row(vec![Http, Lane, Submit], &["identity"]);
    let lacks = lacking(MODEL, stated(vec![Process]), Some(held), None);
    assert!(lacks.is_empty(), "{lacks:?}");
}

#[test]
fn a_row_that_holds_all_its_code_states_is_not_voted_again() {
    let held = row(vec![Http, Lane, Process, Submit], &["identity"]);
    let by_the_row = lacking(
        MODEL,
        stated(vec![Process]),
        Some(held.clone()),
        Some(Vec::new()),
    );
    assert!(by_the_row.is_empty(), "{by_the_row:?}");
    let offers = lacking(
        MODEL,
        stated(vec![Secrets]),
        Some(held),
        Some(vec![Secrets]),
    );
    assert!(offers.is_empty(), "{offers:?}");
}

#[test]
fn a_reader_s_votes_are_in_once_every_row_that_is_missing_has_all_of_them() {
    let pending = |op: &Op, voters: &[u8]| valset_contract::Waiting {
        motion: motion(op).into(),
        voters: voters.iter().map(|voter| vec![*voter; 32]).collect(),
        from: valset_contract::Later(None),
    };
    let lacks = [
        voted(row(vec![Http, Lane, Submit], &["identity"])),
        offered(vec![Process]),
    ];
    let row = Row {
        kept: None,
        optional: Vec::new(),
        lacks: lacks.to_vec(),
        undecided: None,
    };
    let mine = [vec![1; 32], vec![2; 32]];
    let stand = |voices: &[Vec<u8>], cast: [&[u8]; 2]| {
        let motions = [pending(&lacks[0], cast[0]), pending(&lacks[1], cast[1])];
        let standing = row.standing(voices, &motions);
        (standing.cast, standing.mine_are_in)
    };
    assert_eq!(stand(&mine, [&[1, 2], &[1, 2, 3]]), (2, true));
    assert_eq!(stand(&mine, [&[1, 2], &[1]]), (1, false));
    assert_eq!(stand(&[], [&[3], &[3]]), (1, false));
    let nobody = row.standing(&mine, &[]);
    assert_eq!((nobody.cast, nobody.mine_are_in), (0, false));
}

fn hosted(asks: Vec<Capability>, optional: Vec<Capability>) -> Hosted {
    Hosted {
        asks,
        targets: Vec::new(),
        optional,
        undecided: false,
        allowed: true,
        runs_on: Vec::new(),
        more: false,
        mine: Vec::new(),
    }
}

#[test]
fn an_app_that_asks_for_what_this_page_cannot_name_is_not_run_from_here() {
    let later = Capability::Other(200);
    let refused = never_run(&hosted(vec![Submit, later], Vec::new()));
    assert!(refused.unwrap().contains("too old to name"));
    assert_eq!(
        never_run(&hosted(vec![Submit], vec![later])),
        refused,
        "nor where its owner alone would grant it"
    );
    assert_eq!(never_run(&hosted(vec![Submit], vec![Process])), None);
}

#[test]
fn a_view_votes_for_a_row_only_where_it_can_name_all_the_row_gains() {
    let later = Capability::Other(200);
    let gains = |kept: Vec<Capability>| {
        let kept = row(kept, &["identity"]);
        let stated = StatedHalo {
            grants: vec![Submit, Lane, later],
            ..stated(Vec::new())
        };
        Row {
            lacks: lacking(MODEL, stated, Some(kept.clone()), Some(Vec::new())),
            undecided: None,
            kept: Some(kept),
            optional: Vec::new(),
        }
    };
    let unnamed = gains(vec![Submit]);
    assert_eq!(unnamed.lacks.len(), 1);
    assert!(unnamed.votes().is_empty());
    assert!(unnamed.unnamed().unwrap().contains("too old to name"));
    let held_already = gains(vec![Submit, later]);
    assert_eq!(held_already.votes(), held_already.lacks);
    assert_eq!(held_already.unnamed(), None);
}

#[test]
fn a_row_the_vote_has_yet_to_decide_of_lacks_nothing_and_says_what_a_vote_brings() {
    let for_owners = Op::ForOwners {
        program: MODEL.into(),
        starts: Some(false),
    };
    let decided = Row {
        kept: Some(row(vec![Http, Lane, Submit], &["identity"])),
        optional: Vec::new(),
        lacks: Vec::new(),
        undecided: None,
    };
    let undecided = Row {
        undecided: Some(for_owners.clone()),
        ..decided.clone()
    };
    assert!(decided.votes().is_empty());
    assert!(decided.asks().is_empty());
    assert_eq!(undecided.votes(), std::slice::from_ref(&for_owners));
    assert_eq!(undecided.asks(), [say!(work_for_computers_owner_and)]);
    assert_eq!(undecided.completed(), decided);
    let waits = [valset_contract::Waiting {
        motion: motion(&for_owners).into(),
        voters: vec![vec![1; 32]],
        from: valset_contract::Later(None),
    }];
    let standing = undecided.standing(&[vec![1; 32]], &waits);
    assert_eq!((standing.cast, standing.mine_are_in), (1, true));
}
