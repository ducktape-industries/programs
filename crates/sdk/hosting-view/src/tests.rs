//! The rows a vote gives halo for a program: what its code states and the kept row lacks. And what
//! is never run from a page that cannot name all of it.
use halo::Capability::{Http, Lane, Process, Secrets, Submit};
use halo::{Callers, Capability, Grants, Op, allows, lacking};
use program::requires::{StatedHalo, WorksFor};

use valset_contract::{Motion, Op as ValsetOp};

use crate::computer::Put;
use crate::ui::never_run;
use crate::{Answers, Hosted, Mine, Press, Row, Says, motion};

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
        placing: Vec::new(),
        refuses,
        works_for: WorksFor::Named,
        is_open: false,
        says: Says::Nobody,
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
fn a_program_answers_its_owner_at_first_and_the_network_where_that_alone_has_work_for_it() {
    let node = [7; 32];
    let does = [Http, Submit];
    let put = |works_for: WorksFor, is_open: bool| {
        let put = Put {
            node: &node,
            program: MODEL,
            does: &does,
            works_for,
            is_open,
        };
        put.ops()
    };
    let place = |callers: Callers| Op::Place {
        node: node.to_vec(),
        program: MODEL.into(),
        does: vec![Http],
        callers,
    };
    let sends = Op::SendWork {
        node: node.to_vec(),
        program: MODEL.into(),
        sends: true,
    };
    let its_owner = place(Callers::Named(Vec::new()));
    let named = |is_open: bool| put(WorksFor::Named, is_open);
    assert_eq!(named(false), (its_owner.clone(), Vec::new()));
    assert_eq!(named(true), (its_owner.clone(), vec![sends.clone()]));
    for is_open in [false, true] {
        let everyone = (place(Callers::Everyone), vec![sends.clone()]);
        assert_eq!(put(WorksFor::Network, is_open), everyone);
        let unasked = put(WorksFor::Unasked, is_open);
        assert_eq!(unasked, (its_owner.clone(), Vec::new()));
    }
}

#[test]
fn the_network_is_asked_for_what_it_says_in_the_way_the_reader_can() {
    let sends = |program: &str| Op::SendWork {
        node: vec![7; 32],
        program: program.into(),
        sends: true,
    };
    let powers = voted(row(vec![Http], &[]));
    let of = |says: Says| says.of(Some(powers.clone()), vec![sends(MODEL), sends("compute")]);
    let motions = |motion: &Motion| vote_view::open::motions(motion);
    let work = [motion(&sends(MODEL)), motion(&sends("compute"))];
    let Some(ValsetOp::Vote(voted)) = of(Says::Votes) else {
        panic!("a reader whose votes pass alone votes");
    };
    assert_eq!(motions(&voted), [&[motion(&powers)][..], &work].concat());
    let Some(ValsetOp::Ask {
        motion: asked,
        note,
    }) = of(Says::Asks)
    else {
        panic!("else the voters are asked");
    };
    assert_eq!(
        motions(&asked),
        work,
        "powers wait for the vote of an update"
    );
    assert!(!note.is_empty());
    assert_eq!(of(Says::Nobody), None);
    assert_eq!(Says::Asks.of(Some(powers.clone()), Vec::new()), None);
}

#[test]
fn an_owner_is_told_apart_from_the_others_a_program_answers() {
    let named = |its_owner: bool, others: &[u64]| Answers::Named {
        its_owner,
        others: others.to_vec(),
    };
    let of = |callers: Option<&[u64]>| Answers::of(callers, Some(4), false);
    assert_eq!(of(None), Answers::Everyone);
    assert_eq!(of(Some(&[9, 4])), named(true, &[9]));
    assert_eq!(of(Some(&[9])), named(false, &[9]));
    assert_eq!(Answers::of(Some(&[]), None, true), named(true, &[]));
}
