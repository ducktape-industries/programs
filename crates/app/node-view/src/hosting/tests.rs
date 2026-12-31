//! How a program is put on a computer, and what the network is asked for in the same act.
use halo_contract::Capability::{Http, Submit};
use halo_contract::{Callers, Given, Grants, Op, Open};
use program::requires::WorksFor;
use validators_role::{Motion, Op as ValsetOp};

use super::computer::Put;
use super::{Answers, Says, motion};

const MODEL: &str = "ducktape-industries/model";

#[test]
fn a_program_answers_its_owner_at_first_and_the_network_where_that_alone_has_work_for_it() {
    let node = [7; 32];
    let gives = Given {
        powers: vec![Http, Submit],
        targets: vec!["blobs".into()],
        ..Given::default()
    };
    let put = |works_for: WorksFor, is_open: bool| {
        let put = Put {
            node: &node,
            program: MODEL,
            gives: &gives,
            works_for,
            is_open,
        };
        put.ops()
    };
    let place = |callers: Callers| Op::PlaceWithin {
        node: node.to_vec(),
        program: MODEL.into(),
        gives: Open::of(&gives),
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
    let powers = Op::Permit {
        program: MODEL.into(),
        add: Grants {
            grants: vec![Http],
            targets: Vec::new(),
        },
        optional: Vec::new(),
    };
    let of = |says: Says| says.of(Some(powers.clone()), vec![sends(MODEL), sends("compute")]);
    let motions = |motion: &Motion| vote_view::open::motions(motion);
    let work = [motion(&sends(MODEL)), motion(&sends("compute"))];
    let Some(ValsetOp::Vote(voted)) = of(Says::Votes) else {
        panic!("a reader whose votes pass alone votes");
    };
    assert_eq!(motions(&voted), [&[motion(&powers)][..], &work].concat());
    let Some(ValsetOp::Propose {
        motion: asked,
        note,
        from: None,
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
