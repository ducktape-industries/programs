//! The motion of an update, whoever composes it, and what its note says of new powers.
use halo_contract::{Capability, Grants};
use programs_contract::{Change, Entry};

use super::*;

const CHAT: &str = "chat";
const MODEL: &str = "model";

fn step(program: &str) -> (ProgramId, Step) {
    let entry = Entry {
        program: program.into(),
        code: abi::BlobId::Sha256([7; 32]),
        params: Vec::new(),
    };
    let step = Step {
        change: Change::Set(entry),
        expected: Some(abi::BlobId::Sha256([6; 32])),
        after: Vec::new(),
    };
    (program.into(), step)
}

fn web() -> WebUpdate {
    WebUpdate {
        previous: None,
        archive: abi::BlobId::Sha256([8; 32]),
    }
}

fn calls_out(program: &str) -> halo_contract::Op {
    halo_contract::Op::ChangeGrants {
        program: program.into(),
        add: Grants {
            grants: vec![Capability::Http],
            targets: Vec::new(),
        },
        remove: Grants::default(),
    }
}

#[test]
fn an_update_of_one_thing_is_that_things_own_motion_and_of_nothing_is_none() {
    let only_web = Update {
        web: Some(web()),
        ..Update::default()
    };
    assert_eq!(Update::default().motion(), None);
    assert_eq!(only_web.motion(), Some(Motion::WebUpdate(web())));
}

#[test]
fn the_programs_go_as_one_part_in_the_order_of_their_names_and_each_power_with_its_program() {
    let update = Update {
        web: Some(web()),
        programs: BTreeMap::from([step(MODEL), step(CHAT)]),
        powers: BTreeMap::from([(MODEL.into(), vec![calls_out(MODEL)])]),
        ..Update::default()
    };
    let Some(Motion::Together(parts)) = update.motion() else {
        panic!("several things are one motion");
    };
    let [Part::Web(_), Part::Role { op, .. }, power] = parts.as_slice() else {
        panic!("the web app, the programs and the power: {parts:?}");
    };
    let changes = abi::decode::<programs_contract::Op>(op).unwrap();
    let names = changes.changes().into_iter().map(Change::program);
    assert_eq!(names.collect::<Vec<_>>(), [CHAT, MODEL]);
    assert_eq!(power.goes_with(), [MODEL]);
}

#[test]
fn a_power_of_a_program_that_stays_as_it_is_waits_for_no_change_of_it() {
    let update = Update {
        programs: BTreeMap::from([step(CHAT)]),
        powers: BTreeMap::from([(MODEL.into(), vec![calls_out(MODEL)])]),
        ..Update::default()
    };
    let Some(Motion::Together(parts)) = update.motion() else {
        panic!("a change and a power are one motion");
    };
    let with: Vec<&[ProgramId]> = parts.iter().map(Part::goes_with).collect();
    assert!(with.iter().all(|with| with.is_empty()), "{with:?}");
    let alone = Update {
        programs: BTreeMap::new(),
        ..update
    };
    let role = matches!(alone.motion(), Some(Motion::Role { role, .. }) if role == abi::role::HALO);
    assert!(role, "one power alone is that power's own motion");
}

#[test]
fn the_note_says_each_new_power_on_a_line_of_its_own() {
    let update = Update {
        powers: BTreeMap::from([(MODEL.into(), vec![calls_out(MODEL)])]),
        ..Update::default()
    };
    let allows = "Let model run on nodes and there call out to the web.";
    assert_eq!(
        update.note("Faster rooms.\n"),
        format!("Faster rooms.\n{allows}")
    );
    assert_eq!(update.note(""), allows);
}
