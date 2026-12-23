//! The rows a vote gives halo for a program: what its code states and the kept row lacks.
use halo::Capability::{Http, Lane, Process, Secrets, Submit};
use halo::{Capability, Grants, Op};
use program::requires::StatedHalo;

use crate::{Row, lacking};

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

fn voted(grants: Grants) -> Op {
    Op::Grants {
        program: MODEL.into(),
        grants: Some(grants),
    }
}

fn offered(grants: Vec<Capability>) -> Op {
    Op::Optional {
        program: MODEL.into(),
        grants,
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
fn a_row_from_before_a_grant_was_needed_gains_it_and_keeps_what_it_held() {
    let before = row(vec![Http, Secrets, Submit], &["blobs", "identity"]);
    let whole = row(vec![Http, Secrets, Submit, Lane], &["blobs", "identity"]);
    assert_eq!(
        lacking(MODEL, stated(Vec::new()), Some(before), Some(Vec::new())),
        [voted(whole)]
    );
    let untargeted = row(vec![Http, Lane, Submit], &[]);
    let whole = row(vec![Http, Lane, Submit], &["identity"]);
    assert_eq!(
        lacking(
            MODEL,
            stated(Vec::new()),
            Some(untargeted),
            Some(Vec::new())
        ),
        [voted(whole)]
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
            "Run commands in a sandbox there, only where its owner also allows it",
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
