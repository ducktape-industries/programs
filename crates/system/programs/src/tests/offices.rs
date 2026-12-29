// A role is an office or a seat ("Offices and seats", docs/roles.md): `Roles` answers the offices, `Filled`
// every role, and the kernel reads every role.
use super::landed::roles_wanted;
use super::protocols::speaking_in;
use super::*;
use crate::Filled;

const BELLS: &str = "bells";
const TOWER: &str = "tower";
const PROTOCOL: &str = "crosspond/bells";

fn filled(store: &MockHost, height: u64) -> Vec<Filled> {
    match Programs::query(&store.query(env(height, Origin::Root)), Query::Filled).unwrap() {
        Reply::Filled(filled) => filled,
        other => panic!("{other:?}"),
    }
}

fn is_office(store: &MockHost, height: u64, role: &str) -> Option<bool> {
    (filled(store, height).iter())
        .find(|filled| filled.role == role)
        .map(|filled| filled.office)
}

#[test]
fn a_role_asked_by_its_trait_is_a_seat_that_stands_in_no_answer_of_the_offices() {
    let (store, blobs) = founded_with_blobs();
    let bells = "o/bells".to_owned();
    let answers = speaking_in(&store, &blobs, BELLS, &[[1; 32]]);
    schedule(&store, 5, publish(&bells, answers, &[BELLS, TOWER])).unwrap();
    for lands in [false, true] {
        if lands {
            fold_to(&store, 5);
        }
        assert_eq!(roles(&store, 5).get(BELLS), None, "landed: {lands}");
        assert_eq!(roles(&store, 5).get(TOWER), Some(&bells), "no trait");
        assert_eq!(is_office(&store, 5, BELLS), Some(false));
        assert_eq!(is_office(&store, 5, TOWER), Some(true));
        assert_eq!(roles_wanted(&store, 5).get(BELLS), Some(&bells));
    }
}

#[test]
fn a_role_core_or_an_app_names_and_a_protocols_role_stay_offices_whatever_trait_is_asked_there() {
    let (store, blobs) = founded_with_blobs();
    for (role, app) in [
        (abi::role::EGRESS, "o/tower"),
        ("sidebar", "o/frame"),
        (PROTOCOL, "o/bells"),
    ] {
        let answers = speaking_in(&store, &blobs, role, &[[1; 32]]);
        schedule(&store, 5, publish(app, answers, &[role])).unwrap();
        assert_eq!(roles(&store, 5).get(role), Some(&app.to_owned()));
        assert_eq!(is_office(&store, 5, role), Some(true));
    }
}

#[test]
fn a_program_that_comes_to_answer_a_roles_trait_makes_it_a_seat_and_its_name_alone_does_not() {
    let (store, blobs) = founded_with_blobs();
    let answers_another = speaking_in(&store, &blobs, "chimes", &[[1; 32]]);
    schedule(&store, 5, publish("o/bells", answers_another, &[BELLS])).unwrap();
    assert_eq!(is_office(&store, 5, BELLS), Some(true));
    let answers = speaking_in(&store, &blobs, BELLS, &[[1; 32]]);
    schedule(&store, 6, Change::Set(entry("o/bells", answers))).unwrap();
    assert_eq!(is_office(&store, 6, BELLS), Some(false));
    assert_eq!(is_office(&store, 5, BELLS), Some(true));
}

#[test]
fn a_role_whose_programs_code_is_not_held_is_an_office_and_the_others_are_answered() {
    let store = MockHost::default();
    let mut unheld = genesis(
        vec![entry("o/bells", BlobId::Sha256([1; 32]))],
        vec![],
        vec![],
    );
    unheld.roles = MockHost::roles_with(BELLS, "o/bells");
    crate::rules::init(&store.exec(env(0, Origin::Root)), unheld).unwrap();
    blobs_role(&store);
    assert_eq!(roles(&store, 1), MockHost::roles_with(BELLS, "o/bells"));
}
