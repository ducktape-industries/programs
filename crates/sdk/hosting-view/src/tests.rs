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
        lacking(MODEL, stated(vec![Process]), None, Vec::new()),
        [voted(whole), offered(vec![Process])]
    );
    let nothing = StatedHalo {
        grants: Vec::new(),
        targets: Vec::new(),
        optional: Vec::new(),
    };
    assert_eq!(
        lacking(MODEL, nothing, None, Vec::new()),
        [voted(Grants::default())]
    );
}

#[test]
fn a_row_from_before_a_grant_was_needed_gains_it_and_keeps_what_it_held() {
    let before = row(vec![Http, Secrets, Submit], &["blobs", "identity"]);
    let whole = row(vec![Http, Secrets, Submit, Lane], &["blobs", "identity"]);
    assert_eq!(
        lacking(MODEL, stated(Vec::new()), Some(before), Vec::new()),
        [voted(whole)]
    );
    let untargeted = row(vec![Http, Lane, Submit], &[]);
    let whole = row(vec![Http, Lane, Submit], &["identity"]);
    assert_eq!(
        lacking(MODEL, stated(Vec::new()), Some(untargeted), Vec::new()),
        [voted(whole)]
    );
}

#[test]
fn a_row_offers_what_was_missing_only_once_it_is_completed() {
    let kept = row(vec![Submit], &["identity"]);
    let row = Row {
        lacks: lacking(MODEL, stated(vec![Process]), Some(kept.clone()), Vec::new()),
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
fn a_row_that_holds_all_its_code_states_is_not_voted_again() {
    let held = row(vec![Http, Lane, Process, Submit], &["identity"]);
    let by_the_row = lacking(MODEL, stated(vec![Process]), Some(held.clone()), Vec::new());
    assert!(by_the_row.is_empty(), "{by_the_row:?}");
    let offers = lacking(MODEL, stated(vec![Secrets]), Some(held), vec![Secrets]);
    assert!(offers.is_empty(), "{offers:?}");
}
